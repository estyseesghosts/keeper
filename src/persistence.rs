//! Persistent application state for Keeper.
//!
//! One versioned preferences document (`KeeperPreferences`) lives in the app
//! config directory. It holds only genuinely app-global data: favorites,
//! sidebar preference, saved toolbar layouts, the new-window default location
//! and view mode, and the last preferences pane. Window/browser state (current
//! folder, selection, scroll, live search) is never stored here; it belongs in
//! `BrowserDescriptor`/restoration.
//!
//! A malformed preferences file is never overwritten: Silvestris returns the
//! in-memory default and disables saving. Keeper surfaces that as a nonfatal
//! error and keeps running on defaults.

use std::path::PathBuf;

use gpui::AppContext;
use gpui::Entity;
use serde::Deserialize;
use serde::Serialize;

use silvestris::core::layout::SidebarPreference;
use silvestris::core::prefs::Versioned;
use silvestris::file_browser::FileViewMode;
use silvestris::prefs::Preferences;
use silvestris::toolbar::SavedToolbars;

/// Current on-disk schema. Bumped only alongside a matching migration.
pub(crate) const SCHEMA_VERSION: u32 = 1;

/// The application config directory. All Keeper state (preferences, window
/// restoration snapshots) lives here. This is the one place environment
/// variables are parsed; UI modules never do it themselves.
pub(crate) fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("KEEPER_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::home_dir() {
            return home.join("Library/Application Support/Keeper");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("Keeper");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("Keeper");
    }
    if let Some(home) = std::env::home_dir() {
        return home.join(".config").join("Keeper");
    }
    PathBuf::from("Keeper")
}

/// Path to the preferences document.
pub(crate) fn preferences_path() -> PathBuf {
    config_dir().join("preferences.json")
}

/// Path to the window restoration snapshot.
pub(crate) fn restoration_path() -> PathBuf {
    config_dir().join("windows.json")
}

/// App-global preferences. `schema_version` is the first field so Silvestris
/// can run ordered migrations; unknown fields are preserved by the store.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct KeeperPreferences {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    /// User favorites, as resolved host paths, in user order.
    pub favorites: Vec<PathBuf>,
    /// Source-list expansion and width.
    pub sidebar: SidebarPreference,
    /// Saved toolbar layouts by toolbar key.
    pub toolbars: SavedToolbars,
    /// Where a brand-new Keeper window opens when none is configured.
    pub default_location: Option<PathBuf>,
    /// Default view mode for new windows.
    pub default_view_mode: FileViewMode,
    /// Whether new windows show hidden files by default.
    pub show_hidden: bool,
    /// Last-opened preferences pane identifier (not a user-visible label).
    pub last_preferences_pane: Option<String>,
}

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

impl Default for KeeperPreferences {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            favorites: Vec::new(),
            sidebar: SidebarPreference {
                expanded: true,
                // Keeper's visual estimate for the default window width.
                width: 150.0,
            },
            toolbars: SavedToolbars::new(),
            default_location: None,
            default_view_mode: FileViewMode::Icons,
            show_hidden: false,
            last_preferences_pane: None,
        }
    }
}

impl Versioned for KeeperPreferences {
    fn schema_version(&self) -> u32 {
        self.schema_version
    }

    fn set_schema_version(&mut self, version: u32) {
        self.schema_version = version;
    }
}

/// No migrations yet: schema 1 is the initial shape. A document at an older or
/// unknown version cannot be migrated and is treated as malformed.
pub(crate) const MIGRATIONS: &[silvestris::core::prefs::Migration] = &[];

#[cfg(test)]
mod tests {
    use super::*;
    use silvestris::core::prefs::{FileStorage, Loaded, Store};

    #[test]
    fn default_preferences_have_schema_version_one() {
        let prefs = KeeperPreferences::default();
        assert_eq!(prefs.schema_version, SCHEMA_VERSION);
        assert!(prefs.favorites.is_empty());
        assert!(prefs.sidebar.expanded);
        assert_eq!(prefs.sidebar.width, 150.0);
        assert_eq!(prefs.default_view_mode, FileViewMode::Icons);
        assert!(!prefs.show_hidden);
        assert!(prefs.last_preferences_pane.is_none());
    }

    #[test]
    fn preferences_serialize_and_deserialize_round_trip() {
        let mut prefs = KeeperPreferences::default();
        prefs
            .favorites
            .push(std::path::PathBuf::from("/Users/me/Documents"));
        prefs.sidebar.width = 280.0;
        prefs.last_preferences_pane = Some("general".into());

        let json = serde_json::to_string_pretty(&prefs).unwrap();
        let restored: KeeperPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, prefs);
        assert_eq!(restored.schema_version, SCHEMA_VERSION);
        assert_eq!(restored.favorites.len(), 1);
    }

    #[test]
    fn malformed_preferences_are_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("keeper-prefs-test-{}", std::process::id()));
        let path = dir.join("preferences.json");
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(&path, "{ not valid json").unwrap();

        let (store, loaded) =
            Store::<FileStorage>::open_versioned::<KeeperPreferences>(&path, MIGRATIONS);
        match loaded {
            Loaded::Malformed { error, .. } => {
                assert!(!error.is_empty());
                assert!(!store.writable());
            }
            other => panic!("expected malformed, got {:?}", other),
        }

        // Writing must refuse to clobber the corrupt file.
        let err = store.save(&KeeperPreferences::default()).unwrap_err();
        assert!(err.to_string().contains("refusing to overwrite"));

        // The corrupt file is left intact.
        let still_corrupt = std::fs::read_to_string(&path).unwrap();
        assert_eq!(still_corrupt, "{ not valid json");
    }
}

/// Persists toolbar layouts in `KeeperPreferences.toolbars` instead of the
/// process-local `MemoryToolbars`. One instance is shared by every window so
/// toolbar customization survives restart.
#[derive(Clone)]
pub(crate) struct PreferencesToolbars {
    preferences: Entity<Preferences<KeeperPreferences>>,
}

impl PreferencesToolbars {
    pub(crate) fn new(preferences: Entity<Preferences<KeeperPreferences>>) -> Self {
        Self { preferences }
    }
}

impl silvestris::toolbar::ToolbarStore for PreferencesToolbars {
    fn load(&self, key: &str, cx: &gpui::App) -> Option<silvestris::toolbar::ToolbarLayout> {
        cx.read_entity(&self.preferences, |prefs, _| {
            prefs.value().toolbars.get(key).cloned()
        })
    }

    fn save(&self, key: &str, layout: silvestris::toolbar::ToolbarLayout, cx: &mut gpui::App) {
        let _unused = cx.update_entity(&self.preferences, |prefs, cx| {
            prefs.set(
                "toolbars",
                |value| {
                    value.toolbars.insert(key.to_string(), layout);
                },
                cx,
            )
        });
    }

    fn clear(&self, key: &str, cx: &mut gpui::App) {
        let _unused = cx.update_entity(&self.preferences, |prefs, cx| {
            prefs.set(
                "toolbars",
                |value| {
                    value.toolbars.remove(key);
                },
                cx,
            )
        });
    }
}
