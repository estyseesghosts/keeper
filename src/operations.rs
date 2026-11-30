//! File operations: clipboard, copy/move/trash/duplicate, drag/drop and
//! context menus.
//!
//! `OperationCoordinator` is a thin layer over the shared operation queue and
//! presenter. It does not reimplement any file-operation engine; it only
//! translates app commands into `OperationRequest`s and associates each
//! submission with its originating window.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::App;
use gpui::AppContext;
use gpui::Entity;
use gpui::Point;
use gpui::Window;
use silvestris::command::CommandRegistry;
use silvestris::core::command::CommandId;
use silvestris::core::command::MenuEntry;
use silvestris::core::command::MenuModel;
use silvestris::file_browser::FileBrowserView;
use silvestris::file_browser::FileClipboard;
use silvestris::file_browser::FileClipboardContents;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileTarget;
use silvestris::file_browser::SystemFileClipboard;
use silvestris::menu::PopupMenu;
use silvestris::operations::OperationQueue;
use silvestris::operations::OperationRequest;

use crate::app::KeeperApp;
use crate::browser::KeeperBrowser;

/// Coordinates file operations: submits requests to the shared queue, sets
/// the operation owner for conflict sheets, routes clipboard state, and
/// builds context menus from the command registry.
pub struct OperationCoordinator {
    app: Rc<KeeperApp>,
    registry: Entity<CommandRegistry>,
}

impl OperationCoordinator {
    /// Create a coordinator for one window's browser.
    pub fn new(_app: &Rc<KeeperApp>, registry: Entity<CommandRegistry>, _cx: &mut App) -> Self {
        Self {
            app: _app.clone(),
            registry,
        }
    }

    /// Submit an `OperationRequest` to the shared queue, associating it with
    /// the originating window so conflicts appear against the correct window.
    pub fn submit(&self, request: OperationRequest, window: &mut Window, cx: &mut App) {
        let Some(backend) = self.app.provider.operation_backend() else {
            eprintln!("keeper: provider has no operation backend");
            return;
        };
        let id = self.app.queue.update(cx, |queue, cx| {
            queue.submit(request, Arc::clone(&backend), cx)
        });
        self.app.presenter.update(cx, |presenter, _| {
            presenter.set_owner(id, window.window_handle())
        });
    }

    /// Handle `FileBrowserViewEvent::Dropped`: submit the planned drop
    /// without recomputing destination semantics.
    pub fn handle_drop(&self, request: OperationRequest, window: &mut Window, cx: &mut App) {
        self.submit(request, window, cx);
    }

    /// Handle `FileBrowserViewEvent::DropRejected`: surface to the user.
    pub fn handle_drop_rejected(rejection: &silvestris::file_browser::DropRejection) {
        eprintln!("keeper: drop rejected: {rejection:?}");
    }

    /// Copy the selected paths to the clipboard.
    pub fn copy(&self, view: Entity<FileBrowserView>, cx: &mut App) {
        let paths = Self::selected_paths(&*self.app.provider, view, cx);
        if paths.is_empty() {
            return;
        }
        SystemFileClipboard.write(
            silvestris::file_browser::FileClipboardContents::new(paths, false),
            cx,
        );
    }

    /// Cut the selected paths to the clipboard.
    pub fn cut(&self, view: Entity<FileBrowserView>, cx: &mut App) {
        let paths = Self::selected_paths(&*self.app.provider, view, cx);
        if paths.is_empty() {
            return;
        }
        SystemFileClipboard.write(
            silvestris::file_browser::FileClipboardContents::new(paths, true),
            cx,
        );
    }

    /// Paste from the clipboard into the browser's current folder.
    pub fn paste(&self, view: Entity<FileBrowserView>, window: &mut Window, cx: &mut App) {
        let model = view.read(cx).model();
        let Some(here) = self.app.provider.resolve(model.read(cx).location()) else {
            return;
        };
        let _ = model;
        let held = SystemFileClipboard.read(cx);
        let Some(held) = held else {
            return;
        };
        let request = held.paste_into(here);
        self.submit(request, window, cx);
    }

    /// Trash the selected items.
    pub fn trash(&self, view: Entity<FileBrowserView>, window: &mut Window, cx: &mut App) {
        let paths = Self::selected_paths(&*self.app.provider, view, cx);
        if paths.is_empty() {
            return;
        }
        let request = OperationRequest::Trash { sources: paths };
        self.submit(request, window, cx);
    }

    /// Duplicate the selected items beside themselves.
    pub fn duplicate(&self, view: Entity<FileBrowserView>, window: &mut Window, cx: &mut App) {
        let paths = Self::selected_paths(&*self.app.provider, view, cx);
        if paths.is_empty() {
            return;
        }
        let request = OperationRequest::Duplicate { sources: paths };
        self.submit(request, window, cx);
    }

    /// Selected host paths for the browser's current selection.
    fn selected_paths(
        provider: &silvestris::file_browser::StdFsProvider,
        view: Entity<FileBrowserView>,
        cx: &App,
    ) -> Vec<PathBuf> {
        let view = view.read(cx);
        view.targets(cx)
            .iter()
            .filter_map(|target| provider.resolve(&target.entry.location))
            .collect()
    }

    /// Build context-menu entries from the command registry and current
    /// command descriptors. Enabled state is owned by the registry, not
    /// re-derived here.
    pub fn context_menu_entries(&self, view: Entity<FileBrowserView>, cx: &App) -> Vec<MenuEntry> {
        let view = view.read(cx);
        let targets = view.targets(cx);
        let has_selection = !targets.is_empty();
        let is_single = targets.len() == 1;
        drop(view);

        let mut entries: Vec<MenuEntry> = Vec::new();
        if has_selection {
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::OPEN,
            )));
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::REVEAL,
            )));
            if is_single {
                entries.push(MenuEntry::Command(CommandId::new(
                    silvestris::file_browser::commands::RENAME,
                )));
            }
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::COPY,
            )));
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::CUT,
            )));
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::DUPLICATE,
            )));
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::TRASH,
            )));
            entries.push(MenuEntry::Separator);
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::COPY_PATH,
            )));
            entries.push(MenuEntry::Command(CommandId::new(crate::commands::INFO)));
        } else {
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::NEW_FOLDER,
            )));
            entries.push(MenuEntry::Command(CommandId::new(
                silvestris::file_browser::commands::PASTE,
            )));
        }
        entries
    }

    /// Open a context menu at `position` for the current selection.
    pub fn open_context_menu(
        &mut self,
        view: Entity<FileBrowserView>,
        position: Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let entries = self.context_menu_entries(view, cx);
        let model = silvestris::core::command::MenuModel {
            label: "File".into(),
            entries,
        };
        let registry = self.registry.clone();
        let menu = cx.new(|cx| PopupMenu::new(model, registry, window, cx));
        menu.update(cx, |menu, cx| menu.open(position, window, cx));
        // Stash the menu so it stays alive while open.
        let _ = menu;
    }
}
