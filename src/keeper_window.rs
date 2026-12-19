//! The Keeper window: unified toolbar, source-list sidebar, browser body and
//! bottom status bar.

use std::fmt;
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::div;
use gpui::px;
use gpui::size;
use gpui::AnyWindowHandle;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::Context;
use gpui::Div;
use gpui::Entity;
use gpui::IntoElement;
use gpui::ParentElement;
use gpui::Render;
use gpui::SharedString;
use gpui::Styled;
use gpui::Subscription;
use gpui::Task;
use gpui::Window;
use silvestris::bottom_bar;
use silvestris::chrome::WindowFrame;
use silvestris::command::CommandRegistry;
use silvestris::command::CommandScope;
use silvestris::controls::text_field::TextField;
use silvestris::controls::text_field::TextFieldEvent;
use silvestris::core::command::CommandDescriptor;
use silvestris::core::command::CommandId;
use silvestris::core::command::MenuEntry;
use silvestris::core::command::MenuModel;
use silvestris::core::layout::ShellGeometry;
use silvestris::file_browser::chrome;
use silvestris::file_browser::commands;
use silvestris::file_browser::BrowserDescriptor;
use silvestris::file_browser::FileBrowserEvent;
use silvestris::file_browser::FileBrowserViewEvent;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileViewMode;
use silvestris::file_browser::RestoredLocation;
use silvestris::menu::PopupMenu;
use silvestris::sidebar::Sidebar;
use silvestris::toolbar::Toolbar;
use silvestris::toolbar::ToolbarDisplayMode;
use silvestris::window_controller;
use silvestris::window_controller::AppWindowId;
use silvestris::window_controller::ContentDescriptor;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;
use silvestris_controls::path_control::LocationId;
use silvestris_views::source_list::SourceListEvent;

use crate::app::KeeperApp;
use crate::browser::KeeperBrowser;
use crate::info_window::InfoWindows;
use crate::menus;
use crate::preferences;
use crate::search::KeeperSearch;
use crate::sidebar::KeeperSidebar;
use crate::sidebar::SidebarAction;
use crate::status::Reporter;
use crate::toolbar;

/// Sidebar geometry estimated by the application. These are Keeper's visual
/// estimates, not HIG-mandated dimensions. `sidebar_rail` is zero so a hidden
/// sidebar becomes hidden rather than a Lotus-style icon rail.
const KEEPER_SHELL_GEOMETRY: ShellGeometry = ShellGeometry {
    sidebar_rail: 0.0,
    sidebar_min: 120.0,
    sidebar_max: 320.0,
    inspector_rail: 0.0,
    inspector_min: 0.0,
    inspector_max: 0.0,
    workspace_min: 320.0,
    hysteresis: 16.0,
};

/// Width of the status bar's icon size slider, estimated from the Finder.
const SLIDER_WIDTH: f32 = 80.0;

/// How long recoverable feedback occupies the status slot.
const STATUS_DURATION: Duration = Duration::from_secs(10);

/// Initial size of a normal Keeper window.
const INITIAL_SIZE: (f32, f32) = (820.0, 520.0);

/// Why a normal Keeper window could not be opened.
#[derive(Debug)]
pub(crate) enum OpenError {
    /// The provider has no location for this path.
    Unresolvable(PathBuf),
    /// No configured default, Home or current directory could be used.
    NoDefaultLocation,
    /// The platform refused to create the window.
    Window(String),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Unresolvable(path) => write!(f, "{} is not a location", path.display()),
            OpenError::NoDefaultLocation => f.write_str("no usable default location"),
            OpenError::Window(error) => write!(f, "the window did not open: {error}"),
        }
    }
}

/// Where a new window opens, and whether the configured default was skipped.
#[derive(Debug, PartialEq, Eq)]
struct DefaultLocation {
    path: PathBuf,
    unavailable_preference: Option<PathBuf>,
}

/// Pick the configured default, else Home, else the process directory.
/// `is_directory` may block on a disconnected volume, so callers run this off
/// the UI thread.
fn choose_default_location(
    preferred: Option<PathBuf>,
    home: Option<PathBuf>,
    current: Option<PathBuf>,
    is_directory: impl Fn(&Path) -> bool,
) -> Option<DefaultLocation> {
    let mut unavailable_preference = None;
    if let Some(path) = preferred {
        if is_directory(&path) {
            return Some(DefaultLocation {
                path,
                unavailable_preference,
            });
        }
        unavailable_preference = Some(path);
    }
    let path = [home, current]
        .into_iter()
        .flatten()
        .find(|path| is_directory(path))?;
    Some(DefaultLocation {
        path,
        unavailable_preference,
    })
}

