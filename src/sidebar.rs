//! Provider-driven source list and favorites model.
//!
//! The sidebar shows the provider's places (Devices, Shared, Places) plus the
//! user's ordered favorites, and keeps its selection in sync with the
//! browser's current location. `KeeperSidebar` is the single owner of
//! source-list behaviour; the window only forwards events to it.

use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Entity;
use silvestris::core::layout::SidebarPreference;
use silvestris::file_browser;
use silvestris::file_browser::Favorites;
use silvestris::file_browser::FileBrowserModel;
use silvestris::file_browser::FilePlace;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::PlaceSection;
use silvestris::icons;
use silvestris_controls::path_control::LocationId;
use silvestris_views::source_list::SourceList;
use silvestris_views::source_list::SourceListEvent;
use silvestris_views::source_list::SourceListStyle;

use crate::app::KeeperApp;

/// Side of a source-list icon, in logical pixels.
const ICON_SIZE: f32 = 16.0;

/// One window's source list: provider places plus user favorites.
pub struct KeeperSidebar {
    pub source_list: Entity<SourceList>,
    app: Rc<KeeperApp>,
    /// Provider places, as discovered.
    places: Vec<FilePlace>,
    /// User favorites, in user order.
    favorites: Favorites,
    /// The host paths `favorites` was built from, to notice changes made
    /// elsewhere.
    favorite_paths: Vec<PathBuf>,
    /// This window's width and visibility.
    preference: SidebarPreference,
}

impl KeeperSidebar {
    /// Create the sidebar and load persisted favorites. `restored_width` wins
    /// over the saved width for new windows.
    pub fn new(app: &Rc<KeeperApp>, restored_width: Option<f32>, cx: &mut App) -> Self {
        let source_list = cx.new(|cx| {
            SourceList::new(Vec::new(), cx).expect("an empty source list has no duplicate ids")
        });
        source_list.update(cx, |list, cx| {
            list.style(SourceListStyle::Primary, cx);
            list.set_icon_renderer(icons::source_renderer(ICON_SIZE), cx);
        });
        let mut preference = app.preferences.read(cx).value().sidebar;
        if let Some(width) = restored_width {
            preference.width = width;
        }
        let mut sidebar = Self {
            source_list,
            app: app.clone(),
            places: Vec::new(),
            favorites: Favorites::default(),
            favorite_paths: Vec::new(),
            preference,
        };
        sidebar.reload_favorites(cx);
        sidebar
    }

    /// Take in favorites saved by this or another window. Does nothing when
    /// they have not changed.
    pub fn reload_favorites(&mut self, cx: &mut App) {
        let paths = self.app.preferences.read(cx).value().favorites.clone();
        if paths == self.favorite_paths {
            return;
        }
        let places: Vec<FilePlace> = paths
            .iter()
            .filter_map(|path| self.favorite_place(path, cx))
            .collect();
        self.favorites = Favorites::new(places);
        self.favorite_paths = paths;
        self.rebuild(cx);
    }

    fn favorite_place(&self, path: &Path, cx: &App) -> Option<FilePlace> {
        let location = self.app.provider.location_for(path)?;
        let label = self.app.provider.label(&location, cx);
        let icon = self.app.provider.location_icon(&location);
        Some(FilePlace::new(location, label, icon, PlaceSection::Places))
    }

    /// Merge provider places and favorites and write them to the source list.
    pub fn rebuild(&mut self, cx: &mut App) {
        let mut merged = self.places.clone();
        merged.extend_from_slice(self.favorites.places());
        // `place_nodes` keeps the first of two places at one location.
        let nodes = file_browser::place_nodes(&merged);
        self.source_list.update(cx, |list, cx| {
            if let Err(error) = list.replace(nodes, cx) {
                eprintln!("keeper: could not replace source-list nodes: {error}");
            }
        });
    }

    /// Replace the provider places and rebuild the source list.
    pub fn set_places(&mut self, places: Vec<FilePlace>, cx: &mut App) {
        self.places = places;
        self.rebuild(cx);
    }

    /// Add a favorite at `path`. Returns `false` when the location is already
    /// listed. Persists immediately.
    pub fn add_favorite(&mut self, path: &Path, cx: &mut App) -> bool {
        let Some(place) = self.favorite_place(path, cx) else {
            return false;
        };
        if self.places.iter().any(|known| known.id == place.id) || !self.favorites.add(place) {
            return false;
        }
        self.persist_favorites(cx);
        true
    }

    /// Remove the favorite at `location`. Persists immediately.
    pub fn remove_favorite(&mut self, location: &LocationId, cx: &mut App) -> bool {
        let removed = self.favorites.remove(location).is_some();
        if removed {
            self.persist_favorites(cx);
        }
        removed
    }

    /// Persist favorites as host paths, then rebuild.
    fn persist_favorites(&mut self, cx: &mut App) {
        let paths: Vec<PathBuf> = self
            .favorites
            .places()
            .iter()
            .filter_map(|place| self.app.provider.resolve(&place.id))
            .collect();
        // Set before saving, so the preference observers see nothing new here.
        self.favorite_paths = paths.clone();
        let saved = self.app.preferences.update(cx, |preferences, cx| {
            preferences.set("favorites", |value| value.favorites = paths, cx)
        });
        if let Err(error) = saved {
            eprintln!("keeper: could not save favorites: {error}");
        }
        self.rebuild(cx);
    }

    /// Apply a width or visibility change, and keep it for new windows.
    pub fn set_preference(&mut self, preference: SidebarPreference, cx: &mut App) {
        if preference == self.preference {
            return;
        }
        self.preference = preference;
        let saved = self.app.preferences.update(cx, |preferences, cx| {
            preferences.set("sidebar", |value| value.sidebar = preference, cx)
        });
        if let Err(error) = saved {
            eprintln!("keeper: could not save the sidebar preference: {error}");
        }
    }

    /// This window's width and visibility.
    #[must_use]
    pub fn preference(&self) -> SidebarPreference {
        self.preference
    }

    /// Selecting a row navigates the browser; disclosure expands a section.
    pub fn route_event(
        &mut self,
        event: &SourceListEvent,
        model: &Entity<FileBrowserModel>,
        cx: &mut App,
    ) {
        match event {
            SourceListEvent::Selected(id) => {
                // A row id is the location id of its place.
                let location: LocationId = id.clone().into();
                model.update(cx, |model, cx| model.navigate(location, cx));
            }
            SourceListEvent::Expanded { id, expanded } => {
                self.source_list
                    .update(cx, |list, cx| list.set_expanded(id, *expanded, cx));
            }
            SourceListEvent::Dropped { .. } => {}
            // A new event is ignored until it is given a meaning here.
            _ => {}
        }
    }

    /// Select the row whose location is exactly `location`, otherwise clear
    /// the selection.
    pub fn sync_selection(&mut self, location: &LocationId, cx: &mut App) {
        let listed = self
            .places
            .iter()
            .chain(self.favorites.places())
            .any(|place| &place.id == location);
        self.source_list.update(cx, |list, cx| {
            if !listed {
                list.clear_selection(cx);
            } else if list.state().selected() != Some(location.as_ref()) {
                list.select(location.as_ref(), cx);
            }
        });
    }
}
