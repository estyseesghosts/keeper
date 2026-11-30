//! Separate Get Info panel using `FileInfoView`.
//!
//! A `WindowRole::Panel` associated with its originating Keeper window. It
//! shows details for the current selection and follows selection changes.

use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Context;
use gpui::Entity;
use gpui::IntoElement;
use gpui::Render;
use gpui::SharedString;
use gpui::Window;
use silvestris::chrome::WindowFrame;
use silvestris::file_browser::info::view::FileInfoView;
use silvestris::file_browser::info::StandardTypes;
use silvestris::file_browser::FileBrowserView;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileTarget;
use silvestris::window_controller;
use silvestris::window_role::WindowRole;

use crate::app::KeeperApp;

/// One Get Info panel, associated with a Keeper window.
pub struct InfoPanel {
    app: Rc<KeeperApp>,
    view: Entity<FileBrowserView>,
    info_view: Entity<FileInfoView>,
    panel_window: Option<window_controller::AppWindowId>,
    last_targets: Vec<FileTarget>,
}

impl InfoPanel {
    /// Create the panel (not yet opened) for a browser's view.
    pub fn new(app: &Rc<KeeperApp>, view: Entity<FileBrowserView>, cx: &mut App) -> Self {
        let info_view =
            cx.new(|cx| FileInfoView::new(app.provider.clone(), Rc::new(StandardTypes), cx));
        Self {
            app: app.clone(),
            view,
            info_view,
            panel_window: None,
            last_targets: Vec::new(),
        }
    }

    /// Open or activate the panel. If it already exists, bring it forward;
    /// otherwise create a new `WindowRole::Panel` window.
    pub fn open_or_activate(&mut self, cx: &mut App) {
        if let Some(id) = self.panel_window {
            let _ = window_controller::activate(id, cx);
            return;
        }
        let targets = self.current_targets(cx);
        if targets.is_empty() {
            return;
        }
        self.update_info_view(&targets, cx);
        let title = self.panel_title(&targets);
        let request = window_controller::WindowRequest::new(
            WindowRole::Panel,
            title,
            gpui::Bounds::centered(None, gpui::size(gpui::px(320.), gpui::px(400.)), cx),
        );
        let app = self.app.clone();
        let info_view = self.info_view.clone();
        let opened = window_controller::open(request, cx, move |id, _window, cx| {
            let _ = app;
            cx.new(|cx| PanelWindow { info_view })
        });
        if let Ok((id, _)) = opened {
            self.panel_window = Some(id);
        }
    }

    /// Update the info view's targets from the current selection.
    pub fn update_from_selection(&mut self, cx: &mut App) {
        let targets = self.current_targets(cx);
        if targets.is_empty() {
            return;
        }
        if Self::targets_same(&targets, &self.last_targets) {
            return;
        }
        self.last_targets = targets.clone();
        self.update_info_view(&targets, cx);
        // If the panel is open, refresh its title.
        if let Some(id) = self.panel_window {
            let title = self.panel_title(&targets);
            window_controller::set_title(id, title, cx);
        }
    }

    /// Current selection targets from the browser view.
    fn current_targets(&self, cx: &mut App) -> Vec<FileTarget> {
        let view = self.view.read(cx);
        view.targets(cx)
    }

    /// Compare two target lists by path identity. `FileTarget` does not
    /// implement `PartialEq`, so compare the resolved locations directly.
    fn targets_same(a: &[FileTarget], b: &[FileTarget]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        a.iter()
            .zip(b.iter())
            .all(|(x, y)| x.entry.location == y.entry.location)
    }

    /// Update the info view's targets.
    fn update_info_view(&mut self, targets: &[FileTarget], cx: &mut App) {
        let _ = cx.update_entity(&self.info_view, |info, cx| {
            info.set_targets(targets.to_vec(), cx);
        });
    }

    /// Panel title: "<name> Info" for one item, "Multiple Items Info" for many.
    fn panel_title(&self, targets: &[FileTarget]) -> SharedString {
        match targets.len() {
            1 => format!("{} Info", targets[0].entry.name).into(),
            _ => "Multiple Items Info".into(),
        }
    }
}

/// The panel window's render content.
struct PanelWindow {
    info_view: Entity<FileInfoView>,
}

impl Render for PanelWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        WindowFrame::new("Info")
            .role(WindowRole::Panel)
            .child(self.info_view.clone())
    }
}