/// Open a normal Keeper window showing `path`.
pub(crate) fn open(
    app: &Rc<KeeperApp>,
    path: &Path,
    cx: &mut App,
) -> Result<AppWindowId, OpenError> {
    let location = app
        .provider
        .location_for(path)
        .ok_or_else(|| OpenError::Unresolvable(path.to_path_buf()))?;
    let (width, height) = INITIAL_SIZE;
    let request = WindowRequest::new(
        WindowRole::Document,
        "Keeper",
        Bounds::centered(None, size(px(width), px(height)), cx),
    );
    let app = app.clone();
    window_controller::open(request, cx, move |id, window, cx| {
        cx.new(|cx| KeeperWindow::new(id, &app, window, cx, location))
    })
    .map(|(id, _)| id)
    .map_err(|error| OpenError::Window(format!("{error:#}")))
}

/// Select `path` in `handle` after the current update finishes. The view
/// selects it once the listing arrives.
fn select_in_window(handle: AnyWindowHandle, path: PathBuf, cx: &mut App) {
    let Some(keeper) = handle.downcast::<KeeperWindow>() else {
        return;
    };
    cx.defer(move |cx| {
        // Failure means the window closed before the selection ran.
        let _unused = keeper.update(cx, |window, _, cx| {
            window.browser.view.update(cx, |view, cx| {
                view.restore_position(Some(path), None, cx);
            });
        });
    });
}

/// Open `path` in a Keeper window, bringing an existing window at that
/// folder forward instead of making a duplicate. `selection` is selected once
/// the listing arrives.
pub(crate) fn open_folder(
    app: &Rc<KeeperApp>,
    path: &Path,
    selection: Option<PathBuf>,
    cx: &mut App,
) -> Result<AppWindowId, OpenError> {
    if let Some(id) = app.window_showing(path, cx) {
        // The source window may be the match, and it is on the stack now.
        cx.defer(move |cx| {
            if let Some(selection) = selection {
                if let Some(handle) = window_controller::record(id, cx).map(|record| record.handle)
                {
                    select_in_window(handle, selection, cx);
                }
            }
            window_controller::activate(id, cx);
        });
        return Ok(id);
    }
    let id = open(app, path, cx)?;
    if let Some(selection) = selection {
        if let Some(handle) = window_controller::record(id, cx).map(|record| record.handle) {
            select_in_window(handle, selection, cx);
        }
    }
    Ok(id)
}

/// Open a normal Keeper window at the default location. The location is
/// checked in the background, so the window appears once that answers.
pub(crate) fn open_default(app: &Rc<KeeperApp>, cx: &mut App) {
    let preferred = app.preferences.read(cx).value().default_location.clone();
    let home = app
        .provider
        .home()
        .and_then(|location| app.provider.resolve(&location));
    let choose = cx.background_executor().spawn(async move {
        let current = std::env::current_dir().ok();
        choose_default_location(preferred, home, current, Path::is_dir)
    });
    let app = app.clone();
    cx.spawn(async move |cx| {
        let chosen = choose.await;
        cx.update(|cx| {
            let Some(chosen) = chosen else {
                eprintln!("keeper: {}", OpenError::NoDefaultLocation);
                return;
            };
            if let Some(path) = &chosen.unavailable_preference {
                eprintln!(
                    "keeper: default location {path:?} is unavailable; opening {:?}",
                    chosen.path
                );
            }
            match open(&app, &chosen.path, cx) {
                Ok(id) => {
                    if chosen.unavailable_preference.is_some() {
                        show_status(id, "The default folder is unavailable.", cx);
                    }
                }
                Err(error) => eprintln!("keeper: {error}"),
            }
        });
    })
    .detach();
}

/// Show `message` in the status area of the Keeper window `id`.
fn show_status(id: AppWindowId, message: &'static str, cx: &mut App) {
    let window = window_controller::record(id, cx)
        .and_then(|record| record.handle.downcast::<KeeperWindow>());
    if let Some(window) = window {
        // Failure means the window already closed.
        let _unused = window.update(cx, |window, _, cx| window.set_status(message.into(), cx));
    }
}

/// The folder a restored window should show instead of its saved one, and
/// what to say about it. `None` when the saved folder is readable. Reads the
/// filesystem, so run it off the UI thread.
fn restoration_fallback(
    descriptor: &BrowserDescriptor,
    preferred: Option<PathBuf>,
    home: Option<PathBuf>,
    is_directory: impl Fn(&Path) -> bool,
) -> Option<(PathBuf, &'static str)> {
    match descriptor.location(&is_directory) {
        RestoredLocation::Exact(_) => None,
        RestoredLocation::Ancestor(parent) => Some((
            parent,
            "The saved folder is unavailable. Showing a folder that contains it.",
        )),
        // `Missing`, and any outcome added later.
        _ => choose_default_location(preferred, home, None, is_directory).map(|chosen| {
            (
                chosen.path,
                "The saved folder is unavailable. Showing the default folder.",
            )
        }),
    }
}

