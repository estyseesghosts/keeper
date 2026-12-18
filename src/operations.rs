//! Submitting file operations.
//!
//! Silvestris's browser commands decide what Copy, Cut, Paste, Trash and
//! Duplicate do; Keeper only hands the resulting requests to the shared queue.

use std::sync::Arc;

use gpui::AnyWindowHandle;
use gpui::App;
use silvestris::file_browser::FileProvider;
use silvestris::operations::OperationId;
use silvestris::operations::OperationRequest;

use crate::app::KeeperApp;

/// Queue `request`, so that conflict sheets appear over `owner`. Returns
/// `None` when the provider cannot perform file operations.
pub(crate) fn submit(
    app: &KeeperApp,
    request: OperationRequest,
    owner: AnyWindowHandle,
    cx: &mut App,
) -> Option<OperationId> {
    let backend = app.provider.operation_backend()?;
    let id = app.queue.update(cx, |queue, cx| {
        queue.submit(request, Arc::clone(&backend), cx)
    });
    app.presenter
        .update(cx, |presenter, _| presenter.set_owner(id, owner));
    Some(id)
}
