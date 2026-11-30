//! Keeper: a basic Snow Leopard Finder lookalike built on Silvestris.

use gpui::div;
use gpui::px;
use gpui::size;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::Context;
use gpui::IntoElement;
use gpui::ParentElement;
use gpui::Render;
use gpui::Window;
use silvestris::chrome::WindowFrame;
use silvestris::host;
use silvestris::window_controller;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;
use silvestris::ThemePreference;
use std::rc::Rc;

use crate::app::FinderApp;

mod app;
mod browser;
mod persistence;

/// The first window is a placeholder: it proves the facade, the window
/// controller and the Aqua frame all come up. The browser arrives in a later
/// task. It holds a reference to the shared services so they stay alive for
/// the process.
struct PlaceholderWindow {
    _app: Rc<FinderApp>,
}

impl Render for PlaceholderWindow {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        WindowFrame::new("Keeper")
            .role(WindowRole::Document)
            .child(div().child("Keeper"))
    }
}

fn open_placeholder(cx: &mut App, app: Rc<FinderApp>) {
    let request = WindowRequest::new(
        WindowRole::Document,
        "Keeper",
        Bounds::centered(None, size(px(820.), px(520.)), cx),
    );
    let opened = window_controller::open(request, cx, |_id, _window, cx| {
        cx.new(|_| PlaceholderWindow { _app: app })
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
        let app = Rc::new(FinderApp::new(cx));
        open_placeholder(cx, app);
        cx.activate(true);
    });
}
