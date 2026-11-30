//! Separate Get Info panel using `FileInfoView`.
//!
//! A `WindowRole::Panel` associated with its originating Keeper window. It
//! shows details for the current selection and follows selection changes.

use std::rc::Rc;

use gpui::px;
use gpui::size;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::Context;
use gpui::Entity;
use gpui::IntoElement;
use gpui::Render;
use gpui::SharedString;
use gpui::Window;
use silvestris::chrome::WindowFrame;
use silvestris::file_browser::info::view::FileInfoView;
use silvestris::file_browser::info::StandardTypes;
use silvestris::file_browser::FileTarget;
use silvestris::window_controller;
use silvestris::window_controller::AppWindowId;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;

use crate::app::KeeperApp;

/// The Get Info panel of one Keeper window.
pub struct InfoPanel {
    owner: AppWindowId,
    info_view: Entity<FileInfoView>,
    /// The panel last opened; it may since have been closed.
    panel: Option<AppWindowId>,
    /// What the panel describes. Kept while the selection is empty.
    targets: Vec<FileTarget>,
}

impl InfoPanel {
    /// Create the panel, not yet open, for the window `owner`.
    pub fn new(app: &Rc<KeeperApp>, owner: AppWindowId, cx: &mut App) -> Self {
        let info_view =
            cx.new(|cx| FileInfoView::new(app.provider.clone(), Rc::new(StandardTypes), cx));
        Self {
            owner,
            info_view,
            panel: None,
            targets: Vec::new(),
        }
    }

    /// The open panel's window, if it is still open.
    pub fn open_window(&self, cx: &App) -> Option<AppWindowId> {
        self.panel
            .filter(|id| window_controller::record(*id, cx).is_some())
    }

    /// Show `targets`, opening the panel or bringing it forward. Does nothing
    /// for an empty selection.
    pub fn show(&mut self, targets: Vec<FileTarget>, cx: &mut App) -> Result<(), String> {
        if targets.is_empty() {
            return Ok(());
        }
        self.follow(targets, cx);
        if let Some(id) = self.open_window(cx) {
            window_controller::activate(id, cx);
            return Ok(());
        }
        let request = WindowRequest::new(
            WindowRole::Panel,
            panel_title(&self.targets),
            Bounds::centered(None, size(px(320.), px(400.)), cx),
        )
        .parent(self.owner);
        let info_view = self.info_view.clone();
        let opened = window_controller::open(request, cx, move |id, _window, cx| {
            cx.new(|_| PanelWindow { id, info_view })
        });
        match opened {
            Ok((id, _)) => {
                self.panel = Some(id);
                Ok(())
            }
            Err(error) => Err(format!("{error:#}")),
        }
    }

    /// Take in a new selection. An empty one keeps the last targets.
    pub fn follow(&mut self, targets: Vec<FileTarget>, cx: &mut App) {
        if targets.is_empty() || same_targets(&targets, &self.targets) {
            return;
        }
        self.targets = targets.clone();
        if let Some(id) = self.open_window(cx) {
            window_controller::set_title(id, panel_title(&targets), cx);
        }
        self.info_view
            .update(cx, |info, cx| info.set_targets(targets, cx));
    }
}

/// Whether two selections name the same entries. `FileTarget` has no
/// `PartialEq`.
fn same_targets(a: &[FileTarget], b: &[FileTarget]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.entry.location == y.entry.location)
}

/// "<name> Info" for one item, "Multiple Items Info" for several.
fn panel_title(targets: &[FileTarget]) -> SharedString {
    match targets {
        [only] => format!("{} Info", only.entry.name).into(),
        _ => "Multiple Items Info".into(),
    }
}

/// The panel window's content. The controller's record owns the title.
struct PanelWindow {
    id: AppWindowId,
    info_view: Entity<FileInfoView>,
}

impl Render for PanelWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = window_controller::record(self.id, cx)
            .map_or_else(|| "Info".into(), |record| record.title);
        WindowFrame::new(title)
            .role(WindowRole::Panel)
            .child(self.info_view.clone())
    }
}