/// The commands of a browser context menu. The registry decides which are
/// enabled.
fn context_menu_entries(on_item: bool, several: bool) -> Vec<MenuEntry> {
    let command = |id: &str| MenuEntry::Command(CommandId::new(id));
    if !on_item {
        return vec![
            command(commands::NEW_FOLDER),
            command(commands::PASTE),
            command(commands::REFRESH),
        ];
    }
    let mut entries = vec![command(commands::OPEN), command(commands::REVEAL)];
    if !several {
        entries.push(command(commands::RENAME));
    }
    entries.extend([
        MenuEntry::Separator,
        command(commands::COPY),
        command(commands::CUT),
        command(commands::DUPLICATE),
        command(commands::TRASH),
        MenuEntry::Separator,
        command(commands::COPY_PATH),
        command(crate::commands::INFO),
    ]);
    entries
}

/// One Keeper window: toolbar, source-list sidebar, browser body, status bar.
pub(crate) struct KeeperWindow {
    id: AppWindowId,
    app: Rc<KeeperApp>,
    browser: KeeperBrowser,
    sidebar: KeeperSidebar,
    search: KeeperSearch,
    info_windows: InfoWindows,
    reporter: Reporter,
    /// The folder label, shared by the frame, native window and Window menu.
    title: SharedString,
    /// A recoverable failure, shown in place of the item count.
    status_message: Option<SharedString>,
    status_expiry: Option<Task<()>>,
    /// Whether the toolbar row is shown.
    toolbar_visible: bool,
    /// Whether the status bar is shown.
    status_bar_visible: bool,
    /// The restoration content last handed to the window controller.
    recorded_content: Option<serde_json::Value>,
    /// Pending context-menu entries and position, set by the `ContextMenu`
    /// event and opened on the next render.
    pending_menu: Option<(Vec<MenuEntry>, gpui::Point<gpui::Pixels>)>,
    /// Open context menu, kept alive while displayed.
    context_menu: Option<Entity<PopupMenu>>,
    /// Event reactions that live exactly as long as the window.
    _subscriptions: Vec<Subscription>,
}

/// What a window starts from.
enum InitialState {
    /// A fresh window, which takes the new-window preferences.
    New,
    /// A saved window, whose descriptor wins over the preferences.
    Restored(Box<BrowserDescriptor>),
}

impl KeeperWindow {
    /// Show `location` in a new Keeper window.
    pub(crate) fn new(
        id: AppWindowId,
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        location: LocationId,
    ) -> Self {
        Self::build(id, app, window, cx, location, &InitialState::New)
    }

    /// Restore a window from a saved `BrowserDescriptor` and location.
    pub(crate) fn restore(
        id: AppWindowId,
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        location: LocationId,
        descriptor: BrowserDescriptor,
    ) -> Self {
        let initial = InitialState::Restored(Box::new(descriptor));
        let initial = &initial;
        Self::build(id, app, window, cx, location, initial)
    }

