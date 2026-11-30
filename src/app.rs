//! Application-wide shared services for Keeper.
//!
//! One `KeeperApp` is created at startup and owns the provider, operation
//! queue, operation presenter, preferences document and restoration path.
//! Every `KeeperWindow` borrows it; closing a window never drops the shared
//! services.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Entity;
use silvestris::core::prefs::Loaded;
use silvestris::file_browser::StdFsProvider;
use silvestris::operations::OperationPresenter;
use silvestris::operations::OperationQueue;
use silvestris::operations::OperationQueueEvent;
use silvestris::preferences::PreferencesWindowSlot;
use silvestris::prefs::Preferences;

use crate::persistence::{preferences_path, KeeperPreferences, PreferencesToolbars, MIGRATIONS};

/// The single owner of every service shared across Keeper windows.
#[derive(Clone)]
pub struct KeeperApp {
    /// Standard filesystem provider, shared by every window's browser model.
    pub provider: Rc<StdFsProvider>,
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
}

impl KeeperApp {
    /// Create the shared services at startup.
    pub fn new(cx: &mut App) -> Self {
        Self::open(
            preferences_path(),
            crate::persistence::restoration_path(),
            cx,
        )
    }

    /// Create the shared services, keeping preferences and the restoration
    /// snapshot at the given paths.
    pub fn open(preferences_path: PathBuf, restoration_path: PathBuf, cx: &mut App) -> Self {
        let provider = Rc::new(StdFsProvider::new());
        let queue = cx.new(|_| OperationQueue::new());
        let presenter = cx.new(|cx| OperationPresenter::new(queue.clone(), cx));
        let (preferences, loaded) = Preferences::open(preferences_path, MIGRATIONS, cx);
        if let Loaded::Malformed { error, .. } = &loaded {
            eprintln!(
                "keeper: preferences file did not parse ({error}); using defaults, not overwriting it"
            );
        }
        // One queue-completion observation for the whole process, not one per
        // window. Finished operations refresh watched folders.
        cx.subscribe(&queue, |_, event, cx| {
            if let OperationQueueEvent::Finished { .. } = event {
                cx.refresh_windows();
            }
        })
        .detach();
        Self {
            provider,
            queue,
            presenter,
            preferences,
            preferences_window_slot: Rc::new(PreferencesWindowSlot::new()),
            restoration_path,
        }
    }

    /// The persistent toolbar store, backed by the preferences document.
    pub fn toolbars(&self) -> PreferencesToolbars {
        PreferencesToolbars::new(self.preferences.clone())
    }
}
