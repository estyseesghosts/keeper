//! The Keeper window: unified toolbar, source-list sidebar, browser body and
//! bottom status bar.

use std::cell::RefCell;
use std::fmt;
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::div;
use gpui::px;
use gpui::size;
use gpui::AnyWindowHandle;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::Context;
use gpui::Entity;
use gpui::IntoElement;
use gpui::ParentElement;
use gpui::Point;
use gpui::Render;
use gpui::SharedString;
use gpui::Styled;
use gpui::Window;
use silvestris::chrome::WindowFrame;
use silvestris::command::CommandScope;
use silvestris::controls::text_field::TextField;
use silvestris::controls::text_field::TextFieldEvent;
use silvestris::core::command::CommandDescriptor;
use silvestris::core::command::CommandId;
use silvestris::core::command::MenuEntry;
use silvestris::core::command::MenuModel;
use silvestris::core::layout::ShellGeometry;
use silvestris::core::layout::SidebarPreference;
use silvestris::file_browser::chrome;
use silvestris::file_browser::commands;
use silvestris::file_browser::BrowserDescriptor;
use silvestris::file_browser::FileBrowserViewEvent;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileViewMode;
use silvestris::icons::TemplateImage;
use silvestris::menu::PopupMenu;
use silvestris::sidebar::Sidebar;
use silvestris::standard_menus::MenuBar;
use silvestris::toolbar::Toolbar;
use silvestris::toolbar::ToolbarDisplayMode;
use silvestris::toolbar::ToolbarItem;
use silvestris::toolbar::ToolbarSegment;
use silvestris::toolbar::ToolbarStore;
use silvestris::window_controller;
use silvestris::window_controller::AppWindowId;
use silvestris::window_controller::ContentDescriptor;
use silvestris::window_controller::ControllerEvent;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;
use silvestris_controls::path_control::LocationId;
use silvestris_views::source_list::SourceListEvent;

use crate::app::KeeperApp;
use crate::browser::KeeperBrowser;
use crate::commands::info as info_command;
use crate::info_window::InfoPanel;
use crate::menus;
use crate::search::KeeperSearch;
use crate::sidebar::KeeperSidebar;

/// Sidebar geometry estimated by the application. These are conservative app
/// estimates, not HIG-mandated dimensions. `sidebar_rail` is zero so a hidden
/// sidebar becomes hidden rather than a Lotus-style icon rail.
const KEEPER_SHELL_GEOMETRY: ShellGeometry = ShellGeometry {
    sidebar_rail: 0.0,
    sidebar_min: 160.0,
    sidebar_max: 400.0,
    inspector_rail: 0.0,
    inspector_min: 0.0,
    inspector_max: 0.0,
    workspace_min: 320.0,
    hysteresis: 16.0,
};

/// The default width of the source list, before persistence (Task 11).
const DEFAULT_SIDEBAR_WIDTH: f32 = 200.0;

/// Initial size of a normal Keeper window.
const INITIAL_SIZE: (f32, f32) = (820.0, 520.0);

/// Why a normal Keeper window could not be opened.
#[derive(Debug)]
pub enum OpenError {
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
pub fn open(app: &Rc<KeeperApp>, path: &Path, cx: &mut App) -> Result<AppWindowId, OpenError> {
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

/// Open a normal Keeper window at the default location. The location is
/// checked in the background, so the window appears once that answers.
pub fn open_default(app: &Rc<KeeperApp>, cx: &mut App) {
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
            if let Err(error) = open(&app, &chosen.path, cx) {
                eprintln!("keeper: {error}");
            }
        });
    })
    .detach();
}