    fn build(
        id: AppWindowId,
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        location: LocationId,
        initial: &InitialState,
    ) -> Self {
        let reporter = Reporter::new(cx.weak_entity());
        let mut browser = KeeperBrowser::new(app, &reporter, window, cx, location);
        app.note_window_location(id, app.provider.resolve(browser.model.read(cx).location()));
        let restored_sidebar_width = match &initial {
            InitialState::New => {
                let preferences = app.preferences.read(cx).value();
                let view_mode = preferences.default_view_mode;
                let show_hidden = preferences.show_hidden;
                browser
                    .view
                    .update(cx, |view, cx| view.set_view(view_mode, cx));
                browser
                    .model
                    .update(cx, |model, cx| model.set_show_hidden(show_hidden, cx));
                None
            }
            InitialState::Restored(descriptor) => {
                browser.apply_descriptor(descriptor, cx);
                Self::check_restored_location(app, &reporter, &browser, descriptor, cx);
                descriptor.sidebar_width
            }
        };
        let sidebar = KeeperSidebar::new(app, restored_sidebar_width, cx);
        let search = KeeperSearch::new(app, &browser, window, cx)
            .expect("the standard filesystem provider supports search");
        let info_windows = InfoWindows::new(app, id);
        let registry = browser.registry.clone();

        menus::install(&registry, app, cx);
        Self::register_get_info(&registry, cx);
        Self::register_view_commands(&registry, app, cx);
        let search_focus = gpui::Focusable::focus_handle(search.field.read(cx), cx);
        let window_handle = window.window_handle();
        registry
            .update(cx, |registry, cx| {
                registry.register(
                    CommandDescriptor::action(crate::commands::FOCUS_SEARCH, "Focus Search")
                        .shortcut("secondary-alt-f"),
                    move |_, _, cx| {
                        let search_focus = search_focus.clone();
                        cx.defer(move |cx| {
                            let _unused = window_handle.update(cx, |_, window, cx| {
                                window.focus(&search_focus, cx);
                            });
                        });
                    },
                    cx,
                )
            })
            .expect("search focus command registers once");
        menus::bind_shortcuts(&registry, cx);
        Self::load_places(app, &reporter, cx);
        let content_focus = browser.view.read(cx).content_focus_handle(cx);
        window.focus(&content_focus, cx);

        let subscriptions = vec![
            cx.subscribe_in(
                &sidebar.source_list,
                window,
                |this, _, event, window, cx| {
                    this.sidebar_event(event, window, cx);
                },
            ),
            cx.subscribe_in(&search.field(), window, |this, field, event, _, cx| {
                this.search_field_event(field, event, cx);
            }),
            cx.subscribe_in(&search.view, window, |this, _, event, _, cx| {
                if let Some(message) = this.search.route_event(event, cx) {
                    this.set_status(message.into(), cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&browser.view, window, |this, _, event, _, cx| {
                this.browser_view_event(event, cx);
            }),
            cx.subscribe_in(&browser.model, window, |this, _, event, window, cx| {
                this.model_event(event, window, cx);
            }),
            cx.observe(&browser.model, |this, _, cx| {
                this.record_content_descriptor(cx);
                cx.notify();
            }),
            cx.observe(&browser.view, |this, _, cx| {
                this.record_content_descriptor(cx);
                this.publish_view_commands(cx);
                cx.notify();
            }),
            // Favorites can change in another window or in Preferences.
            cx.observe(&app.preferences, |this, _, cx| {
                this.sidebar.reload_favorites(cx);
                cx.notify();
            }),
            // Switching views removes the focused element, which would leave
            // every shortcut dead until the next click.
            cx.on_focus_lost(window, |this, window, cx| {
                let content = this.browser.view.read(cx).content_focus_handle(cx);
                window.focus(&content, cx);
            }),
            // The global menu bar shows the active window's commands.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    menus::publish_native(&this.browser.registry, cx);
                }
            }),
            cx.observe_in(&registry, window, |_, registry, window, cx| {
                if window.is_window_active() {
                    menus::publish_native(&registry, cx);
                }
            }),
        ];

        let title = app.provider.label(browser.model.read(cx).location(), cx);
        let mut this = Self {
            id,
            app: app.clone(),
            browser,
            sidebar,
            search,
            info_windows,
            reporter,
            title,
            status_message: None,
            status_expiry: None,
            toolbar_visible: true,
            status_bar_visible: true,
            recorded_content: None,
            pending_menu: None,
            context_menu: None,
            _subscriptions: subscriptions,
        };
        let location = this.browser.model.read(cx).location().clone();
        this.sidebar.sync_selection(&location, cx);
        this.publish_view_commands(cx);
        // The controller registers the window once its root view exists.
        cx.defer_in(window, |this, _, cx| {
            window_controller::set_title(this.id, this.title.clone(), cx);
            this.record_content_descriptor(cx);
        });
        this
    }

    /// Check a restored folder off the UI thread, and fall back if the user
    /// has not already navigated elsewhere.
    fn check_restored_location(
        app: &Rc<KeeperApp>,
        reporter: &Reporter,
        browser: &KeeperBrowser,
        descriptor: &BrowserDescriptor,
        cx: &mut Context<'_, Self>,
    ) {
        let preferred = app.preferences.read(cx).value().default_location.clone();
        let home = app
            .provider
            .home()
            .and_then(|location| app.provider.resolve(&location));
        let descriptor = descriptor.clone();
        let check = cx
            .background_executor()
            .spawn(async move { restoration_fallback(&descriptor, preferred, home, Path::is_dir) });
        let model = browser.model.clone();
        let saved = model.read(cx).location().clone();
        let provider = app.provider.clone();
        let reporter = reporter.clone();
        cx.spawn(async move |_, cx| {
            let Some((path, message)) = check.await else {
                return;
            };
            cx.update(|cx| {
                if model.read(cx).location() != &saved {
                    return;
                }
                if let Some(location) = provider.location_for(&path) {
                    model.update(cx, |model, cx| model.navigate(location, cx));
                    reporter.status(message, cx);
                }
            });
        })
        .detach();
    }

