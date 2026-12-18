//! Keeper: a basic Snow Leopard-style file manager built on Silvestris.
// xtask-allow-file(non-leaf-module): the crate root is the entry point; the
// module list, the open-request handlers and `main` stay together by design.

use gpui::App;
use silvestris::host;
use silvestris::host::OpenRequest;
use silvestris::ThemePreference;
use std::path::PathBuf;
use std::rc::Rc;

use crate::app::KeeperApp;

mod app;
mod browser;
mod commands;
mod go_to_folder;
mod info_window;
mod keeper_window;
mod menus;
mod operations;
mod persistence;
mod preferences;
mod restoration;
mod search;
mod sidebar;
mod status;
mod status_ledger;
mod toolbar;
#[cfg(test)]
mod window_tests;

/// Handle an operating-system file-open or activation request.
///
/// Paths that are directories open in a Keeper window; ordinary files open
/// through the host default handler. An activation with no paths brings an
/// existing window to the front or opens a new one.
fn handle_open_request(request: &OpenRequest, app: &Rc<KeeperApp>, cx: &mut App) {
    match request {
        OpenRequest::Files(paths) => open_paths(paths.clone(), app, cx),
        OpenRequest::Activate => restoration::activate_or_open(app, cx),
        OpenRequest::Urls(_) => {
            // Out of scope for this pass.
        }
    }
}

/// Classify host paths off the UI thread, then open each one.
fn open_paths(paths: Vec<PathBuf>, app: &Rc<KeeperApp>, cx: &mut App) {
    let classify = cx.background_executor().spawn(async move {
        paths
            .into_iter()
            .map(|path| {
                let is_directory = path.is_dir();
                (path, is_directory)
            })
            .collect::<Vec<_>>()
    });
    let app = app.clone();
    cx.spawn(async move |cx| {
        let classified = classify.await;
        cx.update(|cx| {
            for (path, is_directory) in classified {
                if is_directory {
                    if let Err(error) = keeper_window::open(&app, &path, cx) {
                        eprintln!("keeper: could not open {path:?}: {error}");
                    }
                } else if let Err(error) = host::open_with(&path, None, cx) {
                    eprintln!("keeper: could not open {path:?}: {error}");
                }
            }
        });
    })
    .detach();
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        if let Err(error) = silvestris::init(ThemePreference::default(), cx) {
            eprintln!("could not start Silvestris: {error:#}");
            cx.quit();
            return;
        }
        host::install_platform(cx);
        let app = Rc::new(KeeperApp::new(cx));
        let app_handler = app.clone();
        host::set_open_handler(
            move |request, cx| {
                handle_open_request(request, &app_handler, cx);
            },
            cx,
        );
        // Deliver any requests that arrived before the handler was installed.
        for request in host::take_pending(cx) {
            handle_open_request(&request, &app, cx);
        }
        // Attempt restoration; if no windows restore, open one default window.
        restoration::register_and_restore(&app, cx);
        cx.activate(true);
        // Persist restoration state on quit.
        cx.on_app_quit(move |cx| {
            restoration::persist_windows(cx);
            async {}
        })
        .detach();
        // Quit when the last window closes (simple cross-platform policy).
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });
}