/// One Keeper window: toolbar, source-list sidebar, browser body, status bar.
pub struct KeeperWindow {
    id: AppWindowId,
    app: Rc<KeeperApp>,
    browser: KeeperBrowser,
    sidebar: KeeperSidebar,
    search: KeeperSearch,
    info_panel: Rc<RefCell<InfoPanel>>,
    window_handle: AnyWindowHandle,
    /// Last location synced to the sidebar, to avoid redundant updates.
    last_synced_location: Option<SharedString>,
    /// Last view mode captured for restoration, to avoid redundant captures.
    last_captured_view_mode: Option<FileViewMode>,
    /// Pending context-menu entries and position, set by the `ContextMenu`
    /// event and opened on the next render.
    pending_menu: Option<(Vec<MenuEntry>, gpui::Point<gpui::Pixels>)>,
    /// Open context menu, kept alive while displayed.
    context_menu: Option<Entity<PopupMenu>>,
    /// The in-window menu bar, rebuilt when windows open or close.
    menu_bar: Entity<MenuBar>,
    /// The current menu models, refreshed when the window list changes.
    menu_models: Vec<MenuModel>,
    /// Last captured sidebar width, for restoration.
    sidebar_width: Option<f32>,
}

impl KeeperWindow {
    /// Show `location` in a new Keeper window.
    pub fn new(
        id: AppWindowId,
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
        location: LocationId,
    ) -> Self {
        let browser = KeeperBrowser::new(app, window, cx, location);
        let window_handle = window.window_handle();
        let sidebar = KeeperSidebar::new(app, cx);
        let search = KeeperSearch::new(app, &browser, window, cx)
            .expect("the standard filesystem provider supports search");
        let info_panel = Rc::new(RefCell::new(InfoPanel::new(app, browser.view(), cx)));
        let registry = browser.registry.clone();
        let mut this = Self {
            id,
            app: app.clone(),
            browser,
            sidebar,
            search,
            info_panel,
            window_handle,
            last_synced_location: None,
            last_captured_view_mode: None,
            pending_menu: None,
            context_menu: None,
            menu_bar: cx.new(|cx| MenuBar::new(Vec::new(), registry.clone(), window, cx)),
            menu_models: Vec::new(),
            sidebar_width: None,
        };
        // Install Keeper-specific and Silvestris standard command handlers on
        // this window's registry.
        menus::install(&registry, app, cx);
        // Build the Finder menu models and install them on the menu bar.
        this.menu_models = menus::finder_models(&this.browser.registry, cx);
        cx.update_entity(&this.menu_bar, |mb, cx| {
            mb.set_models(this.menu_models.clone(), cx);
        });
        // Rebuild menu models (Window list, enabled state) whenever windows
        // open, close or change activation.
        let menu_bar = this.menu_bar.clone();
        let registry = this.browser.registry.clone();
        window_controller::subscribe(
            move |event, cx| {
                if matches!(
                    event,
                    ControllerEvent::Opened(_)
                        | ControllerEvent::Activated(_)
                        | ControllerEvent::Closed { .. }
                ) {
                    let models = menus::finder_models(&registry, cx);
                    cx.update_entity(&menu_bar, |mb, cx| {
                        mb.set_models(models, cx);
                    });
                }
            },
            cx,
        );
        let app_clone = app.clone();
        let source_list = this.sidebar.source_list.clone();
        let model = this.browser.model.clone();
        // Load provider places asynchronously, then install them on the
        // sidebar. Discovery belongs on the background executor.
        let places_task = app_clone.provider.places(cx);
        cx.spawn(async move |this, cx| match places_task.await {
            Ok(places) => {
                let _ = this.update(cx, |window, cx| {
                    window.sidebar.set_places(places, cx);
                });
            }
            Err(error) => {
                eprintln!("keeper: could not load sidebar places: {error}");
            }
        })
        .detach();
        // Source-list selection navigates the browser to the selected place.
        let app2 = app_clone.clone();
        let model2 = model.clone();
        cx.subscribe_in(
            &source_list,
            window,
            move |_sidebar, source_list, event, window, cx| {
                let _ = source_list;
                let _ = window;
                match event {
                    SourceListEvent::Selected(id) => {
                        let location: LocationId = id.clone().into();
                        let model = model2.clone();
                        let app = app2.clone();
                        model.update(cx, |model, cx| {
                            model.navigate(location, cx);
                        });
                        let _ = app;
                    }
                    SourceListEvent::Expanded { id, expanded } => {
                        let _ = cx.update_entity(&source_list, |list, cx| {
                            list.set_expanded(id, *expanded, cx);
                        });
                    }
                    SourceListEvent::Dropped { .. } => {}
                    _ => {}
                }
            },
        )
        .detach();
        // Search field: typing starts a search; clearing restores the browser.
        let field = this.search.field().clone();
        cx.subscribe_in(
            &field,
            window,
            move |window_search, field, event, _window, cx| {
                let _ = _window;
                match event {
                    TextFieldEvent::Changed => {
                        let text = field.read(cx).text().to_string();
                        if text.is_empty() {
                            window_search.search.stop_search();
                        } else {
                            window_search.search.start_search(&text, cx);
                        }
                        cx.notify();
                    }
                    TextFieldEvent::Submitted => {}
                    TextFieldEvent::EndedEditing => {}
                }
            },
        )
        .detach();
        // Search view events: reveal hits in the normal browser.
        let search_view_entity = this.search.view.clone();
        cx.subscribe_in(
            &search_view_entity,
            window,
            move |window_search, _search_view, event, _window, cx| {
                window_search.search.route_event(event, cx);
            },
        )
        .detach();
        // Context menu events: build a menu from the command registry.
        let view = this.browser.view.clone();
        let registry = this.browser.registry.clone();
        let pending = Rc::new(RefCell::new(
            None as Option<(Vec<MenuEntry>, Point<gpui::Pixels>)>,
        ));
        let pending_for_menu = pending.clone();
        cx.subscribe_in(&view, window, move |window, _view, event, _window, cx| {
            let _ = window;
            if let FileBrowserViewEvent::ContextMenu { target, position } = event {
                let ids: &[&str] = if target.is_some() {
                    &[
                        silvestris::file_browser::commands::OPEN,
                        silvestris::file_browser::commands::REVEAL,
                        silvestris::file_browser::commands::RENAME,
                        silvestris::file_browser::commands::COPY,
                        silvestris::file_browser::commands::CUT,
                        silvestris::file_browser::commands::COPY_PATH,
                        silvestris::file_browser::commands::TRASH,
                        crate::commands::INFO,
                    ]
                } else {
                    &[
                        silvestris::file_browser::commands::NEW_FOLDER,
                        silvestris::file_browser::commands::PASTE,
                    ]
                };
                let entries: Vec<MenuEntry> = ids
                    .iter()
                    .map(|id| MenuEntry::Command(CommandId::new(*id)))
                    .collect();
                *pending_for_menu.borrow_mut() = Some((entries, *position));
                // Notify the window so render picks up the pending menu.
                cx.notify();
            }
        })
        .detach();
        // Register the Get Info command on the browser's registry.
        let info_panel_for_cmd = this.info_panel.clone();
        let view_for_info = view.clone();
        registry
            .update(cx, |registry, cx| {
                registry.register(
                    CommandDescriptor::action(crate::commands::INFO, "Get Info")
                        .shortcut("secondary-i"),
                    move |_, window, cx| {
                        let _ = window;
                        let targets = view_for_info.read(cx).targets(cx);
                        if targets.is_empty() {
                            return;
                        }
                        info_panel_for_cmd.borrow_mut().update_from_selection(cx);
                        info_panel_for_cmd.borrow_mut().open_or_activate(cx);
                    },
                    cx,
                )
            })
            .expect("get info command registers once");
        // Capture the initial content descriptor for restoration.
        this.record_content_descriptor(cx);
        // Re-capture whenever the browser changes (navigation, view mode,
        // selection, etc.) so restoration stays current.
        let this_id = this.id;
        let browser_view = this.browser.view.clone();
        let app_for_record = this.app.clone();
        let registry_for_record = this.browser.registry.clone();
        cx.observe(&browser_view, move |_this, _view, cx| {
            let _ = app_for_record;
            let _ = registry_for_record;
            // We can't call this.record_content_descriptor here because we
            // don't have &mut self. Instead, notify so Render can capture.
            cx.notify();
        })
        .detach();
        this
    }