    /// Temporarily show recoverable feedback in the status slot.
    pub(crate) fn set_status(&mut self, message: SharedString, cx: &mut Context<'_, Self>) {
        self.reporter.message_shown();
        self.status_message = Some(message);
        self.status_expiry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STATUS_DURATION).await;
            let _unused = this.update(cx, |window, cx| window.clear_status(cx));
        }));
        cx.notify();
    }

    pub(crate) fn clear_status(&mut self, cx: &mut Context<'_, Self>) {
        self.status_expiry = None;
        if self.status_message.take().is_some() {
            cx.notify();
        }
    }

    /// The recoverable failure on show, if any.
    #[cfg(test)]
    pub(crate) fn status_message(&self) -> Option<&SharedString> {
        self.status_message.as_ref()
    }

    fn model_event(
        &mut self,
        event: &FileBrowserEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            FileBrowserEvent::LocationChanged { location } => {
                self.app
                    .note_window_location(self.id, self.app.provider.resolve(location));
                self.pending_menu = None;
                if let Some(menu) = self.context_menu.take() {
                    menu.update(cx, |menu, cx| menu.dismiss(window, cx, true));
                }
                self.search.leave(cx);
                self.clear_status(cx);
                self.sidebar.sync_selection(location, cx);
                self.title = self.app.provider.label(location, cx);
                window_controller::set_title(self.id, self.title.clone(), cx);
                cx.notify();
            }
            FileBrowserEvent::Failed { error, .. } => {
                eprintln!("keeper: could not list the folder: {error}");
                self.set_status(error.to_string().into(), cx);
            }
            FileBrowserEvent::Loaded { location, .. }
            | FileBrowserEvent::Refreshed { location, .. }
                if location == self.browser.model.read(cx).location() =>
            {
                self.info_windows.reconcile_listing(&self.browser.model, cx);
            }
            // Redrawing on other model changes is the observer's job.
            _ => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn context_menu_open(&self, cx: &App) -> bool {
        self.context_menu
            .as_ref()
            .is_some_and(|menu| menu.read(cx).is_open_in(cx))
    }

    fn sidebar_event(
        &mut self,
        event: &SourceListEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match self.sidebar.route_event(event, &self.browser.model, cx) {
            Some(SidebarAction::Navigated) => self.search.leave(cx),
            Some(SidebarAction::Open(location)) => {
                self.search.leave(cx);
                let path = self.app.provider.resolve(&location);
                let opened = path.map_or(Ok(()), |path| {
                    open_folder(&self.app, &path, None, cx).map(|_| ())
                });
                if let Err(error) = opened {
                    eprintln!("keeper: {error}");
                    self.set_status(error.to_string().into(), cx);
                }
                let current = self.browser.model.read(cx).location().clone();
                self.sidebar.sync_selection(&current, cx);
            }
            Some(SidebarAction::Added) => self.clear_status(cx),
            Some(SidebarAction::Submit(request)) => {
                self.reporter
                    .submit(&self.app, request, window.window_handle(), cx);
            }
            Some(SidebarAction::Refused(reason)) => self.set_status(reason.into(), cx),
            None => {}
        }
        cx.notify();
    }

    fn get_info(&mut self, cx: &mut Context<'_, Self>) {
        let targets = self.browser.view.read(cx).targets(cx);
        match self.info_windows.show(targets, cx) {
            Ok(0) => {}
            Ok(skipped) => self.set_status(
                format!("Get Info opened for the first windows only; {skipped} more were skipped.")
                    .into(),
                cx,
            ),
            Err(error) => {
                eprintln!("keeper: could not open Get Info: {error}");
                self.set_status("The Info window could not be opened.".into(), cx);
            }
        }
    }

    /// The open Get Info windows, oldest first.
    #[cfg(test)]
    pub(crate) fn open_info_windows(&self, cx: &App) -> Vec<AppWindowId> {
        self.info_windows.open_windows(cx)
    }

    /// This window's controller id.
    #[cfg(test)]
    pub(crate) fn id(&self) -> AppWindowId {
        self.id
    }

    /// The toolbar search field.
    #[cfg(test)]
    pub(crate) fn search(&self) -> &KeeperSearch {
        &self.search
    }

    /// Whether the provider places have arrived.
    #[cfg(test)]
    pub(crate) fn has_places(&self, cx: &App) -> bool {
        self.sidebar.has_places(cx)
    }

    /// The sidebar.
    #[cfg(test)]
    pub(crate) fn sidebar_mut(&mut self) -> &mut KeeperSidebar {
        &mut self.sidebar
    }

    /// This window's browser.
    #[cfg(test)]
    pub(crate) fn browser(&self) -> &KeeperBrowser {
        &self.browser
    }

    /// Register the View commands that change this window's layout.
    fn register_view_commands(
        registry: &Entity<CommandRegistry>,
        app: &Rc<KeeperApp>,
        cx: &mut Context<'_, Self>,
    ) {
        let sidebar = cx.weak_entity();
        let path_bar = cx.weak_entity();
        let toolbar = cx.weak_entity();
        let status_bar = cx.weak_entity();
        let app = app.clone();
        registry
            .update(cx, |registry, cx| {
                // Finder shortcuts: Option-Command-S for the sidebar,
                // Option-Command-P for the path bar, Option-Command-T for the
                // toolbar (HIG-09 Menus) and Command-/ for the status bar.
                registry.register(
                    CommandDescriptor::action(crate::commands::TOGGLE_SIDEBAR, "Hide Sidebar")
                        .shortcut("secondary-alt-s"),
                    move |_, _, cx| {
                        // Deferred: a menu click runs while the window is updating.
                        let sidebar = sidebar.clone();
                        cx.defer(move |cx| {
                            // Failure means the window is closing.
                            let _unused = sidebar.update(cx, |this, cx| this.toggle_sidebar(cx));
                        });
                    },
                    cx,
                )?;
                registry.register(
                    CommandDescriptor::action(crate::commands::TOGGLE_PATH_BAR, "Show Path Bar")
                        .shortcut("secondary-alt-p"),
                    move |_, _, cx| {
                        // Deferred: a menu click runs while the window is updating.
                        let path_bar = path_bar.clone();
                        cx.defer(move |cx| {
                            // Failure means the window is closing.
                            let _unused = path_bar.update(cx, |this, cx| this.toggle_path_bar(cx));
                        });
                    },
                    cx,
                )?;
                registry.register(
                    CommandDescriptor::action(crate::commands::TOGGLE_TOOLBAR, "Hide Toolbar")
                        .shortcut("secondary-alt-t"),
                    move |_, _, cx| {
                        // Deferred: a menu click runs while the window is updating.
                        let toolbar = toolbar.clone();
                        cx.defer(move |cx| {
                            // Failure means the window is closing.
                            let _unused = toolbar.update(cx, |this, cx| this.toggle_toolbar(cx));
                        });
                    },
                    cx,
                )?;
                registry.register(
                    CommandDescriptor::action(
                        crate::commands::TOGGLE_STATUS_BAR,
                        "Hide Status Bar",
                    )
                    .shortcut("secondary-/"),
                    move |_, _, cx| {
                        // Deferred: a menu click runs while the window is updating.
                        let status_bar = status_bar.clone();
                        cx.defer(move |cx| {
                            // Failure means the window is closing.
                            let _unused =
                                status_bar.update(cx, |this, cx| this.toggle_status_bar(cx));
                        });
                    },
                    cx,
                )?;
                registry.register(
                    CommandDescriptor::action(
                        crate::commands::CUSTOMIZE_TOOLBAR,
                        "Customize Toolbar\u{2026}",
                    ),
                    move |_, _, cx| preferences::open_toolbar_customization(&app, cx),
                    cx,
                )
            })
            .expect("view commands register once");
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<'_, Self>) {
        let mut preference = self.sidebar.preference();
        preference.expanded = !preference.expanded;
        self.sidebar.set_preference(preference, cx);
        self.record_content_descriptor(cx);
        self.publish_view_commands(cx);
        cx.notify();
    }

    fn toggle_path_bar(&mut self, cx: &mut Context<'_, Self>) {
        self.browser.view.update(cx, |view, cx| {
            let mut settings = view.settings().clone();
            settings.path_bar = !settings.path_bar;
            view.apply_settings(settings, cx);
        });
        self.record_content_descriptor(cx);
        self.publish_view_commands(cx);
        cx.notify();
    }

    fn toggle_toolbar(&mut self, cx: &mut Context<'_, Self>) {
        self.toolbar_visible = !self.toolbar_visible;
        self.publish_view_commands(cx);
        cx.notify();
    }

    fn toggle_status_bar(&mut self, cx: &mut Context<'_, Self>) {
        self.status_bar_visible = !self.status_bar_visible;
        self.publish_view_commands(cx);
        cx.notify();
    }

    /// Title the Show/Hide commands after what they will do now, and enable
    /// Get Info only while something is selected.
    fn publish_view_commands(&self, cx: &mut Context<'_, Self>) {
        let sidebar = if self.sidebar.preference().expanded {
            "Hide Sidebar"
        } else {
            "Show Sidebar"
        };
        let view = self.browser.view.read(cx);
        let path_bar = if view.settings().path_bar {
            "Hide Path Bar"
        } else {
            "Show Path Bar"
        };
        let toolbar = if self.toolbar_visible {
            "Hide Toolbar"
        } else {
            "Show Toolbar"
        };
        let status_bar = if self.status_bar_visible {
            "Hide Status Bar"
        } else {
            "Show Status Bar"
        };
        let selected = !view.targets(cx).is_empty();
        self.browser.registry.update(cx, |registry, cx| {
            for (id, title, enabled) in [
                (crate::commands::TOGGLE_SIDEBAR, sidebar, true),
                (crate::commands::TOGGLE_PATH_BAR, path_bar, true),
                (crate::commands::TOGGLE_TOOLBAR, toolbar, true),
                (crate::commands::TOGGLE_STATUS_BAR, status_bar, true),
                (crate::commands::INFO, "Get Info", selected),
            ] {
                let Some(current) = registry.descriptors().get(&CommandId::new(id)) else {
                    continue;
                };
                if current.label == title && current.enabled == enabled {
                    continue;
                }
                let mut descriptor = current.clone();
                descriptor.label = title.to_string();
                descriptor.enabled = enabled;
                // The id was registered with the window.
                let _unused = registry.publish(descriptor, cx);
            }
        });
    }

    fn register_get_info(registry: &Entity<CommandRegistry>, cx: &mut Context<'_, Self>) {
        let this = cx.weak_entity();
        registry
            .update(cx, |registry, cx| {
                registry.register(
                    CommandDescriptor::action(crate::commands::INFO, "Get Info")
                        .shortcut("secondary-i"),
                    move |_, _, cx| {
                        // Deferred: a menu click runs while the window is updating.
                        let this = this.clone();
                        cx.defer(move |cx| {
                            // Failure means the window is closing.
                            let _unused = this.update(cx, |this, cx| this.get_info(cx));
                        });
                    },
                    cx,
                )
            })
            .expect("get info command registers once");
    }

    /// Load provider places and install them on the sidebar.
    fn load_places(app: &Rc<KeeperApp>, reporter: &Reporter, cx: &mut Context<'_, Self>) {
        let places = app.provider.places(cx);
        let reporter = reporter.clone();
        cx.spawn(async move |this, cx| match places.await {
            Ok(places) => {
                // Failure means the window closed before the places arrived.
                let _unused = this.update(cx, |window, cx| {
                    window.sidebar.set_places(places, cx);
                    let location = window.browser.model.read(cx).location().clone();
                    window.sidebar.sync_selection(&location, cx);
                });
            }
            Err(error) => {
                eprintln!("keeper: could not load sidebar places: {error}");
                cx.update(|cx| reporter.status("The sidebar places could not be loaded.", cx));
            }
        })
        .detach();
    }

    fn search_field_event(
        &mut self,
        field: &Entity<TextField>,
        event: &TextFieldEvent,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            TextFieldEvent::Changed => {
                let text = field.read(cx).text().to_string();
                if text.is_empty() {
                    self.search.stop_search(cx);
                } else {
                    self.clear_status(cx);
                    self.search.start_search(&text, cx);
                }
                cx.notify();
            }
            TextFieldEvent::Submitted | TextFieldEvent::EndedEditing => {}
        }
    }

    /// Track the selection, and remember a context-menu request for the next
    /// render.
    fn browser_view_event(&mut self, event: &FileBrowserViewEvent, cx: &mut Context<'_, Self>) {
        match event {
            FileBrowserViewEvent::SelectionChanged => {
                self.publish_view_commands(cx);
                self.record_content_descriptor(cx);
                cx.notify();
            }
            FileBrowserViewEvent::ContextMenu { position, .. }
            | FileBrowserViewEvent::SelectionContextMenu { position } => {
                let several = matches!(event, FileBrowserViewEvent::SelectionContextMenu { .. });
                let on_item = several
                    || matches!(
                        event,
                        FileBrowserViewEvent::ContextMenu {
                            target: Some(_),
                            ..
                        }
                    );
                let entries = context_menu_entries(on_item, several);
                self.pending_menu = Some((entries, *position));
                cx.notify();
            }
            // `KeeperBrowser` handles the rest.
            _ => {}
        }
    }

    /// Store the browser's state and sidebar width as this window's
    /// restoration content, when they have changed.
    fn record_content_descriptor(&mut self, cx: &mut App) {
        let Some(mut descriptor) = self.browser.capture_descriptor(cx) else {
            return;
        };
        descriptor.sidebar_width = Some(self.sidebar.preference().width);
        let value = match serde_json::to_value(&descriptor) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("keeper: could not describe the window: {error}");
                return;
            }
        };
        if self.recorded_content.as_ref() == Some(&value)
            || window_controller::record(self.id, cx).is_none()
        {
            return;
        }
        self.recorded_content = Some(value.clone());
        let content = ContentDescriptor::new(crate::restoration::KIND, value);
        window_controller::set_content(self.id, Some(content), cx);
    }
}

