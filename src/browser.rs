//! A window-local file browser: one model, one view, one command registry.
//!
//! `KeeperBrowser` is the window's only source of truth for location,
//! history, view mode, sort and selection. It owns a `FileBrowserModel` and a
//! `FileBrowserView`, installs Silvestris's browser commands into a
//! window-local `CommandRegistry`, and exposes descriptor capture/apply for
//! restoration. One `KeeperWindow` owns exactly one `KeeperBrowser`; there
//! are no tabs in this pass.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::AnyWindowHandle;
use gpui::App;
use gpui::AppContext;
use gpui::Entity;
use gpui::Subscription;
use gpui::Window;
use silvestris::command::CommandRegistry;
use silvestris::file_browser::BrowserCommandOptions;
use silvestris::file_browser::BrowserDescriptor;
use silvestris::file_browser::FileBrowserModel;
use silvestris::file_browser::FileBrowserView;
use silvestris::file_browser::FileBrowserViewEvent;
use silvestris::file_browser::FileBrowserViewOptions;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::RestoredLocation;
use silvestris::file_browser::StdFsProvider;
use silvestris::operations::OperationRequest;

use crate::app::KeeperApp;

/// One window's browser.
pub struct KeeperBrowser {
    pub model: Entity<FileBrowserModel>,
    pub view: Entity<FileBrowserView>,
    pub registry: Entity<CommandRegistry>,
    _subscriptions: Vec<Subscription>,
    app: Rc<KeeperApp>,
    /// Handle of the window this browser belongs to, so operations report
    /// progress against the correct window.
    owner: AnyWindowHandle,
}

impl KeeperBrowser {
    /// Open `path` in a new browser. Returns `None` when the provider cannot
    /// resolve the path to a location.
    pub fn new(
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut App,
        path: &Path,
    ) -> Option<Self> {
        let Some(location) = app.provider.location_for(path) else {
            return None;
        };
        let provider: Rc<dyn FileProvider> = app.provider.clone();
        let model = cx.new(|cx| FileBrowserModel::new(provider, location, cx));
        let owner = window.window_handle();
        let app = app.clone();
        let options = Self::view_options(app.clone(), owner);
        let view = cx.new(|cx| FileBrowserView::new(model.clone(), options, window, cx));
        let registry = cx.new(|_| CommandRegistry::default());
        let command_options = Self::command_options(app.clone());
        let mut subscriptions = Vec::new();
        match silvestris::file_browser::install_browser_commands(
            &registry,
            &view,
            command_options,
            cx,
        ) {
            Ok(following) => subscriptions.push(following),
            Err(error) => eprintln!("keeper: could not install browser commands: {error}"),
        }
        let view_app = app.clone();
        let view_owner = owner.clone();
        subscriptions.push(cx.subscribe(&view, move |view, event, cx| {
            let app = view_app.clone();
            let owner = view_owner.clone();
            Self::route_event(&app, owner, &view, event, cx);
        }));
        Some(Self {
            model,
            view,
            registry,
            _subscriptions: subscriptions,
            app,
            owner,
        })
    }

    /// Build the view options: multiple selection, drops, and a rename
    /// callback that submits through the shared operation queue.
    fn view_options(app: Rc<KeeperApp>, owner: AnyWindowHandle) -> FileBrowserViewOptions {
        let rename_app = app.clone();
        let rename_owner = owner;
        FileBrowserViewOptions::new()
            .allows_multiple(true)
            .accepts_drops(true)
            .on_rename(move |_location, id, name, cx| {
                let Some(path) = rename_app.provider.resolve(id) else {
                    return false;
                };
                let request = OperationRequest::Rename {
                    source: path,
                    new_name: name.into(),
                };
                let Some(backend) = rename_app.provider.operation_backend() else {
                    return false;
                };
                let id = rename_app.queue.update(cx, |queue, cx| {
                    queue.submit(request, Arc::clone(&backend), cx)
                });
                rename_app
                    .presenter
                    .update(cx, |presenter, _| presenter.set_owner(id, rename_owner));
                true
            })
    }

