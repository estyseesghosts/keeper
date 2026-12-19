//! A window-local file browser: one model, one view, one command registry.
//!
//! `KeeperBrowser` is the window's only source of truth for location,
//! history, view mode, sort and selection. It owns a `FileBrowserModel` and a
//! `FileBrowserView`, installs Silvestris's browser commands into a
//! window-local `CommandRegistry`, and exposes descriptor capture/apply for
//! restoration. One `KeeperWindow` owns exactly one `KeeperBrowser`; there
//! are no tabs in this pass.

use std::rc::Rc;

use gpui::AnyWindowHandle;
use gpui::App;
use gpui::AppContext;
use gpui::Context;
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
use silvestris::file_browser::FileSort;
use silvestris::file_browser::FileSortKey;
use silvestris::file_browser::FileTarget;
use silvestris::file_browser::LocationEntry;
use silvestris::file_browser::LocationEntryEvent;
use silvestris::host;
use silvestris::operations::OperationQueueEvent;
use silvestris::operations::OperationRequest;
use silvestris::transient::TransientLayer;
use silvestris_controls::path_control::LocationId;

use crate::app::KeeperApp;
use crate::go_to_folder;
use crate::keeper_window;
use crate::status;
use crate::status::Reporter;

/// One window's browser.
pub(crate) struct KeeperBrowser {
    pub model: Entity<FileBrowserModel>,
    pub view: Entity<FileBrowserView>,
    pub registry: Entity<CommandRegistry>,
    _subscriptions: Vec<Subscription>,
}

/// Whether opening a folder should open a new window instead of navigating
/// the current one. Read at action time so a changed preference applies at
/// once.
pub(crate) fn opens_folders_in_new_window(app: &KeeperApp, cx: &App) -> bool {
    app.preferences.read(cx).value().open_folders_in_new_window
}

impl KeeperBrowser {
    /// Show `location` in a new browser that reports to `reporter`.
    pub(crate) fn new(
        app: &Rc<KeeperApp>,
        reporter: &Reporter,
        window: &mut Window,
        cx: &mut App,
        location: LocationId,
    ) -> Self {
        let provider: Rc<dyn FileProvider> = app.provider.clone();
        let model = cx.new(|cx| FileBrowserModel::new(provider, location, cx));
        let owner = window.window_handle();
        let options = Self::view_options(app.clone(), reporter.clone(), owner);
        let view = cx.new(|cx| {
            let mut view = FileBrowserView::new(model.clone(), options, window, cx);
            Self::show_default_list_columns(&mut view, cx);
            // Finder opens sorted by name and marks that column's header.
            view.set_sort(
                FileSort::new(FileSortKey::Name, FileSortKey::Name.default_direction()),
                cx,
            );
            view
        });
        let registry = cx.new(|_| CommandRegistry::default());
        let transient_layer = cx.new(|cx| TransientLayer::new(window, cx));
        let location_entry = cx.new(|cx| {
            LocationEntry::new(model.clone(), "goto-location", transient_layer, window, cx)
        });
        let command_options = Self::command_options(
            app,
            reporter,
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
            Err(error) => {
                eprintln!("keeper: could not install browser commands: {error}");
                reporter.status("File commands are not available in this window.", cx);
            }
        }
        subscriptions.push(cx.subscribe(&view, {
            let app = app.clone();
            let reporter = reporter.clone();
            let model = model.clone();
            move |_, event, cx| match event {
                FileBrowserViewEvent::Dropped(request) => {
                    reporter.submit(&app, request.clone(), owner, cx);
                }
                FileBrowserViewEvent::DropRejected(rejection) => {
                    reporter.status(status::rejection_message(*rejection), cx);
                }
                FileBrowserViewEvent::Failed(error) => {
                    eprintln!("keeper: browser error: {error}");
                    reporter.status(error.to_string(), cx);
                }
                FileBrowserViewEvent::Activated(targets) => {
                    Self::activate_targets(&app, &reporter, targets.clone(), &model, cx);
                }
                // Selection, navigation and menus are the window's concern.
                _ => {}
            }
        }));
        // Every window applies every report; each view decides whether its
        // folder was affected.
        subscriptions.push(cx.subscribe(&app.queue, {
            let reporter = reporter.clone();
            let view = view.downgrade();
            move |_, event, cx| {
                if let OperationQueueEvent::Finished { id, report } = event {
                    // Failure means the window closed during the operation.
                    let _unused = view.update(cx, |view, cx| view.apply_report(report, cx));
                    reporter.finished(*id, report, cx);
                }
            }
        }));
        // A resolved Go to Folder navigates, or opens a window when the
        // preference says so. The sheet shows rejections.
        subscriptions.push(cx.subscribe(&location_entry, {
            let app = app.clone();
            let model = model.clone();
            move |_, event, cx| {
                if let LocationEntryEvent::Resolved(location) = event {
                    if opens_folders_in_new_window(&app, cx) {
                        if let Some(path) = app.provider.resolve(location) {
                            if let Err(error) = keeper_window::open_folder(&app, &path, None, cx) {
                                eprintln!("keeper: {error}");
                            }
                            return;
                        }
                    }
                    model.update(cx, |model, cx| model.navigate(location.clone(), cx));
                }
            }
        }));
        Self {
            model,
            view,
            registry,
            _subscriptions: subscriptions,
        }
    }

