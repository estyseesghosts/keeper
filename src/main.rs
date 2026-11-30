//! Keeper: a basic Snow Leopard-style file manager built on Silvestris.

use gpui::px;
use gpui::size;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::IntoElement;
use gpui::Render;
use gpui::Window;
use silvestris::chrome::WindowFrame;
use silvestris::file_browser::FileProvider;
use silvestris::host;
use silvestris::host::OpenRequest;
use silvestris::window_controller;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;
use silvestris::ThemePreference;
use std::path::PathBuf;
use std::rc::Rc;

use crate::app::KeeperApp;
use crate::browser::KeeperBrowser;
use crate::keeper_window::KeeperWindow;

mod app;
mod browser;
mod commands;
mod info_window;
mod keeper_window;
mod menus;
mod operations;
mod persistence;
mod preferences;
mod restoration;
mod search;
mod sidebar;

/// Where a brand-new Keeper window opens: the provider's home location, or
/// the current directory as a fallback.
pub(crate) fn default_location(app: &Rc<KeeperApp>) -> PathBuf {
    app.provider
        .home()
        .and_then(|location| app.provider.resolve(&location))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

fn open_keeper_window(cx: &mut App, app: &Rc<KeeperApp>) {
    let path = default_location(app);
    let request = WindowRequest::new(
        WindowRole::Document,
        "Keeper",
        Bounds::centered(None, size(px(820.), px(520.)), cx),
    );
    let opened = window_controller::open(request, cx, |id, window, cx| {
        cx.new(|cx| {
            KeeperWindow::new(id, app, window, cx, &path)
                .or_else(|| KeeperWindow::new(id, app, window, cx, std::path::Path::new("")))
                .expect("a Keeper window opens")
        })
    });
    if let Err(error) = opened {
        eprintln!("could not open the Keeper window: {error:#}");
    }
}

/// Handle an operating-system file-open or activation request.
///
/// Paths that are directories open in a Keeper window; ordinary files open
/// through the host default handler. An activation with no paths brings an
/// existing window to the front or opens a new one.
fn handle_open_request(request: &OpenRequest, app: &Rc<KeeperApp>, cx: &mut App) {
    match request {
        OpenRequest::Files(paths) => {
            for path in paths {
                let Some(location) = app.provider.location_for(path) else {
                    // Not a location the provider knows; try the host.
                    if let Err(error) = host::open_with(path, None, cx) {
                        eprintln!("keeper: could not open {path:?}: {error}");
                    }
                    continue;
                };
                let metadata = std::fs::metadata(path);
                if metadata.is_ok_and(|m| m.is_dir()) {
                    let request = WindowRequest::new(
                        WindowRole::Document,
                        "Keeper",
                        Bounds::centered(None, size(px(820.), px(520.)), cx),
                    );
                    let app = app.clone();
                    let _ = window_controller::open(request, cx, move |id, window, cx| {
                        cx.new(|cx| {
                            KeeperWindow::new(id, &app, window, cx, path)
                                .expect("a Keeper window opens")
                        })
                    });
                } else if let Err(error) = host::open_with(path, None, cx) {
                    eprintln!("keeper: could not open {path:?}: {error}");
                }
            }
        }
        OpenRequest::Activate => {
            restoration::activate_or_open(app, cx);
        }
        OpenRequest::Urls(_) => {
            // Out of scope for this pass.
        }
    }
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
            restoration::persist_windows(&app, cx);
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
