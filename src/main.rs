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
mod keeper_window;
mod persistence;
mod sidebar;

/// Where a brand-new Keeper window opens: the provider's home location, or
/// the current directory as a fallback.
fn default_location(app: &KeeperApp) -> PathBuf {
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
    let opened = window_controller::open(request, cx, |_id, window, cx| {
        cx.new(|cx| {
            KeeperWindow::new(app, window, cx, &path)
                .or_else(|| KeeperWindow::new(app, window, cx, std::path::Path::new("")))
                .expect("a Keeper window opens")
        })
    });
    if let Err(error) = opened {
        eprintln!("could not open the Keeper window: {error:#}");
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
        open_keeper_window(cx, &app);
        cx.activate(true);
    });
}