    /// Restore a window from a saved `BrowserDescriptor` and location.
    pub fn restore(
        id: AppWindowId,
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
        location: LocationId,
        descriptor: BrowserDescriptor,
    ) -> Self {
        let browser = KeeperBrowser::new(app, window, cx, location);
        let window_handle = window.window_handle();
        let sidebar = KeeperSidebar::new(app, cx);
        let search = KeeperSearch::new(app, &browser, window, cx)
            .expect("the standard filesystem provider supports search");
        let info_panel = Rc::new(RefCell::new(InfoPanel::new(app, browser.view(), cx)));
        let registry = browser.registry.clone();
        let mut this = Self {
            id,
            app: app.clone(),
            browser,
            sidebar,
            search,
            info_panel,
            window_handle,
            last_synced_location: None,
            last_captured_view_mode: None,
            pending_menu: None,
            context_menu: None,
            menu_bar: cx.new(|cx| MenuBar::new(Vec::new(), registry.clone(), window, cx)),
            menu_models: Vec::new(),
            sidebar_width: descriptor.sidebar_width,
        };
        // Apply the saved descriptor to the browser view.
        this.browser.apply_descriptor(&descriptor, cx);
        // Install commands and menus (same as new).
        menus::install(&registry, app, cx);
        this.menu_models = menus::finder_models(&this.browser.registry, cx);
        cx.update_entity(&this.menu_bar, |mb, cx| {
            mb.set_models(this.menu_models.clone(), cx);
        });
        let menu_bar = this.menu_bar.clone();
        let registry = this.browser.registry.clone();
        window_controller::subscribe(
            move |event, cx| {
                if matches!(
                    event,
                    ControllerEvent::Opened(_)
                        | ControllerEvent::Activated(_)
                        | ControllerEvent::Closed { .. }
                ) {
                    let models = menus::finder_models(&registry, cx);
                    cx.update_entity(&menu_bar, |mb, cx| {
                        mb.set_models(models, cx);
                    });
                }
            },
            cx,
        );
        let app_clone = app.clone();
        let source_list = this.sidebar.source_list.clone();
        let model = this.browser.model.clone();
        let places_task = app_clone.provider.places(cx);
        cx.spawn(async move |this, cx| match places_task.await {
            Ok(places) => {
                let _ = this.update(cx, |window, cx| {
                    window.sidebar.set_places(places, cx);
                });
            }
            Err(error) => {
                eprintln!("keeper: could not load sidebar places: {error}");
            }
        })
        .detach();
        let app2 = app_clone.clone();
        let model2 = model.clone();
        cx.subscribe_in(
            &source_list,
            window,
            move |_sidebar, source_list, event, window, cx| {
                let _ = source_list;
                let _ = window;
                match event {
                    SourceListEvent::Selected(id) => {
                        let location: LocationId = id.clone().into();
                        let model = model2.clone();
                        let app = app2.clone();
                        model.update(cx, |model, cx| {
                            model.navigate(location, cx);
                        });
                        let _ = app;
                    }
                    SourceListEvent::Expanded { id, expanded } => {
                        let _ = cx.update_entity(&source_list, |list, cx| {
                            list.set_expanded(id, *expanded, cx);
                        });
                    }
                    SourceListEvent::Dropped { .. } => {}
                    _ => {}
                }
            },
        )
        .detach();
        let field = this.search.field().clone();
        cx.subscribe_in(
            &field,
            window,
            move |window_search, field, event, _window, cx| {
                let _ = _window;
                match event {
                    TextFieldEvent::Changed => {
                        let text = field.read(cx).text().to_string();
                        if text.is_empty() {
                            window_search.search.stop_search();
                        } else {
                            window_search.search.start_search(&text, cx);
                        }
                        cx.notify();
                    }
                    TextFieldEvent::Submitted => {}
                    TextFieldEvent::EndedEditing => {}
                }
            },
        )
        .detach();
        let search_view_entity = this.search.view.clone();
        cx.subscribe_in(
            &search_view_entity,
            window,
            move |window_search, _search_view, event, _window, cx| {
                window_search.search.route_event(event, cx);
            },
        )
        .detach();
        let view = this.browser.view.clone();
        let registry = this.browser.registry.clone();
        let pending = Rc::new(RefCell::new(
            None as Option<(Vec<MenuEntry>, Point<gpui::Pixels>)>,
        ));
        let pending_for_menu = pending.clone();
        cx.subscribe_in(&view, window, move |window, _view, event, _window, cx| {
            let _ = window;
            if let FileBrowserViewEvent::ContextMenu { target, position } = event {
                let ids: &[&str] = if target.is_some() {
                    &[
                        silvestris::file_browser::commands::OPEN,
                        silvestris::file_browser::commands::REVEAL,
                        silvestris::file_browser::commands::RENAME,
                        silvestris::file_browser::commands::COPY,
                        silvestris::file_browser::commands::CUT,
                        silvestris::file_browser::commands::COPY_PATH,
                        silvestris::file_browser::commands::TRASH,
                        crate::commands::INFO,
                    ]
                } else {
                    &[
                        silvestris::file_browser::commands::NEW_FOLDER,
                        silvestris::file_browser::commands::PASTE,
                    ]
                };
                let entries: Vec<MenuEntry> = ids
                    .iter()
                    .map(|id| MenuEntry::Command(CommandId::new(*id)))
                    .collect();
                *pending_for_menu.borrow_mut() = Some((entries, *position));
                cx.notify();
            }
        })
        .detach();
        let info_panel_for_cmd = this.info_panel.clone();
        let view_for_info = view.clone();
        registry
            .update(cx, |registry, cx| {
                registry.register(
                    CommandDescriptor::action(crate::commands::INFO, "Get Info")
                        .shortcut("secondary-i"),
                    move |_, window, cx| {
                        let _ = window;
                        let targets = view_for_info.read(cx).targets(cx);
                        if targets.is_empty() {
                            return;
                        }
                        info_panel_for_cmd.borrow_mut().update_from_selection(cx);
                        info_panel_for_cmd.borrow_mut().open_or_activate(cx);
                    },
                    cx,
                )
            })
            .expect("get info command registers once");
        this.record_content_descriptor(cx);
        this
    }

