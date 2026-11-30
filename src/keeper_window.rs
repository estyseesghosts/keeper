//! The Keeper window: unified toolbar, source-list sidebar, browser body and
//! bottom status bar.

use std::rc::Rc;

use gpui::div;
use gpui::px;
use gpui::AnyWindowHandle;
use gpui::App;
use gpui::AppContext;
use gpui::Context;
use gpui::Entity;
use gpui::IntoElement;
use gpui::ParentElement;
use gpui::Render;
use gpui::SharedString;
use gpui::Styled;
use gpui::Window;
use silvestris::chrome::WindowFrame;
use silvestris::core::command::MenuModel;
use silvestris::core::layout::ShellGeometry;
use silvestris::core::layout::SidebarPreference;
use silvestris::file_browser::chrome;
use silvestris::file_browser::commands;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileViewMode;
use silvestris::icons::TemplateImage;
use silvestris::sidebar::Sidebar;
use silvestris::toolbar::Toolbar;
use silvestris::toolbar::ToolbarDisplayMode;
use silvestris::toolbar::ToolbarItem;
use silvestris::toolbar::ToolbarSegment;
use silvestris::window_role::WindowRole;
use silvestris_controls::text_field::TextField;

use crate::app::KeeperApp;
use crate::browser::KeeperBrowser;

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

/// One Keeper window: toolbar, source-list sidebar, browser body, status bar.
pub struct KeeperWindow {
    app: Rc<KeeperApp>,
    browser: KeeperBrowser,
    sidebar_width: f32,
    sidebar_expanded: bool,
    search_field: Entity<TextField>,
    window_handle: AnyWindowHandle,
}

impl KeeperWindow {
    /// Open `path` in a new Keeper window.
    pub fn new(
        app: &Rc<KeeperApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
        path: &std::path::Path,
    ) -> Option<Self> {
        let browser = KeeperBrowser::new(app, window, cx, path)?;
        let window_handle = window.window_handle();
        let search_field = cx.new(|cx| {
            let mut field = TextField::new(window, cx);
            field.set_placeholder("Search", cx);
            field
        });
        Some(Self {
            app: app.clone(),
            browser,
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            sidebar_expanded: true,
            search_field,
            window_handle,
        })
    }
}

impl Render for KeeperWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.browser.model.read(cx);
        let title = self.app.provider.label(model.location(), cx);
        let view_mode = model.view();
        let items = model.controller().read(cx).visible_items().len();
        let _ = model;

        let selected = self.browser.view.read(cx).targets(cx).len();
        let status = chrome::status_text(items, selected, None);

        let toolbar = Self::toolbar(self, cx);
        let height = toolbar.height(cx);

        let sidebar_pref = SidebarPreference {
            expanded: self.sidebar_expanded,
            width: self.sidebar_width,
        };
        let sidebar = Sidebar::new(
            "keeper-sidebar",
            sidebar_pref,
            div(), // Task 5 populates the source list here.
            div(),
        )
        .geometry(KEEPER_SHELL_GEOMETRY);

        let mut bottom_children: Vec<gpui::AnyElement> = vec![
            div().child(status.clone()).into_any_element(),
            div().flex_1().into_any_element(),
        ];
        if view_mode == FileViewMode::Icons {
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

        WindowFrame::new(title)
            .role(WindowRole::Document)
            .toolbar(toolbar, height)
            .bottom_bar(bottom)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(sidebar)
                    .child(self.browser.view.clone()),
            )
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
            self.browser.registry(),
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
                ToolbarItem::search("search", "Search", self.search_field.clone()),
            ],
        )
        .display_mode(ToolbarDisplayMode::IconOnly)
    }
}
