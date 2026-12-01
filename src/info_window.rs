//! Get Info windows built on `FileInfoView`.
//!
//! Each window is a `WindowRole::Panel` owned by its originating Keeper window
//! and stays on the items it was opened for, whatever is selected later. The
//! window title ("<name> Info") appears in both the frame and the Window menu.

use std::collections::HashSet;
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

/// Beyond this many items, one summary window replaces a window per item.
/// Estimated.
const MOST_SEPARATE_WINDOWS: usize = 10;

/// Offset between stacked Info windows, so a new one does not hide the last.
/// Estimated.
const CASCADE: f32 = 20.0;

/// The Get Info windows of one Keeper window.
pub struct InfoWindows {
    app: Rc<KeeperApp>,
    owner: AppWindowId,
    /// Oldest first. A window may since have been closed.
    opened: Vec<OpenedInfo>,
}

struct OpenedInfo {
    subject: Vec<FileTarget>,
    id: AppWindowId,
}

/// Width of the 10.6 Get Info window, measured from the HIG-09 captures (266 px).
const INFO_WIDTH: f32 = 266.;
/// Estimated height: the real window is as tall as its sections.
const INFO_HEIGHT: f32 = 340.;

impl InfoWindows {
    /// No windows yet, for the window `owner`.
    pub fn new(app: &Rc<KeeperApp>, owner: AppWindowId) -> Self {
        Self {
            app: app.clone(),
            owner,
            opened: Vec::new(),
        }
    }

    /// The Info windows still open, oldest first.
    #[cfg(test)]
    pub fn open_windows(&self, cx: &App) -> Vec<AppWindowId> {
        self.opened
            .iter()
            .map(|info| info.id)
            .filter(|id| window_controller::record(*id, cx).is_some())
            .collect()
    }

    /// Open a window for each of `targets`, bringing forward any that already
    /// has one. A very large selection gets a single summary window instead.
    pub fn show(&mut self, targets: Vec<FileTarget>, cx: &mut App) -> Result<(), String> {
        self.opened
            .retain(|info| window_controller::record(info.id, cx).is_some());
        if targets.len() > MOST_SEPARATE_WINDOWS {
            return self.show_subject(targets, cx);
        }
        for target in targets {
            self.show_subject(vec![target], cx)?;
        }
        Ok(())
    }

    /// Close windows whose subject disappeared from a complete parent listing.
    pub fn reconcile_listing(&mut self, model: &gpui::Entity<FileBrowserModel>, cx: &mut App) {
        let model = model.read(cx);
        if !model.warnings().is_empty() {
            return;
        }
        let controller = model.controller().read(cx);
        let missing: Vec<_> = self
            .opened
            .iter()
            .filter(|info| {
                info.subject.iter().any(|target| {
                    &target.parent == model.location()
                        && controller.index_of(&target.entry.id).is_none()
                })
            })
            .map(|info| info.id)
            .collect();
        self.opened.retain(|info| !missing.contains(&info.id));
        for id in missing {
            window_controller::close(id, cx);
        }
    }

    fn show_subject(&mut self, subject: Vec<FileTarget>, cx: &mut App) -> Result<(), String> {
        if let Some(info) = self
            .opened
            .iter()
            .find(|info| same_targets(&info.subject, &subject))
        {
            window_controller::activate(info.id, cx);
            return Ok(());
        }
        let offset = px(CASCADE * self.opened.len() as f32);
        let mut bounds = Bounds::centered(None, size(px(INFO_WIDTH), px(INFO_HEIGHT)), cx);
        bounds.origin += point(offset, offset);
        let title = panel_title(&subject);
        let request =
            WindowRequest::new(WindowRole::Panel, title.clone(), bounds).parent(self.owner);
        let provider = self.app.provider.clone();
        let targets = subject.clone();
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

/// Whether two selections name the same entries. `FileTarget` has no
/// `PartialEq`.
fn same_targets(a: &[FileTarget], b: &[FileTarget]) -> bool {
    match (a, b) {
        ([a], [b]) => a.entry.location == b.entry.location,
        _ if a.len() != b.len() => false,
        _ => {
            let locations: HashSet<_> = a.iter().map(|target| &target.entry.location).collect();
            locations == b.iter().map(|target| &target.entry.location).collect()
        }
    }
}

/// "<name> Info" for one item, "Multiple Items Info" for several.
fn panel_title(targets: &[FileTarget]) -> SharedString {
    match targets {
        [only] => format!("{} Info", only.entry.name).into(),
        _ => "Multiple Items Info".into(),
    }
}