impl Render for KeeperWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let view_mode = self.browser.model.read(cx).view();

        // Open a pending context menu, if any.
        if let Some((entries, position)) = self.pending_menu.take() {
            let model = MenuModel {
                label: "File".into(),
                entries,
            };
            let registry = self.browser.registry.clone();
            let menu = cx.new(|cx| PopupMenu::new(model, registry, window, cx));
            menu.update(cx, |menu, cx| menu.open(position, window, cx));
            self.context_menu = Some(menu);
        }

        let sidebar = Sidebar::new(
            "keeper-sidebar",
            self.sidebar.preference(),
            self.sidebar.source_list.clone(),
            div(),
        )
        .geometry(KEEPER_SHELL_GEOMETRY)
        .on_change({
            let this = cx.weak_entity();
            move |preference, _, cx| {
                // Failure means the window is closing.
                let _unused = this.update(cx, |this, cx| {
                    this.sidebar.set_preference(*preference, cx);
                    this.record_content_descriptor(cx);
                    cx.notify();
                });
            }
        });

        let browser_column = self.browser_column(cx);

        let mut frame = WindowFrame::new(self.title.clone())
            .role(WindowRole::Document)
            .child(
                div()
                    .size_full()
                    .flex()
                    .child(sidebar)
                    .child(browser_column),
            );
        if self.toolbar_visible {
            let toolbar = self.toolbar();
            let height = toolbar.height(cx);
            frame = frame.toolbar(toolbar, height);
        }
        if self.status_bar_visible {
            let bottom = self.bottom_bar(view_mode, cx);
            frame = frame.status_bar(bottom, cx);
        }

        let context_menu = self.context_menu.clone();
        let scope = CommandScope::new(
            "keeper-commands",
            menus::KEY_CONTEXT,
            self.browser.registry.clone(),
        )
        .child(frame);
        div()
            .size_full()
            .child(scope)
            .children(context_menu)
            .into_any_element()
    }
}