    /// Browser command options. `submit` is wired to the shared queue; the
    /// commands a later task owns (Home, open, reveal, Go to Folder, Undo)
    /// are narrow placeholders that report "not implemented" rather than
    /// doing something incorrect.
    fn command_options(app: Rc<KeeperApp>) -> BrowserCommandOptions {
        let mut options = BrowserCommandOptions::new();
        if let Some(home) = app.provider.home() {
            options = options.home(home);
        }
        let submit_app = app.clone();
        options = options.submit(move |request, window, cx| {
            let Some(backend) = submit_app.provider.operation_backend() else {
                return;
            };
            let id = submit_app.queue.update(cx, |queue, cx| {
                queue.submit(request, Arc::clone(&backend), cx)
            });
            submit_app.presenter.update(cx, |presenter, _| {
                presenter.set_owner(id, window.window_handle())
            });
        });
        // Placeholders: Task 6 wires real open/reveal/home/go-to-folder and
        // Task 8 wires undo. Until then they report rather than misbehave.
        options = options.open(move |_targets, _window, _cx| {
            eprintln!("keeper: open is not yet implemented");
        });
        options = options.reveal(move |_targets, _window, _cx| {
            eprintln!("keeper: reveal is not yet implemented");
        });
        options = options.go_to_location(move |_window, _cx| {
            eprintln!("keeper: Go to Folder is not yet implemented");
        });
        options = options.undo(move |_window, _cx| {
            eprintln!("keeper: undo is not yet implemented");
        });
        options
    }

    /// Route `FileBrowserViewEvent`s through named handling code. A fallback
    /// arm covers `#[non_exhaustive]` events this pass does not handle.
    fn route_event(
        app: &Rc<KeeperApp>,
        owner: AnyWindowHandle,
        _view: &Entity<FileBrowserView>,
        event: &FileBrowserViewEvent,
        cx: &mut App,
    ) {
        match event {
            FileBrowserViewEvent::Dropped(request) => {
                let Some(backend) = app.provider.operation_backend() else {
                    return;
                };
                let id = app.queue.update(cx, |queue, cx| {
                    queue.submit(request.clone(), Arc::clone(&backend), cx)
                });
                app.presenter
                    .update(cx, |presenter, _| presenter.set_owner(id, owner));
            }
            FileBrowserViewEvent::DropRejected(rejection) => {
                eprintln!("keeper: drop rejected: {rejection:?}");
            }
            FileBrowserViewEvent::Failed(error) => {
                eprintln!("keeper: browser error: {error:?}");
            }
            FileBrowserViewEvent::Activated(_targets) => {
                eprintln!("keeper: activation is not yet implemented");
            }
            _ => {}
        }
    }

    /// The view entity the window renders.
    #[must_use]
    pub fn view(&self) -> Entity<FileBrowserView> {
        self.view.clone()
    }

    /// The command registry the window scopes commands to.
    #[must_use]
    pub fn registry(&self) -> Entity<CommandRegistry> {
        self.registry.clone()
    }

    /// Capture the browser's current state for restoration. Host-owned fields
    /// (sidebar width, toolbar layout) are added by the window before storing.
    #[must_use]
    pub fn capture_descriptor(&self, cx: &App) -> Option<BrowserDescriptor> {
        let view = self.view.read(cx);
        BrowserDescriptor::capture(&view, cx)
    }

    /// Apply a restored descriptor to the already-opened view. The location
    /// must already have been resolved by the caller.
    pub fn apply_descriptor(&mut self, descriptor: &BrowserDescriptor, cx: &mut App) {
        self.view.update(cx, |view, cx| {
            descriptor.apply(view, cx);
        });
    }

    /// Resolve where a restored descriptor should open. `readable` checks the
    /// host filesystem (it may block, so call it off the UI thread for remote
    /// volumes).
    #[must_use]
    pub fn resolve_location(
        descriptor: &BrowserDescriptor,
        readable: impl Fn(&std::path::Path) -> bool,
    ) -> RestoredLocation {
        descriptor.location(readable)
    }
}
