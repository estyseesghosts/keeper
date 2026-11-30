//! Provider-driven source list and favorites model.
//!
//! The sidebar shows the provider's places (Devices, Shared, Places, Search
//! For) plus the user's ordered favorites, and keeps its selection in sync
//! with the browser's current location.

use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Entity;
use gpui::SharedString;
use gpui::Window;
use silvestris::core::layout::SidebarPreference;
use silvestris::file_browser::Favorites;
use silvestris::file_browser::FilePlace;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::PlaceSection;
use silvestris::file_browser::StdFsProvider;
use silvestris::sidebar::Sidebar;
use silvestris_controls::path_control::LocationId;
use silvestris_views::source_list::SourceList;
use silvestris_views::source_list::SourceListEvent;

use crate::app::KeeperApp;

/// One window's source list: provider places plus user favorites.
pub struct KeeperSidebar {
    pub source_list: Entity<SourceList>,
    app: Rc<KeeperApp>,
    /// Provider places (Devices, Shared, Places, Search For).
    places: Vec<FilePlace>,
    /// User favorites, in user order.
    favorites: Favorites,
    /// Currently selected row id, if any.
    selected_row: Option<SharedString>,
    /// Sidebar width from preferences.
    width: f32,
    /// Whether the sidebar is expanded.
    expanded: bool,
}

impl KeeperSidebar {
    /// Create the sidebar and load persisted favorites.
    pub fn new(app: &Rc<KeeperApp>, cx: &mut App) -> Self {
        let source_list = cx.new(|cx| SourceList::new(vec![], cx).expect("source list creates"));
        let favorites = Self::load_favorites(app, cx);
        let prefs = cx.read_entity(&app.preferences, |prefs, _| prefs.value().clone());
        Self {
            source_list,
            app: app.clone(),
            places: Vec::new(),
            favorites,
            selected_row: None,
            width: prefs.sidebar.width,
            expanded: prefs.sidebar.expanded,
        }
    }

    /// Load persisted favorites from preferences as resolved host paths.
    fn load_favorites(app: &Rc<KeeperApp>, cx: &App) -> Favorites {
        let favorites =
            cx.read_entity(&app.preferences, |prefs, _| prefs.value().favorites.clone());
        let mut result = Favorites::default();
        for path in favorites {
            let Some(location) = app.provider.location_for(&path) else {
                continue;
            };
            let label = app.provider.label(&location, cx);
            let icon = app.provider.location_icon(&location);
            let place = FilePlace::new(location, label, icon, PlaceSection::Places);
            result.add(place);
        }
        result
    }

    /// Merge provider places and favorites, de-duplicating by location, and
    /// write the result to the source list.
    pub fn rebuild(&mut self, cx: &mut App) {
        let mut merged: Vec<FilePlace> = self.places.clone();
        for place in self.favorites.places() {
            if !merged.iter().any(|p| p.id == place.id) {
                merged.push(place.clone());
            }
        }
        let nodes = silvestris::file_browser::place_nodes(&merged);
        let _ = cx.update_entity(&self.source_list, |list, cx| {
            if let Err(error) = list.replace(nodes, cx) {
                eprintln!("keeper: could not replace source-list nodes: {error}");
            }
        });
    }

    /// Replace the provider places (called when the async places load
    /// completes) and rebuild the source list.
    pub fn set_places(&mut self, places: Vec<FilePlace>, cx: &mut App) {
        self.places = places;
        self.rebuild(cx);
    }

    /// Add a favorite at `path`. Persists immediately.
    pub fn add_favorite(&mut self, path: &std::path::Path, cx: &mut App) -> bool {
        let Some(location) = self.app.provider.location_for(path) else {
            return false;
        };
        let label = self.app.provider.label(&location, cx);
        let icon = self.app.provider.location_icon(&location);
        let place = FilePlace::new(location.clone(), label, icon, PlaceSection::Places);
        if !self.favorites.add(place) {
            return false;
        }
        self.persist_favorites(cx);
        self.rebuild(cx);
        true
    }

    /// Remove the favorite at `location`. Persists immediately.
    pub fn remove_favorite(&mut self, location: &LocationId, cx: &mut App) -> bool {
        let removed = self.favorites.remove(location).is_some();
        if removed {
            self.persist_favorites(cx);
            self.rebuild(cx);
        }
        removed
    }

    /// Move favorite `id` to `index` (reorder). Persists immediately.
    pub fn reorder_favorite(&mut self, id: &LocationId, index: usize, cx: &mut App) -> bool {
        if !self.favorites.move_to(id, index) {
            return false;
        }
        self.persist_favorites(cx);
        self.rebuild(cx);
        true
    }

    /// Persist favorites as resolved host paths.
    fn persist_favorites(&self, cx: &mut App) {
        let paths: Vec<std::path::PathBuf> = self
            .favorites
            .places()
            .iter()
            .filter_map(|place| self.app.provider.resolve(&place.id))
            .collect();
        let _ = cx.update_entity(&self.app.preferences, |prefs, cx| {
            prefs.set(
                "favorites",
                |value| {
                    value.favorites = paths.clone();
                },
                cx,
            )
        });
        let _ = paths;
    }

    /// Route `SourceListEvent`s. Selection navigates the browser to the
    /// selected place. A fallback arm covers `#[non_exhaustive]` events.
    pub fn route_event(
        &mut self,
        event: &SourceListEvent,
        model: Entity<silvestris::file_browser::FileBrowserModel>,
        cx: &mut App,
    ) {
        match event {
            SourceListEvent::Selected(id) => {
                // The source-list row id is the location id serialized as a
                // string; rebuild it as a LocationId and navigate.
                let location: LocationId = id.clone().into();
                let model = model.clone();
                model.update(cx, |model, cx| {
                    model.navigate(location, cx);
                });
                self.selected_row = Some(id.into());
            }
            SourceListEvent::Expanded { id, expanded } => {
                let _ = cx.update_entity(&self.source_list, |list, cx| {
                    list.set_expanded(id, *expanded, cx);
                });
            }
            SourceListEvent::Dropped { .. } => {
                // Drops are handled by the window (favorite add / plan_drop).
            }
            _ => {}
        }
    }

    /// Sync the sidebar selection with the browser's current location: select
    /// the row whose location exactly matches, otherwise clear the selection.
    pub fn sync_selection(&mut self, location: &LocationId, cx: &mut App) {
        let mut matched = None;
        for place in self
            .favorites
            .places()
            .iter()
            .cloned()
            .chain(self.places.iter().cloned())
        {
            if &place.id == location {
                matched = Some(place.id.clone());
                break;
            }
        }
        match matched {
            Some(id) if self.selected_row.as_deref() != Some(id.as_str()) => {
                self.selected_row = Some(id.clone());
                let _ = cx.update_entity(&self.source_list, |list, cx| {
                    list.select(&id, cx);
                });
            }
            None if self.selected_row.is_some() => {
                self.selected_row = None;
                let _ = cx.update_entity(&self.source_list, |list, cx| {
                    list.clear_selection(cx);
                });
            }
            _ => {}
        }
    }

    /// The source list entity the window renders.
    #[must_use]
    pub fn source_list(&self) -> Entity<SourceList> {
        self.source_list.clone()
    }

    /// Sidebar preference for the window frame.
    #[must_use]
    pub fn preference(&self) -> SidebarPreference {
        SidebarPreference {
            expanded: self.expanded,
            width: self.width,
        }
    }
}
