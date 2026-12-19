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
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;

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
    if let Some(home) = std::env::home_dir() {
        return home.join("Library/Application Support/Keeper");
    }
    #[cfg(target_os = "windows")]
    {
        // Windows keeps its own conventions; XDG is never consulted there.
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("Keeper");
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local).join("Keeper");
        }
        if let Some(home) = std::env::home_dir() {
            return home.join("AppData").join("Roaming").join("Keeper");
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("Keeper");
        }
        if let Some(home) = std::env::home_dir() {
            return home.join(".config").join("Keeper");
        }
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
    #[serde(
        default,
        serialize_with = "serialize_saved_paths",
        deserialize_with = "deserialize_saved_paths"
    )]
    pub favorites: Vec<PathBuf>,
    /// Source-list expansion and width.
    pub sidebar: SidebarPreference,
    /// Saved toolbar layouts by toolbar key.
    pub toolbars: SavedToolbars,
    /// Where a brand-new Keeper window opens when none is configured.
    #[serde(
        default,
        serialize_with = "serialize_saved_path_option",
        deserialize_with = "deserialize_saved_path_option"
    )]
    pub default_location: Option<PathBuf>,
    /// Default view mode for new windows.
    pub default_view_mode: FileViewMode,
    /// Whether new windows show hidden files by default.
    pub show_hidden: bool,
    /// Whether opening a folder opens a new window instead of navigating the
    /// current one.
    #[serde(default)]
    pub open_folders_in_new_window: bool,
    /// Last-opened preferences pane identifier (not a user-visible label).
    pub last_preferences_pane: Option<String>,
}

/// A path in the preferences document, saved losslessly.
///
/// UTF-8 paths stay plain strings, so existing documents remain readable.
/// Other paths carry a platform tag: raw bytes on Unix, UTF-16 code units on
/// Windows. A tagged path read on a different platform is converted when it
/// can be and dropped otherwise.
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum SavedPath {
    Text(String),
    Bytes { bytes: String },
    Wide { wide: Vec<u16> },
}

impl From<&PathBuf> for SavedPath {
    fn from(path: &PathBuf) -> Self {
        if let Some(text) = path.to_str() {
            return Self::Text(text.to_string());
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            Self::Bytes {
                bytes: encode_hex(path.as_os_str().as_bytes()),
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            Self::Wide {
                wide: path.as_os_str().encode_wide().collect(),
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            Self::Text(path.to_string_lossy().into_owned())
        }
    }
}

impl SavedPath {
    /// The path this entry names, or `None` when it cannot be represented on
    /// this platform.
    fn into_path(self) -> Option<PathBuf> {
        match self {
            Self::Text(text) => Some(PathBuf::from(text)),
            Self::Bytes { bytes } => {
                let bytes = decode_hex(&bytes)?;
                #[cfg(unix)]
                {
                    use std::ffi::OsString;
                    use std::os::unix::ffi::OsStringExt;
                    Some(PathBuf::from(OsString::from_vec(bytes)))
                }
                #[cfg(not(unix))]
                {
                    String::from_utf8(bytes).ok().map(PathBuf::from)
                }
            }
            Self::Wide { wide } => {
                #[cfg(windows)]
                {
                    use std::ffi::OsString;
                    use std::os::windows::ffi::OsStringExt;
                    Some(PathBuf::from(OsString::from_wide(&wide)))
                }
                #[cfg(not(windows))]
                {
                    String::from_utf16(&wide).ok().map(PathBuf::from)
                }
            }
        }
    }
}

/// Lowercase hex, two digits per byte.
fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").expect("writing to a String cannot fail");
    }
    out
}

/// Decode hex; `None` when the text is not an even run of hex digits.
fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        })
        .collect()
}

fn serialize_saved_paths<S>(paths: &[PathBuf], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let saved: Vec<SavedPath> = paths.iter().map(SavedPath::from).collect();
    saved.serialize(serializer)
}

fn deserialize_saved_paths<'de, D>(deserializer: D) -> Result<Vec<PathBuf>, D::Error>
where
    D: Deserializer<'de>,
{
    let saved = Vec::<SavedPath>::deserialize(deserializer)?;
    Ok(saved.into_iter().filter_map(SavedPath::into_path).collect())
}

#[allow(
    clippy::ref_option,
    reason = "serde passes the field as &Option<PathBuf>"
)]
fn serialize_saved_path_option<S>(path: &Option<PathBuf>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    path.as_ref().map(SavedPath::from).serialize(serializer)
}

fn deserialize_saved_path_option<'de, D>(deserializer: D) -> Result<Option<PathBuf>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<SavedPath>::deserialize(deserializer)?.and_then(SavedPath::into_path))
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
            open_folders_in_new_window: false,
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
        assert!(!prefs.open_folders_in_new_window);
        assert!(prefs.last_preferences_pane.is_none());
    }

    #[test]
    fn preferences_serialize_and_deserialize_round_trip() {
        let mut prefs = KeeperPreferences::default();
        prefs
            .favorites
            .push(std::path::PathBuf::from("/Users/me/Documents"));
        prefs.default_location = Some(std::path::PathBuf::from("/Users/me/Projects"));
        prefs.sidebar.width = 280.0;
        prefs.open_folders_in_new_window = true;
        prefs.last_preferences_pane = Some("general".into());

        let json = serde_json::to_string_pretty(&prefs).unwrap();
        let restored: KeeperPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, prefs);
        assert_eq!(restored.schema_version, SCHEMA_VERSION);
        assert_eq!(restored.favorites.len(), 1);
    }

    #[test]
    fn plain_string_paths_still_load() {
        #[derive(Deserialize)]
        struct Favorites {
            #[serde(default, deserialize_with = "deserialize_saved_paths")]
            favorites: Vec<PathBuf>,
        }

        let parsed: Favorites = serde_json::from_str(r#"{"favorites":["/Users/me/Documents"]}"#)
            .expect("legacy paths load");
        assert_eq!(parsed.favorites, vec![PathBuf::from("/Users/me/Documents")]);
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_favorite_round_trips() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let mut prefs = KeeperPreferences::default();
        prefs
            .favorites
            .push(PathBuf::from(OsString::from_vec(vec![b'f', b'o', 0xff])));
        let json = serde_json::to_string(&prefs).expect("preferences serialize");
        let restored: KeeperPreferences =
            serde_json::from_str(&json).expect("preferences deserialize");
        assert_eq!(restored.favorites, prefs.favorites);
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