    /// Build the view options: multiple selection, drops, and a rename
    /// callback that submits through the shared operation queue.
    fn view_options(
        app: Rc<KeeperApp>,
        reporter: Reporter,
        owner: AnyWindowHandle,
    ) -> FileBrowserViewOptions {
        FileBrowserViewOptions::new()
            .allows_multiple(true)
            .accepts_drops(true)
            .preserve_list_column_widths(true)
            .on_rename(move |_location, id, name, cx| {
                let Some(path) = app.provider.resolve(id) else {
                    reporter.status("That item can\u{2019}t be renamed.", cx);
                    return false;
                };
                let request = OperationRequest::Rename {
                    source: path,
                    new_name: name.into(),
                };
                reporter.submit(&app, request, owner, cx)
            })
    }

    /// Browser command options: `submit`, `open`, `reveal`, `home` and
    /// `go_to_location`.
    fn command_options(
        app: &Rc<KeeperApp>,
        reporter: &Reporter,
        model: Entity<FileBrowserModel>,
        view: Entity<FileBrowserView>,
        location_entry: Entity<LocationEntry>,
    ) -> BrowserCommandOptions {
        let mut options = BrowserCommandOptions::new();
        if let Some(home) = app.provider.home() {
            options = options.home(home);
        }
        options = options.submit({
            let app = app.clone();
            let reporter = reporter.clone();
            move |request, window, cx| {
                reporter.submit(&app, request, window.window_handle(), cx);
            }
        });
        options = options.open({
            let app = app.clone();
            let reporter = reporter.clone();
            let model = model.clone();
            move |targets, _window, cx| {
                Self::activate_targets(&app, &reporter, targets, &model, cx);
            }
        });
        options = options.reveal({
            let app = app.clone();
            move |targets, _window, cx| {
                Self::reveal_items(&app, targets, &model, &view, cx);
            }
        });
        // Go to Folder asks for a path in a sheet. Keeper has no undo, so
        // Silvestris publishes Undo as disabled.
        options.go_to_location(move |window, cx| go_to_folder::present(&location_entry, window, cx))
    }

    /// Activation policy for `browser.open` and double-click activation.
    ///
    /// A single selected folder navigates the current window. A single
    /// ordinary file opens through the host default handler. Multiple
    /// folders each open in a new Keeper window; multiple files each open
    /// through the host; mixed selections apply the rules per item.
    fn activate_targets(
        app: &Rc<KeeperApp>,
        reporter: &Reporter,
        targets: Vec<FileTarget>,
        model: &Entity<FileBrowserModel>,
        cx: &mut App,
    ) {
        let single = targets.len() == 1;
        for target in targets {
            let name = &target.entry.name;
            let Some(path) = app.provider.resolve(&target.entry.location) else {
                reporter.status(format!("\u{201c}{name}\u{201d} could not be opened."), cx);
                continue;
            };
            let opened = if !target.entry.is_dir {
                host::open_with(&path, None, cx).map_err(|error| error.to_string())
            } else if single {
                if opens_folders_in_new_window(app, cx) {
                    keeper_window::open_folder(app, &path, None, cx)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                } else {
                    model.update(cx, |model, cx| {
                        model.navigate(target.entry.location.clone(), cx);
                    });
                    Ok(())
                }
            } else {
                keeper_window::open(app, &path, cx)
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            };
            if let Err(error) = opened {
                eprintln!("keeper: could not open {}: {error}", path.display());
                reporter.status(format!("\u{201c}{name}\u{201d} could not be opened."), cx);
            }
        }
    }

    /// Reveal items: navigate to each item's parent and select the item.
    fn reveal_items(
        app: &Rc<KeeperApp>,
        targets: Vec<FileTarget>,
        model: &Entity<FileBrowserModel>,
        view: &Entity<FileBrowserView>,
        cx: &mut App,
    ) {
        for target in targets {
            model.update(cx, |model, cx| model.navigate(target.parent.clone(), cx));
            // The view selects the path once the listing arrives.
            let path = app.provider.resolve(&target.entry.location);
            view.update(cx, |view, cx| view.restore_position(path, None, cx));
        }
    }

    fn show_default_list_columns(
        view: &mut FileBrowserView,
        cx: &mut Context<'_, FileBrowserView>,
    ) {
        let mut settings = view.settings().clone();
        // Header divider spacing from the Snow Leopard Documents list capture.
        // The table fills the rest of the viewport with the final column.
        for column in &mut settings.columns {
            column.width = match column.id.as_str() {
                "name" => 300.0,
                "modified" => 181.0,
                "size" => 97.0,
                "kind" => 115.0,
                _ => continue,
            };
            column.visible = true;
        }
        view.apply_settings(settings, cx);
    }

    /// Capture the browser's current state for restoration. Host-owned fields
    /// (sidebar width) are added by the window before storing.
    #[must_use]
    pub(crate) fn capture_descriptor(&self, cx: &App) -> Option<BrowserDescriptor> {
        BrowserDescriptor::capture(self.view.read(cx), cx)
    }

    /// Apply a restored descriptor to the already-opened view. The location
    /// must already have been resolved by the caller.
    pub(crate) fn apply_descriptor(&mut self, descriptor: &BrowserDescriptor, cx: &mut App) {
        self.view.update(cx, |view, cx| {
            descriptor.apply(view, cx);
            if descriptor.columns.is_empty() {
                Self::show_default_list_columns(view, cx);
            }
        });
    }
}