impl KeeperWindow {
    /// Search results show their own count, so only messages appear while searching.
    fn bottom_bar(&self, view_mode: FileViewMode, cx: &mut Context<'_, Self>) -> Div {
        let searching = self.search.is_searching();
        let status = self
            .status_message
            .clone()
            .or_else(|| (!searching).then(|| self.browser.view.read(cx).status_text(cx)));
        let slider = (!searching && view_mode == FileViewMode::Icons).then(|| {
            let slider = chrome::icon_size_slider("keeper-icon-size", &self.browser.view, cx);
            (px(SLIDER_WIDTH), slider.into_any_element())
        });
        bottom_bar::centered_status("keeper-status", status, slider, cx)
    }

    /// Everything beside the sidebar: search results while searching,
    /// otherwise the browser, with the path bar below it when enabled.
    fn browser_column(&self, cx: &App) -> Div {
        let searching = self.search.is_searching();
        let content = if searching {
            self.search.view().into_any_element()
        } else {
            self.browser.view.clone().into_any_element()
        };
        let path_bar = (!searching && self.browser.view.read(cx).settings().path_bar)
            .then(|| chrome::path_bar("keeper-path-bar", &self.browser.view, cx));
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().flex().flex_col().child(content))
            .children(path_bar)
    }

    /// The live toolbar. Its arrangement is saved in preferences, shared by
    /// every window.
    fn toolbar(&self) -> Toolbar {
        Toolbar::new(
            toolbar::KEY,
            "Toolbar",
            self.browser.registry.clone(),
            toolbar::items(self.search.field()),
        )
        .display_mode(ToolbarDisplayMode::IconOnly)
        .edge_inset(crate::toolbar::EDGE_INSET)
        .autosave(Rc::new(self.app.toolbars()), toolbar::KEY)
    }
}

