//! Window restoration and multi-window lifecycle for Keeper.
//!
//! Registers one restoration factory for Keeper browser windows. On startup,
//! the factory reopens saved windows from their `BrowserDescriptor`s, with
//! safe fallbacks when a saved folder no longer exists. Window frames are
//! managed by Silvestris's restoration system, not stored in preferences.

use std::path::Path;
use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::Window;
use silvestris::file_browser::BrowserDescriptor;
use silvestris::file_browser::RestoredLocation;
use silvestris::restoration;
use silvestris::restoration::LaunchKind;
use silvestris::restoration::RestoreOutcome;
use silvestris::window_controller;
use silvestris::window_controller::AppWindowId;
use silvestris::window_controller::ContentDescriptor;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;

use crate::app::KeeperApp;
use crate::keeper_window::KeeperWindow;
use crate::persistence::restoration_path;

/// The restoration content kind for Keeper browser windows.
pub(crate) const KIND: &str = "keeper.browser";

/// Register the Keeper browser-window restoration factory and attempt
/// restoration at startup. If no windows restore, open exactly one default
/// window. This is called once from `main.rs` at app startup.
///
/// Returns `true` if at least one window was restored.
pub fn register_and_restore(app: &Rc<KeeperApp>, cx: &mut App) -> bool {
    restoration::set_path(restoration_path(), cx);

    let app_clone = app.clone();
    restoration::register_factory(
        KIND,
        move |snapshot, cx| restore_window(&app_clone, snapshot, cx),
        cx,
    );

    let report = restoration::restore(LaunchKind::Startup, cx);
    if report.restored.is_empty() {
        // No windows to restore: open one default window.
        let app = app.clone();
        let _ = window_controller::open(
            WindowRequest::new(
                WindowRole::Document,
                "Keeper",
                Bounds::centered(None, gpui::size(gpui::px(820.), gpui::px(520.)), cx),
            ),
            cx,
            move |_id, window, cx| {
                cx.new(|cx| {
                    KeeperWindow::new(_id, &app, window, cx, Path::new(""))
                        .expect("a Keeper window opens")
                })
            },
        );
        false
    } else {
        true
    }
}

/// Restore one window from a snapshot. Validates the saved folder and falls
/// back gracefully when it no longer exists.
fn restore_window(
    app: &Rc<KeeperApp>,
    snapshot: &silvestris::restoration::WindowSnapshot,
    cx: &mut App,
) -> RestoreOutcome {
    let descriptor: BrowserDescriptor =
        match BrowserDescriptor::from_json(snapshot.content.descriptor.clone()) {
            Some(d) => d,
            None => return RestoreOutcome::Missing("malformed descriptor".into()),
        };

    // Validate the saved folder.
    let location =
        match descriptor.location(|path| std::fs::metadata(path).is_ok_and(|m| m.is_dir())) {
            RestoredLocation::Exact(path) => path,
            RestoredLocation::Ancestor(parent) => {
                eprintln!(
                    "keeper: saved folder is gone; showing its parent ({})",
                    parent.display()
                );
                parent
            }
            RestoredLocation::Missing => {
                eprintln!("keeper: saved folder is missing; opening default location");
                return RestoreOutcome::Missing("saved folder is missing".into());
            }
            _ => {
                eprintln!("keeper: unknown restoration location; opening default");
                return RestoreOutcome::Missing("unknown restoration location".into());
            }
        };

    let request = WindowRequest::new(
        WindowRole::Document,
        "Keeper",
        snapshot.frame.map_or(
            Bounds::centered(None, gpui::size(gpui::px(820.), gpui::px(520.)), cx),
            |frame| frame.bounds(),
        ),
    )
    .restore_id(snapshot.id);

    let app = app.clone();
    let descriptor_clone = descriptor.clone();
    let window_id = snapshot.id;
    match window_controller::open(request, cx, move |_id, window, cx| {
        let _ = _id;
        cx.new(|cx| {
            KeeperWindow::restore(window_id, &app, window, cx, &location, descriptor_clone)
                .expect("a restored Keeper window opens")
        })
    }) {
        Ok((id, _)) => RestoreOutcome::Restored(id),
        Err(_) => RestoreOutcome::Missing("the window did not open".into()),
    }
}

/// Persist all open windows' content descriptors and frames before shutdown.
/// Called once from `main.rs` on app quit.
pub fn persist_windows(_app: &Rc<KeeperApp>, cx: &mut App) {
    // Frames are persisted by Silvestris automatically. Content descriptors
    // are captured by each window on state changes. Persist the restoration
    // file here.
    if let Err(error) = restoration::persist(cx) {
        eprintln!("keeper: could not save window restoration: {error}");
    }
}

/// Bring an existing Keeper window forward, or open a new one if none exist.
/// Used for `OpenRequest::Activate`.
pub fn activate_or_open(app: &Rc<KeeperApp>, cx: &mut App) {
    let records = window_controller::records(cx);
    if records.is_empty() {
        let app = app.clone();
        let _ = window_controller::open(
            WindowRequest::new(
                WindowRole::Document,
                "Keeper",
                Bounds::centered(None, gpui::size(gpui::px(820.), gpui::px(520.)), cx),
            ),
            cx,
            move |_id, window, cx| {
                let app = app.clone();
                cx.new(|cx| {
                    KeeperWindow::new(_id, &app, window, cx, Path::new(""))
                        .expect("a Keeper window opens")
                })
            },
        );
    } else {
        // Bring the most recently active window forward.
        let _ = window_controller::activate(records[0].id, cx);
    }
}
