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
use gpui::Window;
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
use silvestris::core::layout::SidebarPreference;
use silvestris::file_browser::chrome;
use silvestris::file_browser::commands;
use silvestris::file_browser::BrowserDescriptor;
use silvestris::file_browser::FileBrowserViewEvent;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileViewMode;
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

use crate::app::KeeperApp;
use crate::browser::KeeperBrowser;
use crate::info_window::InfoPanel;
use crate::menus;
use crate::preferences;
use crate::search::KeeperSearch;
use crate::sidebar::KeeperSidebar;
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
pub struct KeeperWindow {
    id: AppWindowId,
    app: Rc<KeeperApp>,
    browser: KeeperBrowser,
    sidebar: KeeperSidebar,
    search: KeeperSearch,
    info_panel: Rc<RefCell<InfoPanel>>,
    /// Last location synced to the sidebar, to avoid redundant updates.
    last_synced_location: Option<SharedString>,
    /// Last view mode captured for restoration, to avoid redundant captures.
    last_captured_view_mode: Option<FileViewMode>,
    /// Pending context-menu entries and position, set by the `ContextMenu`
    /// event and opened on the next render.
    pending_menu: Option<(Vec<MenuEntry>, gpui::Point<gpui::Pixels>)>,
    /// Open context menu, kept alive while displayed.
    context_menu: Option<Entity<PopupMenu>>,
    /// Last captured sidebar width, to avoid redundant captures.
    last_captured_sidebar_width: Option<f32>,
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
    pub fn new(
        id: AppWindowId,
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
        location: LocationId,
    ) -> Self {
        Self::build(id, app, window, cx, location, InitialState::New)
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
        let initial = InitialState::Restored(Box::new(descriptor));
        Self::build(id, app, window, cx, location, initial)
    }

