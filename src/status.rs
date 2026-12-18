//! How code outside the window's view reports to it: status messages and the
//! operations whose failures this window should show.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::AnyWindowHandle;
use gpui::App;
use gpui::SharedString;
use gpui::WeakEntity;
use silvestris::file_browser::transfer::DropRejection;
use silvestris::operations::OperationId;
use silvestris::operations::OperationReport;
use silvestris::operations::OperationRequest;
use silvestris::operations::OperationStatus;

use crate::app::KeeperApp;
use crate::keeper_window::KeeperWindow;
use crate::operations;
use crate::status_ledger::StatusLedger;

/// One window's reporting channel. Clones share the same window.
#[derive(Clone)]
pub(crate) struct Reporter {
    window: WeakEntity<KeeperWindow>,
    ledger: Rc<RefCell<StatusLedger<OperationId>>>,
}

impl Reporter {
    pub(crate) fn new(window: WeakEntity<KeeperWindow>) -> Self {
        Self {
            window,
            ledger: Rc::default(),
        }
    }

    pub(crate) fn message_shown(&self) {
        self.ledger.borrow_mut().message_shown();
    }

    /// Show `message` in the window's status area. Deferred, so it is safe
    /// while the window is updating and lands after pending navigation events.
    pub(crate) fn status(&self, message: impl Into<SharedString>, cx: &mut App) {
        let message = message.into();
        let window = self.window.clone();
        cx.defer(move |cx| {
            // Failure means the window closed; there is nobody to tell.
            let _unused = window.update(cx, |window, cx| window.set_status(message, cx));
        });
    }

    /// Queue `request` on behalf of this window. Returns `false`, with a
    /// status message, when it cannot be queued.
    pub(crate) fn submit(
        &self,
        app: &KeeperApp,
        request: OperationRequest,
        owner: AnyWindowHandle,
        cx: &mut App,
    ) -> bool {
        match operations::submit(app, request, owner, cx) {
            Some(id) => {
                self.ledger.borrow_mut().submitted(id);
                true
            }
            None => {
                self.status("File operations are not available here.", cx);
                false
            }
        }
    }

    /// Tell the window how an operation it submitted ended. Success clears
    /// messages older than the operation; operations from other windows are
    /// ignored.
    pub(crate) fn finished(&self, id: OperationId, report: &OperationReport, cx: &mut App) {
        let Some(finished) = self.ledger.borrow_mut().finished(&id) else {
            return;
        };
        match failure_summary(report) {
            Some(message) => {
                eprintln!("keeper: {message}");
                self.status(message, cx);
            }
            None if finished.has_newer_message => {}
            None => {
                let window = self.window.clone();
                let ledger = self.ledger.clone();
                let generation = ledger.borrow().generation();
                cx.defer(move |cx| {
                    if ledger.borrow().generation() != generation {
                        return;
                    }
                    // Failure means the window closed.
                    let _unused = window.update(cx, |window, cx| window.clear_status(cx));
                });
            }
        }
    }
}

/// One sentence for an operation that did not fully succeed.
fn failure_summary(report: &OperationReport) -> Option<String> {
    use silvestris::operations::ItemStatus;

    let status = report.status();
    let mut errors = report.items.iter().filter_map(|item| match &item.status {
        ItemStatus::Failed(error) => Some(error.to_string()),
        _ => None,
    });
    let first = errors.next();
    let failed = errors.count() + usize::from(first.is_some());
    let partly_moved = report
        .items
        .iter()
        .filter(|item| matches!(item.status, ItemStatus::PartiallyMoved { .. }))
        .count();
    if partly_moved > 0 {
        let mut message = if partly_moved == 1 {
            "The copy completed, but some source data was left in place.".to_string()
        } else {
            format!("{partly_moved} items were copied, but some source data was left in place.")
        };
        if let Some(error) = first {
            message.push_str(&format!(" Other items failed ({failed}). {error}"));
        }
        return Some(message);
    }
    let completed = report
        .items
        .iter()
        .any(|item| item.status == ItemStatus::Succeeded);
    match status {
        OperationStatus::Succeeded => None,
        OperationStatus::Cancelled => {
            completed.then(|| "The operation was stopped. Completed items were kept.".to_string())
        }
        OperationStatus::Partial | OperationStatus::Failed => {
            let count = if failed == 1 {
                "1 item".to_string()
            } else {
                format!("{failed} items")
            };
            let reason = first.map_or_else(String::new, |error| format!(": {error}"));
            Some(format!("{count} could not be processed{reason}"))
        }
        // A status added later is reported rather than silently dropped.
        _ => Some("The operation did not complete.".to_string()),
    }
}

/// Why a drop was refused, for the status area.
pub(crate) fn rejection_message(rejection: DropRejection) -> &'static str {
    match rejection {
        DropRejection::Empty => "There was nothing to drop.",
        DropRejection::IntoItself => "A folder can\u{2019}t be put inside itself.",
        DropRejection::AlreadyThere => "Those items are already there.",
        DropRejection::Unsupported => "That destination can\u{2019}t receive files.",
        _ => "Those items can\u{2019}t be dropped there.",
    }
}
