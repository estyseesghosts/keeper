//! Application-wide shared services for Keeper.
//!
//! One `KeeperApp` is created at startup and owns the provider, places cache,
//! operation queue, operation presenter, preferences document and restoration
//! path.
//! Every `KeeperWindow` borrows it; closing a window never drops the shared
//! services.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Entity;
use silvestris::core::prefs::Loaded;
use silvestris::file_browser::FilePlace;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::StdFsProvider;
use silvestris::operations::OperationPresenter;
use silvestris::operations::OperationQueue;
use silvestris::preferences::PreferencesWindowSlot;
use silvestris::prefs::Preferences;
use silvestris::window_controller;
use silvestris::window_controller::AppWindowId;
use silvestris::window_role::WindowRole;

use crate::persistence::{preferences_path, KeeperPreferences, PreferencesToolbars, MIGRATIONS};

/// The single owner of every service shared across Keeper windows.
#[derive(Clone)]
pub(crate) struct KeeperApp {
    /// Standard filesystem provider, shared by every window's browser model.
    pub provider: Rc<StdFsProvider>,
    /// Provider places (Home, Desktop, Documents, ...), loaded once at startup
    /// so stateless panes can read them synchronously.
    pub default_location_places: Entity<Vec<FilePlace>>,
    /// Operation queue. Outlives every window so in-flight operations survive
    /// a window close.
    pub queue: Entity<OperationQueue>,
    /// Operation presenter (progress window, conflict sheets). Outlives every
    /// window.
    pub presenter: Entity<OperationPresenter>,
    /// Typed preferences document. Saved through `PreferencesToolbars` and
    /// bound directly to preference controls.
    pub preferences: Entity<Preferences<KeeperPreferences>>,
    /// Slot managing the single preferences window lifecycle.
    pub preferences_window_slot: Rc<PreferencesWindowSlot>,
    /// Path to the window restoration snapshot.
    pub restoration_path: PathBuf,
    /// Live folder of each open Keeper window, keyed by controller id.
    /// Updated from each window's model location, so it stays exact even for
    /// a path the restoration descriptor cannot serialize.
    open_windows: RefCell<BTreeMap<AppWindowId, PathBuf>>,
}

impl KeeperApp {
    /// Create the shared services at startup.
    pub(crate) fn new(cx: &mut App) -> Self {
        Self::open(
            preferences_path(),
            crate::persistence::restoration_path(),
            cx,
        )
    }

    /// Create the shared services, keeping preferences and the restoration
    /// snapshot at the given paths.
    pub(crate) fn open(preferences_path: PathBuf, restoration_path: PathBuf, cx: &mut App) -> Self {
        let provider = Rc::new(StdFsProvider::new());
        // Load the places once: the preferences pane is a stateless render and
        // cannot await the provider itself. The sidebar queries places per
        // window for freshness, so this startup cache is intentionally separate.
        let default_location_places = cx.new(|_| Vec::<FilePlace>::new());
        let places_to_fill = default_location_places.clone();
        let provider_for_places = provider.clone();
        cx.spawn(async move |cx| {
            let listing = cx.update(|cx| provider_for_places.places(cx));
            match listing.await {
                Ok(places) => cx.update(|cx| {
                    places_to_fill.update(cx, |cached, cx| {
                        *cached = places;
                        cx.notify();
                    });
                    cx.refresh_windows();
                }),
                Err(error) => {
                    eprintln!("keeper: could not load places for preferences: {error}");
                }
            }
        })
        .detach();
        let queue = cx.new(|_| OperationQueue::new());
        let presenter = cx.new(|cx| OperationPresenter::new(queue.clone(), cx));
        let (preferences, loaded) = Preferences::open(preferences_path, MIGRATIONS, cx);
        if let Loaded::Malformed { error, .. } = &loaded {
            eprintln!(
                "keeper: preferences file did not parse ({error}); using defaults, not overwriting it"
            );
        }
        Self {
            provider,
            default_location_places,
            queue,
            presenter,
            preferences,
            preferences_window_slot: Rc::new(PreferencesWindowSlot::new()),
            restoration_path,
            open_windows: RefCell::new(BTreeMap::new()),
        }
    }

    /// Remember the folder an open Keeper window is showing, or forget the
    /// window when it has no path.
    pub(crate) fn note_window_location(&self, id: AppWindowId, path: Option<PathBuf>) {
        let mut windows = self.open_windows.borrow_mut();
        match path {
            Some(path) => {
                windows.insert(id, path);
            }
            None => {
                windows.remove(&id);
            }
        }
    }

    /// The most recently activated Keeper window showing `path`, if any.
    /// Closed windows are dropped from the registry as it is consulted.
    pub(crate) fn window_showing(&self, path: &Path, cx: &App) -> Option<AppWindowId> {
        let records = window_controller::records(cx);
        let mut windows = self.open_windows.borrow_mut();
        windows.retain(|id, _| records.iter().any(|record| record.id == *id));
        records
            .into_iter()
            .filter(|record| record.role == WindowRole::Document)
            .filter(|record| {
                windows
                    .get(&record.id)
                    .is_some_and(|shown| shown.as_path() == path)
            })
            .max_by_key(|record| (record.activated, record.opened))
            .map(|record| record.id)
    }

    /// The persistent toolbar store, backed by the preferences document.
    pub(crate) fn toolbars(&self) -> PreferencesToolbars {
        PreferencesToolbars::new(self.preferences.clone())
    }
}
