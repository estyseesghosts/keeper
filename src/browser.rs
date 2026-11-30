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
use silvestris::file_browser::FileTarget;
use silvestris::file_browser::LocationEntry;
use silvestris::file_browser::LocationEntryEvent;
use silvestris::file_browser::RestoredLocation;
use silvestris::file_browser::StdFsProvider;
use silvestris::host;
use silvestris::operations::OperationRequest;
use silvestris::transient::TransientLayer;
use silvestris::window_controller;
use silvestris::window_role::WindowRole;

use crate::app::KeeperApp;
use crate::keeper_window::KeeperWindow;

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
    /// Transient layer for dialogs such as Go to Folder.
    transient_layer: Entity<TransientLayer>,
    /// Go to Folder entry, created once and reused.
    location_entry: Entity<LocationEntry>,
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
        let transient_layer = cx.new(|cx| TransientLayer::new(window, cx));
        let location_entry = cx.new(|cx| {
            LocationEntry::new(
                model.clone(),
                "goto-location",
                transient_layer.clone(),
                window,
                cx,
            )
        });
        let command_options = Self::command_options(
            app.clone(),
            model.clone(),
            view.clone(),
            location_entry.clone(),
        );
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
        let route_model = model.clone();
        let route_view = view.clone();
        subscriptions.push(cx.subscribe(&view, move |view, event, cx| {
            let app = view_app.clone();
            let owner = view_owner.clone();
            Self::route_event(&app, owner, &route_model, &route_view, &view, event, cx);
        }));
        let entry_app = app.clone();
        let entry_model = model.clone();
        subscriptions.push(cx.subscribe(&location_entry, move |_, event, cx| {
            let app = entry_app.clone();
            let model = entry_model.clone();
            Self::handle_location_entry(&app, model, event, cx);
        }));
        Some(Self {
            model,
            view,
            registry,
            _subscriptions: subscriptions,
            app,
            owner,
            transient_layer,
            location_entry,
        })
    }

    /// Handle a resolved Go to Folder location: navigate the browser there.
    fn handle_location_entry(
        app: &Rc<KeeperApp>,
        model: Entity<FileBrowserModel>,
        event: &LocationEntryEvent,
        cx: &mut App,
    ) {
        match event {
            LocationEntryEvent::Resolved(location) => {
                model.update(cx, |model, cx| {
                    model.navigate(location.clone(), cx);
                });
                let _ = app;
            }
            LocationEntryEvent::Rejected(error) => {
                eprintln!("keeper: Go to Folder rejected: {error}");
                let _ = app;
            }
            LocationEntryEvent::Edited | LocationEntryEvent::Cancelled => {
                let _ = (app, model);
            }
            _ => {}
        }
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

    /// Browser command options. `submit` is real; `open`, `reveal`,
    /// `home`, and `go_to_location` are wired to Keeper's activation
    /// policy. `undo` remains a placeholder for Task 8.
    fn command_options(
        app: Rc<KeeperApp>,
        model: Entity<FileBrowserModel>,
        view: Entity<FileBrowserView>,
        location_entry: Entity<LocationEntry>,
    ) -> BrowserCommandOptions {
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
        // Activation policy: folder(s) navigate or open in new windows;
        // ordinary files open through the host default handler.
        let open_app = app.clone();
        let open_model = model.clone();
        options = options.open(move |targets, _window, cx| {
            Self::activate_targets(&open_app, targets, open_model.clone(), cx);
        });
        // Reveal: navigate to each item's enclosing folder and select it.
        let reveal_app = app.clone();
        let reveal_model = model.clone();
        let reveal_view = view.clone();
        options = options.reveal(move |targets, _window, cx| {
            Self::reveal_items(
                &reveal_app,
                targets,
                reveal_model.clone(),
                reveal_view.clone(),
                cx,
            );
        });
        // Go to Folder: show the LocationEntry dialog.
        let entry_app = app.clone();
        let entry_model = model.clone();
        let entry = location_entry.clone();
        options = options.go_to_location(move |window, cx| {
            let app = entry_app.clone();
            let model = entry_model.clone();
            let entry = entry.clone();
            cx.update_entity(&entry, |entry, cx| {
                entry.begin(window, cx);
            });
            let _ = (app, model);
        });
        // Undo remains unimplemented until Task 8.
        options = options.undo(move |_window, _cx| {
            eprintln!("keeper: undo is not yet implemented");
        });
        options
    }

    /// Activation policy for `browser.open` and double-click activation.
    ///
    /// A single selected folder navigates the current window. A single
    /// ordinary file opens through the host default handler. Multiple
    /// folders each open in a new Keeper window; multiple files each open
    /// through the host; mixed selections apply the rules per item.
    fn activate_targets(
        app: &Rc<KeeperApp>,
        targets: Vec<FileTarget>,
        model: Entity<FileBrowserModel>,
        cx: &mut App,
    ) {
        if targets.len() == 1 {
            let target = &targets[0];
            let Some(path) = app.provider.resolve(&target.entry.location) else {
                return;
            };
            if target.entry.is_dir {
                model.update(cx, |model, cx| {
                    model.navigate(target.entry.location.clone(), cx);
                });
            } else if let Err(error) = host::open_with(&path, None, cx) {
                eprintln!("keeper: could not open {path:?}: {error}");
            }
            return;
        }
        for target in targets {
            let Some(path) = app.provider.resolve(&target.entry.location) else {
                continue;
            };
            if target.entry.is_dir {
                // Open each folder in a new Keeper window.
                let request = window_controller::WindowRequest::new(
                    WindowRole::Document,
                    "Keeper",
                    gpui::Bounds::centered(None, gpui::size(gpui::px(820.), gpui::px(520.)), cx),
                );
                let app = app.clone();
                let _ = window_controller::open(request, cx, move |_id, window, cx| {
                    cx.new(|cx| {
                        KeeperWindow::new(&app, window, cx, &path).expect("a Keeper window opens")
                    })
                });
            } else if let Err(error) = host::open_with(&path, None, cx) {
                eprintln!("keeper: could not open {path:?}: {error}");
            }
        }
    }

    /// Reveal items: navigate to each item's parent and select the item.
    fn reveal_items(
        app: &Rc<KeeperApp>,
        targets: Vec<FileTarget>,
        model: Entity<FileBrowserModel>,
        view: Entity<FileBrowserView>,
        cx: &mut App,
    ) {
        for target in targets {
            let parent = target.parent.clone();
            let location = target.entry.location.clone();
            model.update(cx, |model, cx| {
                model.navigate(parent, cx);
            });
            // After the listing arrives, select the revealed item by path.
            let app = app.clone();
            view.update(cx, |view, cx| {
                view.restore_position(
                    Some(app.provider.resolve(&location).unwrap_or_default()),
                    None,
                    cx,
                );
            });
            let _ = app;
        }
    }

    /// Route `FileBrowserViewEvent`s through named handling code. A fallback
    /// arm covers `#[non_exhaustive]` events this pass does not handle.
    fn route_event(
        app: &Rc<KeeperApp>,
        owner: AnyWindowHandle,
        model: &Entity<FileBrowserModel>,
        _view: &Entity<FileBrowserView>,
        _view_entity: &Entity<FileBrowserView>,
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
            FileBrowserViewEvent::Activated(targets) => {
                let model = model.clone();
                Self::activate_targets(app, targets.clone(), model, cx);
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