    /// Capture the browser's current descriptor, enrich it with host-owned
    /// state (sidebar width, toolbar layout), and store it as this window's
    /// content descriptor for restoration.
    fn record_content_descriptor(&self, cx: &mut gpui::App) {
        let mut descriptor = match self.browser.capture_descriptor(cx) {
            Some(d) => d,
            None => return,
        };
        descriptor.sidebar_width = self.sidebar_width;
        descriptor.toolbar = self.app.toolbars().load("keeper-toolbar", cx);
        let content = ContentDescriptor::new(
            crate::restoration::KIND,
            serde_json::to_value(&descriptor).unwrap_or(serde_json::Value::Null),
        );
        window_controller::set_content(self.id, Some(content), cx);
    }
}

impl Render for KeeperWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.browser.model.read(cx);
        let title = self.app.provider.label(model.location(), cx);
        let view_mode = model.view();
        let items = model.controller().read(cx).visible_items().len();
        let location = model.location().clone();
        let _ = model;

        // Keep the sidebar selection in sync with the browser location.
        if self.last_synced_location.as_deref() != Some(&location) {
            self.last_synced_location = Some(location.clone());
            self.sidebar.sync_selection(&location, cx);
        }

        // Capture the descriptor when location, view mode, or sidebar width
        // changes, so restoration stays current.
        let sidebar_pref = self.sidebar.preference();
        let dirty = self.last_synced_location.as_deref() != Some(&location)
            || self.last_captured_view_mode.as_ref() != Some(&view_mode)
            || self.sidebar_width.as_ref() != Some(&sidebar_pref.width);
        if dirty {
            self.last_synced_location = Some(location.clone());
            self.last_captured_view_mode = Some(view_mode);
            self.sidebar_width = Some(sidebar_pref.width);
            self.record_content_descriptor(cx);
        }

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

        let selected = self.browser.view.read(cx).targets(cx).len();
        let status = chrome::status_text(items, selected, None);

        let toolbar = Self::toolbar(self, cx);
        let height = toolbar.height(cx);

        let sidebar = Sidebar::new(
            "keeper-sidebar",
            sidebar_pref,
            self.sidebar.source_list.clone(),
            div(),
        )
        .geometry(KEEPER_SHELL_GEOMETRY);

        // Body: search results while searching, otherwise the browser view.
        let body = if self.search.is_searching() {
            self.search.view().clone().into_any_element()
        } else {
            self.browser.view.clone().into_any_element()
        };

        let mut bottom_children: Vec<gpui::AnyElement> = vec![
            div().child(status).into_any_element(),
            div().flex_1().into_any_element(),
        ];
        if view_mode == FileViewMode::Icons && !self.search.is_searching() {
            bottom_children.push(
                chrome::icon_size_slider("keeper-icon-size", &self.browser.view, cx)
                    .into_any_element(),
            );
        }
        let bottom = div()
            .flex()
            .items_center()
            .px(px(8.))
            .children(bottom_children);

        CommandScope::new("keeper-commands", "Keeper", self.browser.registry.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(self.menu_bar.clone())
                    .child(
                        WindowFrame::new(title)
                            .role(WindowRole::Document)
                            .toolbar(toolbar, height)
                            .bottom_bar(bottom)
                            .child(div().flex_1().min_h_0().flex().child(sidebar).child(body)),
                    ),
            )
            .into_any_element()
    }
}