    fn build(
        id: AppWindowId,
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
        location: LocationId,
        initial: InitialState,
    ) -> Self {
        let mut browser = KeeperBrowser::new(app, window, cx, location);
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
                descriptor.sidebar_width
            }
        };
        let sidebar = KeeperSidebar::new(app, restored_sidebar_width, cx);
        let search = KeeperSearch::new(app, &browser, window, cx)
            .expect("the standard filesystem provider supports search");
        let info_panel = Rc::new(RefCell::new(InfoPanel::new(app, browser.view(), cx)));
        let registry = browser.registry.clone();

        menus::install(&registry, app, cx);
        Self::register_get_info(&registry, &browser, &info_panel, cx);
        Self::register_view_commands(&registry, app, cx);
        menus::bind_shortcuts(&registry, cx);
        Self::load_places(app, cx);
        let content_focus = browser.view.read(cx).content_focus_handle(cx);
        window.focus(&content_focus, cx);

        let subscriptions = vec![
            cx.subscribe_in(&sidebar.source_list, window, |this, _, event, _, cx| {
                this.sidebar.route_event(event, &this.browser.model, cx);
            }),
            cx.subscribe_in(&search.field(), window, |this, field, event, _, cx| {
                this.search_field_event(field, event, cx);
            }),
            cx.subscribe_in(&search.view, window, |this, _, event, _, cx| {
                this.search.route_event(event, cx);
            }),
            cx.subscribe_in(&browser.view, window, |this, _, event, _, cx| {
                this.browser_view_event(event, cx);
            }),
            // Render captures the descriptor, so a view change only redraws.
            cx.observe(&browser.view, |this, _, cx| {
                this.publish_view_commands(cx);
                cx.notify();
            }),
            // Favorites can change in another window or in Preferences.
            cx.observe(&app.preferences, |this, _, cx| {
                this.sidebar.reload_favorites(cx);
                cx.notify();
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

        let this = Self {
            id,
            app: app.clone(),
            browser,
            sidebar,
            search,
            info_panel,
            last_synced_location: None,
            last_captured_view_mode: None,
            pending_menu: None,
            context_menu: None,
            last_captured_sidebar_width: None,
            _subscriptions: subscriptions,
        };
        this.record_content_descriptor(cx);
        this.publish_view_commands(cx);
        this
    }

    /// This window's browser.
    #[cfg(test)]
    pub fn browser(&self) -> &KeeperBrowser {
        &self.browser
    }

    /// Register the View commands that change this window's layout.
    fn register_view_commands(
        registry: &Entity<CommandRegistry>,
        app: &Rc<KeeperApp>,
        cx: &mut Context<Self>,
    ) {
        let sidebar = cx.weak_entity();
        let path_bar = cx.weak_entity();
        let app = app.clone();
        registry
            .update(cx, |registry, cx| {
                registry.register(
                    CommandDescriptor::action(crate::commands::TOGGLE_SIDEBAR, "Hide Sidebar"),
                    move |_, _, cx| {
                        // Deferred: a menu click runs while the window is updating.
                        let sidebar = sidebar.clone();
                        cx.defer(move |cx| {
                            // Failure means the window is closing.
                            let _ = sidebar.update(cx, |this, cx| this.toggle_sidebar(cx));
                        });
                    },
                    cx,
                )?;
                registry.register(
                    CommandDescriptor::action(crate::commands::TOGGLE_PATH_BAR, "Show Path Bar"),
                    move |_, _, cx| {
                        // Deferred: a menu click runs while the window is updating.
                        let path_bar = path_bar.clone();
                        cx.defer(move |cx| {
                            // Failure means the window is closing.
                            let _ = path_bar.update(cx, |this, cx| this.toggle_path_bar(cx));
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

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let mut preference = self.sidebar.preference();
        preference.expanded = !preference.expanded;
        self.sidebar.set_preference(preference, cx);
        self.publish_view_commands(cx);
        cx.notify();
    }

    fn toggle_path_bar(&mut self, cx: &mut Context<Self>) {
        self.browser.view.update(cx, |view, cx| {
            let mut settings = view.settings().clone();
            settings.path_bar = !settings.path_bar;
            view.apply_settings(settings, cx);
        });
        self.record_content_descriptor(cx);
        self.publish_view_commands(cx);
        cx.notify();
    }

    /// Title the Show/Hide commands after what they will do now.
    fn publish_view_commands(&self, cx: &mut Context<Self>) {
        let sidebar = if self.sidebar.preference().expanded {
            "Hide Sidebar"
        } else {
            "Show Sidebar"
        };
        let path_bar = if self.browser.view.read(cx).settings().path_bar {
            "Hide Path Bar"
        } else {
            "Show Path Bar"
        };
        self.browser.registry.update(cx, |registry, cx| {
            for (id, title) in [
                (crate::commands::TOGGLE_SIDEBAR, sidebar),
                (crate::commands::TOGGLE_PATH_BAR, path_bar),
            ] {
                let current = registry.descriptors().get(&CommandId::new(id));
                if current.is_some_and(|current| current.label != title) {
                    // The id was registered with the window.
                    let _ = registry.publish(CommandDescriptor::action(id, title), cx);
                }
            }
        });
    }

    fn register_get_info(
        registry: &Entity<CommandRegistry>,
        browser: &KeeperBrowser,
        info_panel: &Rc<RefCell<InfoPanel>>,
        cx: &mut App,
    ) {
        let info_panel = info_panel.clone();
        let view = browser.view();
        registry
            .update(cx, |registry, cx| {
                registry.register(
                    CommandDescriptor::action(crate::commands::INFO, "Get Info")
                        .shortcut("secondary-i"),
                    move |_, _, cx| {
                        if view.read(cx).targets(cx).is_empty() {
                            return;
                        }
                        info_panel.borrow_mut().update_from_selection(cx);
                        info_panel.borrow_mut().open_or_activate(cx);
                    },
                    cx,
                )
            })
            .expect("get info command registers once");
    }

    /// Load provider places and install them on the sidebar.
    fn load_places(app: &Rc<KeeperApp>, cx: &mut Context<Self>) {
        let places = app.provider.places(cx);
        cx.spawn(async move |this, cx| match places.await {
            Ok(places) => {
                // Failure means the window closed before the places arrived.
                let _ = this.update(cx, |window, cx| {
                    window.sidebar.set_places(places, cx);
                    let location = window.browser.model.read(cx).location().clone();
                    window.sidebar.sync_selection(&location, cx);
                });
            }
            Err(error) => {
                eprintln!("keeper: could not load sidebar places: {error}");
            }
        })
        .detach();
    }

    fn search_field_event(
        &mut self,
        field: &Entity<TextField>,
        event: &TextFieldEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextFieldEvent::Changed => {
                let text = field.read(cx).text().to_string();
                if text.is_empty() {
                    self.search.stop_search();
                } else {
                    self.search.start_search(&text, cx);
                }
                cx.notify();
            }
            TextFieldEvent::Submitted | TextFieldEvent::EndedEditing => {}
        }
    }

    /// Remember a context-menu request for the next render.
    fn browser_view_event(&mut self, event: &FileBrowserViewEvent, cx: &mut Context<Self>) {
        let FileBrowserViewEvent::ContextMenu { target, position } = event else {
            return;
        };
        let several = self.browser.view.read(cx).targets(cx).len() > 1;
        let entries = context_menu_entries(target.is_some(), several);
        self.pending_menu = Some((entries, *position));
        cx.notify();
    }

    /// Capture the browser's current descriptor, enrich it with host-owned
    /// state (sidebar width), and store it as this window's
    /// content descriptor for restoration.
    fn record_content_descriptor(&self, cx: &mut gpui::App) {
        let mut descriptor = match self.browser.capture_descriptor(cx) {
            Some(d) => d,
            None => return,
        };
        descriptor.sidebar_width = Some(self.sidebar.preference().width);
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
            || self.last_captured_sidebar_width != Some(sidebar_pref.width);
        if dirty {
            self.last_synced_location = Some(location.clone());
            self.last_captured_view_mode = Some(view_mode);
            self.last_captured_sidebar_width = Some(sidebar_pref.width);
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

        let toolbar = self.toolbar();
        let height = toolbar.height(cx);

        let sidebar = Sidebar::new(
            "keeper-sidebar",
            sidebar_pref,
            self.sidebar.source_list.clone(),
            div(),
        )
        .geometry(KEEPER_SHELL_GEOMETRY)
        .on_change({
            let this = cx.weak_entity();
            move |preference, _, cx| {
                // Failure means the window is closing.
                let _ = this.update(cx, |this, cx| {
                    this.sidebar.set_preference(*preference, cx);
                    cx.notify();
                });
            }
        });

        let browser_column = self.browser_column(cx);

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

        let context_menu = self.context_menu.clone();
        let scope = CommandScope::new(
            "keeper-commands",
            menus::KEY_CONTEXT,
            self.browser.registry.clone(),
        )
        .child(
            WindowFrame::new(title)
                .role(WindowRole::Document)
                .toolbar(toolbar, height)
                .bottom_bar(bottom)
                .child(
                    div()
                        .size_full()
                        .flex()
                        .child(sidebar)
                        .child(browser_column),
                ),
        );
        div()
            .size_full()
            .child(scope)
            .children(context_menu)
            .into_any_element()
    }
}

impl KeeperWindow {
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
        .autosave(Rc::new(self.app.toolbars()), toolbar::KEY)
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
