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
use silvestris::file_browser::transfer::plan_drop;
use silvestris::file_browser::transfer::DragSource;
use silvestris::file_browser::transfer::DropRejection;
use silvestris::file_browser::Favorites;
use silvestris::file_browser::FileBrowserModel;
use silvestris::file_browser::FilePlace;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::PlaceSection;
use silvestris::icons;
use silvestris::operations::OperationRequest;
use silvestris_controls::path_control::LocationId;
use silvestris_views::binding::ItemId;
use silvestris_views::drag::DragOperation;
use silvestris_views::drag::DropPayload;
use silvestris_views::source_list::SourceDragItem;
use silvestris_views::source_list::SourceDrop;
use silvestris_views::source_list::SourceList;
use silvestris_views::source_list::SourceListDropTarget;
use silvestris_views::source_list::SourceListEvent;
use silvestris_views::source_list::SourceListStyle;

use crate::app::KeeperApp;
use crate::browser::opens_folders_in_new_window;
use crate::status;

/// Side of a source-list icon, in logical pixels.
const ICON_SIZE: f32 = 16.0;

/// What the window should do after a source-list event.
#[derive(Debug)]
pub(crate) enum SidebarAction {
    /// A place was chosen.
    Navigated,
    /// A place was chosen, and should open in its own window.
    Open(LocationId),
    /// Favorites changed.
    Added,
    /// Queue a file transfer.
    Submit(OperationRequest),
    /// Nothing happened, for this reason.
    Refused(&'static str),
}

/// One window's source list: provider places plus user favorites.
pub(crate) struct KeeperSidebar {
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
    pub(crate) fn new(app: &Rc<KeeperApp>, restored_width: Option<f32>, cx: &mut App) -> Self {
        let source_list = cx.new(|cx| {
            SourceList::new(Vec::new(), cx).expect("an empty source list has no duplicate ids")
        });
        source_list.update(cx, |list, cx| {
            list.style(SourceListStyle::Primary, cx);
            list.set_icon_renderer(icons::source_renderer(ICON_SIZE), cx);
            list.set_draggable(true, cx);
            let accepts = SourceListDropTarget {
                rows: true,
                items: true,
                files: false,
            };
            list.set_drop_target(Some(accepts), cx);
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
    pub(crate) fn reload_favorites(&mut self, cx: &mut App) {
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
    pub(crate) fn rebuild(&mut self, cx: &mut App) {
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

    /// Whether the provider places have arrived.
    #[cfg(test)]
    pub(crate) fn has_places(&self, _: &App) -> bool {
        !self.places.is_empty()
    }

    /// Replace the provider places and rebuild the source list.
    pub(crate) fn set_places(&mut self, places: Vec<FilePlace>, cx: &mut App) {
        self.places = places;
        self.rebuild(cx);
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
    pub(crate) fn set_preference(&mut self, preference: SidebarPreference, cx: &mut App) {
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
    pub(crate) fn preference(&self) -> SidebarPreference {
        self.preference
    }

    /// Selecting a row navigates the browser; disclosure expands a section;
    /// drops reorder favorites, add favorites or transfer files.
    pub(crate) fn route_event(
        &mut self,
        event: &SourceListEvent,
        model: &Entity<FileBrowserModel>,
        cx: &mut App,
    ) -> Option<SidebarAction> {
        match event {
            SourceListEvent::Selected(id) => {
                // A row id is the location id of its place.
                let location: LocationId = id.clone().into();
                if opens_folders_in_new_window(&self.app, cx) {
                    return Some(SidebarAction::Open(location));
                }
                model.update(cx, |model, cx| model.navigate(location, cx));
                Some(SidebarAction::Navigated)
            }
            SourceListEvent::Expanded { id, expanded } => {
                self.source_list
                    .update(cx, |list, cx| list.set_expanded(id, *expanded, cx));
                None
            }
            SourceListEvent::Dropped {
                payload,
                target,
                operation,
            } => match payload {
                DropPayload::Items(SourceDragItem::Row(row)) => {
                    self.reorder_favorite(&row.id, target, cx)
                }
                DropPayload::Items(SourceDragItem::Items(drag)) => {
                    let ids = drag.ids(cx);
                    let action = self.drop_items(&ids, target, *operation, cx);
                    if matches!(action, SidebarAction::Refused(_)) {
                        // The drag image returns to its source.
                        drag.reject();
                    }
                    Some(action)
                }
                DropPayload::Items(SourceDragItem::Icons(drag)) => {
                    let ids = drag.ids(cx);
                    let action = self.drop_items(&ids, target, *operation, cx);
                    if matches!(action, SidebarAction::Refused(_)) {
                        drag.reject();
                    }
                    Some(action)
                }
                // Host files are not accepted.
                DropPayload::Files(_) => None,
            },
        }
    }

    /// Move a favorite row before or after another. Touches no files.
    fn reorder_favorite(
        &mut self,
        id: &str,
        target: &SourceDrop,
        cx: &mut App,
    ) -> Option<SidebarAction> {
        const REFUSED: SidebarAction =
            SidebarAction::Refused("Only items you added to the sidebar can be reordered.");
        let (other, after) = match target {
            SourceDrop::Before(other) => (other, false),
            SourceDrop::After(other) => (other, true),
            SourceDrop::Into(_) => return Some(REFUSED),
        };
        if id == other {
            return None;
        }
        let places = self.favorites.places();
        let from = places.iter().position(|place| place.id.as_ref() == id);
        let to = places.iter().position(|place| place.id.as_ref() == other);
        let (Some(from), Some(to)) = (from, to) else {
            return Some(REFUSED);
        };
        let moving = places[from].id.clone();
        // `move_to` indexes the list with the moving row already removed.
        let index = if from < to { to - 1 } else { to } + usize::from(after);
        self.favorites.move_to(&moving, index);
        self.persist_favorites(cx);
        None
    }

    /// Browser rows dropped on a row. Folders dropped on the Places section
    /// become favorites; anything else is copied or moved into the place.
    /// The source list reports leaf rows only as before or after, so there is
    /// no separate "into" gesture to distinguish the two.
    fn drop_items(
        &mut self,
        ids: &[ItemId],
        target: &SourceDrop,
        operation: DragOperation,
        cx: &mut App,
    ) -> SidebarAction {
        let copy = operation == DragOperation::Copy;
        let (row, after) = match target {
            SourceDrop::Before(row) => (row, false),
            SourceDrop::After(row) | SourceDrop::Into(row) => (row, true),
        };
        let place = self
            .places
            .iter()
            .chain(self.favorites.places())
            .find(|place| place.id.as_ref() == row.as_str());
        let sources: Option<Vec<PathBuf>> =
            ids.iter().map(|id| self.app.provider.resolve(id)).collect();
        let (Some(place), Some(sources)) = (place, sources) else {
            return SidebarAction::Refused(status::rejection_message(DropRejection::Unsupported));
        };
        let Some(destination) = self.app.provider.resolve(&place.id) else {
            return SidebarAction::Refused(status::rejection_message(DropRejection::Unsupported));
        };
        if sources.iter().any(|path| destination.starts_with(path)) {
            return SidebarAction::Refused(status::rejection_message(DropRejection::IntoItself));
        }
        let in_places = place.section == PlaceSection::Places;
        if in_places && !sources.is_empty() && sources.iter().all(|path| path.is_dir()) {
            let at = self
                .favorites
                .places()
                .iter()
                .position(|favorite| favorite.id == place.id)
                .map(|index| index + usize::from(after));
            return self.add_favorites(&sources, at, cx);
        }
        match plan_drop(
            self.app.provider.as_ref(),
            sources,
            &destination,
            DragSource::Browser,
            copy,
        ) {
            Ok(request) => SidebarAction::Submit(request),
            Err(rejection) => SidebarAction::Refused(status::rejection_message(rejection)),
        }
    }

    /// Add folders as favorites at `at`, or at the end.
    fn add_favorites(
        &mut self,
        paths: &[PathBuf],
        mut at: Option<usize>,
        cx: &mut App,
    ) -> SidebarAction {
        let mut added = false;
        for path in paths {
            let Some(place) = self.favorite_place(path, cx) else {
                continue;
            };
            let id = place.id.clone();
            if self.places.iter().any(|known| known.id == id) || !self.favorites.add(place) {
                continue;
            }
            if let Some(index) = at.as_mut() {
                self.favorites.move_to(&id, *index);
                *index += 1;
            }
            added = true;
        }
        if !added {
            return SidebarAction::Refused("That folder is already in the sidebar.");
        }
        self.persist_favorites(cx);
        SidebarAction::Added
    }

    /// Select the row whose location is exactly `location`, otherwise clear
    /// the selection.
    pub(crate) fn sync_selection(&mut self, location: &LocationId, cx: &mut App) {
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