impl KeeperWindow {
    /// Build the default Keeper toolbar: Back/Forward, view segments, Action
    /// pop-down, flexible space, Search.
    fn toolbar(&self, cx: &mut Context<Self>) -> Toolbar {
        let icons = ToolbarSegment::new("view-icons", "as Icons").image(TemplateImage::IconView);
        let list = ToolbarSegment::new("view-list", "as List").image(TemplateImage::ListView);
        let columns =
            ToolbarSegment::new("view-columns", "as Columns").image(TemplateImage::ColumnView);
        let selected = match self.browser.model.read(cx).view() {
            FileViewMode::Icons => "view-icons",
            FileViewMode::List => "view-list",
            FileViewMode::Columns => "view-columns",
        };
        let view = self.browser.view.clone();
        let view_segments = ToolbarItem::segmented(
            "view",
            "View",
            vec![icons, list, columns],
            Some(selected),
            move |id, _window, cx| {
                let mode = match id.as_ref() {
                    "view-icons" => FileViewMode::Icons,
                    "view-list" => FileViewMode::List,
                    _ => FileViewMode::Columns,
                };
                view.update(cx, |view, cx| view.set_view(mode, cx));
            },
        );

        let action = MenuModel {
            label: "Action".into(),
            entries: chrome::action_menu_entries(),
        };

        Toolbar::new(
            "keeper-toolbar",
            "Toolbar",
            self.browser.registry.clone(),
            vec![
                ToolbarItem::group(
                    "navigation",
                    "Navigation",
                    vec![
                        ToolbarItem::command("back", "Back", commands::BACK).optional(true),
                        ToolbarItem::command("forward", "Forward", commands::FORWARD)
                            .optional(true),
                    ],
                ),
                ToolbarItem::command("up", "Enclosing Folder", commands::UP).optional(true),
                view_segments,
                ToolbarItem::pop_down("action", "Action", action),
                ToolbarItem::flexible_space("flexible-space"),
                ToolbarItem::search("search", "Search", self.search.field()),
            ],
        )
        .display_mode(ToolbarDisplayMode::IconOnly)
    }
}

#[cfg(test)]
mod tests {
    use super::choose_default_location;
    use super::DefaultLocation;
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

    #[test]
    fn current_directory_is_the_last_resort() {
        assert_eq!(choose(None, &["current"]), location("current", None));
        assert_eq!(choose(None, &[]), None);
    }
}
