//! Submitting file operations.
//!
//! Silvestris's browser commands decide what Copy, Cut, Paste, Trash and
//! Duplicate do; Keeper only hands the resulting requests to the shared queue.

use std::sync::Arc;

use gpui::AnyWindowHandle;
use gpui::App;
use silvestris::file_browser::FileProvider;
use silvestris::operations::OperationRequest;

use crate::app::KeeperApp;

/// Queue `request`, so that conflict sheets appear over `owner`. Returns
/// `false` when the provider cannot perform file operations.
pub fn submit(
    app: &KeeperApp,
    request: OperationRequest,
    owner: AnyWindowHandle,
    cx: &mut App,
) -> bool {
    let Some(backend) = app.provider.operation_backend() else {
        eprintln!("keeper: the provider has no operation backend");
        return false;
    };
    let id = app.queue.update(cx, |queue, cx| {
        queue.submit(request, Arc::clone(&backend), cx)
    });
    app.presenter
        .update(cx, |presenter, _| presenter.set_owner(id, owner));
    true
}