#[cfg(test)]
mod tests {
    use super::choose_default_location;
    use super::restoration_fallback;
    use super::DefaultLocation;
    use silvestris::file_browser::BrowserDescriptor;
    use std::path::Path;
    use std::path::PathBuf;

    fn choose(preferred: Option<&str>, existing: &[&str]) -> Option<DefaultLocation> {
        choose_default_location(
            preferred.map(PathBuf::from),
            Some(PathBuf::from("home")),
            Some(PathBuf::from("current")),
            |path| existing.iter().any(|known| Path::new(known) == path),
        )
    }

    fn location(path: &str, unavailable: Option<&str>) -> Option<DefaultLocation> {
        Some(DefaultLocation {
            path: PathBuf::from(path),
            unavailable_preference: unavailable.map(PathBuf::from),
        })
    }

    #[test]
    fn configured_default_wins_when_it_is_a_directory() {
        let chosen = choose(Some("projects"), &["projects", "home"]);
        assert_eq!(chosen, location("projects", None));
    }

    #[test]
    fn missing_configured_default_falls_back_to_home() {
        let chosen = choose(Some("gone"), &["home", "current"]);
        assert_eq!(chosen, location("home", Some("gone")));
    }

    fn fallback(existing: &[&str]) -> Option<PathBuf> {
        let value = serde_json::json!({ "path": "root/parent/saved" });
        let descriptor = BrowserDescriptor::from_json(value).expect("a descriptor");
        restoration_fallback(&descriptor, None, Some(PathBuf::from("home")), |path| {
            existing.iter().any(|known| Path::new(known) == path)
        })
        .map(|(path, _)| path)
    }

    #[test]
    fn a_restored_window_falls_back_to_an_ancestor_then_the_default() {
        assert_eq!(fallback(&["root/parent/saved"]), None);
        assert_eq!(
            fallback(&["root/parent", "home"]),
            Some(PathBuf::from("root/parent"))
        );
        assert_eq!(fallback(&["home"]), Some(PathBuf::from("home")));
    }

    #[test]
    fn current_directory_is_the_last_resort() {
        assert_eq!(choose(None, &["current"]), location("current", None));
        assert_eq!(choose(None, &[]), None);
    }
}
