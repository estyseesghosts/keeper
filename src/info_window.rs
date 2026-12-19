//! Get Info windows built on `FileInfoView`.
//!
//! Each window is a `WindowRole::Utility` owned by its originating Keeper
//! window and stays on the items it was opened for, whatever is selected
//! later. HIG-09 Windows says an Info window is not a panel: it appears in the
//! Window menu and does not hide when the application is inactive. The window
//! title ("`<name>` Info") appears in both the frame and the Window menu.

use std::rc::Rc;

use gpui::point;
use gpui::px;
use gpui::size;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::SharedString;
use silvestris::file_browser::info::view::FileInfoView;
use silvestris::file_browser::info::StandardTypes;
use silvestris::file_browser::FileBrowserModel;
use silvestris::file_browser::FileTarget;
use silvestris::window_controller;
use silvestris::window_controller::AppWindowId;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;

use crate::app::KeeperApp;

/// The most Get Info windows one command opens. Every item has its own
/// window; a selection larger than this opens the first ones only. Estimated.
const MOST_WINDOWS: usize = 10;

/// Offset between stacked Info windows, so a new one does not hide the last.
/// Estimated.
const CASCADE: f32 = 20.0;

/// The Get Info windows of one Keeper window.
pub(crate) struct InfoWindows {
    app: Rc<KeeperApp>,
    owner: AppWindowId,
    /// Oldest first. A window may since have been closed.
    opened: Vec<OpenedInfo>,
}

struct OpenedInfo {
    subject: FileTarget,
    id: AppWindowId,
}

/// Width of the 10.6 Get Info window, measured from the HIG-09 captures (266 px).
const INFO_WIDTH: f32 = 266.;
/// Estimated height: the real window is as tall as its sections.
const INFO_HEIGHT: f32 = 340.;

impl InfoWindows {
    /// No windows yet, for the window `owner`.
    pub(crate) fn new(app: &Rc<KeeperApp>, owner: AppWindowId) -> Self {
        Self {
            app: app.clone(),
            owner,
            opened: Vec::new(),
        }
    }

    /// The Info windows still open, oldest first.
    #[cfg(test)]
    pub(crate) fn open_windows(&self, cx: &App) -> Vec<AppWindowId> {
        self.opened
            .iter()
            .map(|info| info.id)
            .filter(|id| window_controller::record(*id, cx).is_some())
            .collect()
    }

    /// Open a window for each of `targets`, bringing forward any that already
    /// has one. Returns how many items beyond [`MOST_WINDOWS`] got no window.
    pub(crate) fn show(&mut self, targets: Vec<FileTarget>, cx: &mut App) -> Result<usize, String> {
        self.opened
            .retain(|info| window_controller::record(info.id, cx).is_some());
        let skipped = targets.len().saturating_sub(MOST_WINDOWS);
        for target in targets.into_iter().take(MOST_WINDOWS) {
            self.show_subject(target, cx)?;
        }
        Ok(skipped)
    }

    /// Close windows whose subject disappeared from a complete parent listing.
    pub(crate) fn reconcile_listing(
        &mut self,
        model: &gpui::Entity<FileBrowserModel>,
        cx: &mut App,
    ) {
        let model = model.read(cx);
        if !model.warnings().is_empty() {
            return;
        }
        let controller = model.controller().read(cx);
        let missing: Vec<_> = self
            .opened
            .iter()
            .filter(|info| {
                &info.subject.parent == model.location()
                    && controller.index_of(&info.subject.entry.id).is_none()
            })
            .map(|info| info.id)
            .collect();
        self.opened.retain(|info| !missing.contains(&info.id));
        for id in missing {
            window_controller::close(id, cx);
        }
    }

    fn show_subject(&mut self, subject: FileTarget, cx: &mut App) -> Result<(), String> {
        if let Some(info) = self
            .opened
            .iter()
            .find(|info| info.subject.entry.location == subject.entry.location)
        {
            window_controller::activate(info.id, cx);
            return Ok(());
        }
        let offset = px(CASCADE * self.opened.len() as f32);
        let mut bounds = Bounds::centered(None, size(px(INFO_WIDTH), px(INFO_HEIGHT)), cx);
        bounds.origin += point(offset, offset);
        let title: SharedString = format!("{} Info", subject.entry.name).into();
        let request =
            WindowRequest::new(WindowRole::Utility, title.clone(), bounds).parent(self.owner);
        let provider = self.app.provider.clone();
        let targets = vec![subject.clone()];
        // `FileInfoView` draws its own panel frame, so it is the whole window.
        let opened = window_controller::open(request, cx, move |_, _, cx| {
            cx.new(|cx| {
                let mut view =
                    FileInfoView::with_title(title, provider, Rc::new(StandardTypes), cx);
                view.set_targets(targets, cx);
                view
            })
        });
        match opened {
            Ok((id, _)) => {
                self.opened.push(OpenedInfo { subject, id });
                Ok(())
            }
            Err(error) => Err(format!("{error:#}")),
        }
    }
}
