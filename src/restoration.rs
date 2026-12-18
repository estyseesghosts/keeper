//! Window restoration and multi-window lifecycle for Keeper.
//!
//! Registers one restoration factory for Keeper browser windows. On startup,
//! the factory reopens saved windows from their `BrowserDescriptor`s, with
//! safe fallbacks when a saved folder no longer exists. Window frames are
//! managed by Silvestris's restoration system, not stored in preferences.

use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use silvestris::file_browser::BrowserDescriptor;
use silvestris::restoration;
use silvestris::restoration::LaunchKind;
use silvestris::restoration::RestoreOutcome;
use silvestris::restoration::WindowSnapshot;
use silvestris::window_controller;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;

use crate::app::KeeperApp;
use crate::keeper_window;
use crate::keeper_window::KeeperWindow;

/// The restoration content kind for Keeper browser windows.
pub(crate) const KIND: &str = "keeper.browser";

/// Register the Keeper browser-window restoration factory and attempt
/// restoration at startup. If no windows restore, open exactly one default
/// window. This is called once from `main.rs` at app startup.
///
/// Returns `true` if at least one window was restored.
pub(crate) fn register_and_restore(app: &Rc<KeeperApp>, cx: &mut App) -> bool {
    restoration::set_path(app.restoration_path.clone(), cx);

    let app_clone = app.clone();
    restoration::register_factory(
        KIND,
        move |snapshot, cx| restore_window(&app_clone, snapshot, cx),
        cx,
    );

    let report = restoration::restore(LaunchKind::Startup, cx);
    if report.restored.is_empty() {
        keeper_window::open_default(app, cx);
        false
    } else {
        true
    }
}

/// Restore one window from a snapshot. The window opens on the saved folder;
/// it then checks that folder in the background and falls back if needed.
fn restore_window(app: &Rc<KeeperApp>, snapshot: &WindowSnapshot, cx: &mut App) -> RestoreOutcome {
    let Some(descriptor) = BrowserDescriptor::from_json(snapshot.content.descriptor.clone()) else {
        return RestoreOutcome::Missing("malformed descriptor".into());
    };
    let request = WindowRequest::new(
        WindowRole::Document,
        "Keeper",
        snapshot.frame.map_or_else(
            || Bounds::centered(None, gpui::size(gpui::px(820.), gpui::px(520.)), cx),
            |frame| frame.bounds(),
        ),
    )
    .restore_id(snapshot.id);

    let Some(location) = app
        .provider
        .location_for(&descriptor.path)
        .or_else(|| app.provider.home())
    else {
        return RestoreOutcome::Missing("saved folder is not a location".into());
    };
    let app = app.clone();
    match window_controller::open(request, cx, move |id, window, cx| {
        cx.new(|cx| KeeperWindow::restore(id, &app, window, cx, location, descriptor))
    }) {
        Ok((id, _)) => RestoreOutcome::Restored(id),
        Err(error) => {
            eprintln!("keeper: could not restore a window: {error:#}");
            RestoreOutcome::Missing("the window did not open".into())
        }
    }
}

/// Persist all open windows' content descriptors and frames before shutdown.
/// Called once from `main.rs` on app quit.
pub(crate) fn persist_windows(cx: &mut App) {
    // Frames are persisted by Silvestris automatically. Content descriptors
    // are captured by each window on state changes. Persist the restoration
    // file here.
    if let Err(error) = restoration::persist(cx) {
        eprintln!("keeper: could not save window restoration: {error}");
    }
}

/// Bring the frontmost Keeper window forward, or open a new one if none
/// exist. Used for `OpenRequest::Activate`.
pub(crate) fn activate_or_open(app: &Rc<KeeperApp>, cx: &mut App) {
    match window_controller::frontmost(Some(WindowRole::Document), cx) {
        Some(id) => {
            window_controller::activate(id, cx);
        }
        None => keeper_window::open_default(app, cx),
    }
}
