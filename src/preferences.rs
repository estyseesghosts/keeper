//! Preferences window for Keeper.
//!
//! General / Sidebar / Advanced panes bound directly to `KeeperPreferences`.
//! The last-selected pane is persisted through `with_persistence`. Toolbar
//! customization is available through `ToolbarPalette`, persisted via
//! `PreferencesToolbars` (the `ToolbarStore` adapter from Task 2).

use std::rc::Rc;

use gpui::px;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::Entity;
use gpui::IntoElement;
use gpui::ParentElement;
use gpui::Render;
use gpui::SharedString;
use gpui::Styled;
use gpui::Window;
use silvestris::controls::CheckState;
use silvestris::controls::Checkbox;
use silvestris::file_browser::FileViewMode;
use silvestris::preferences::PreferenceCategory;
use silvestris::preferences::PreferencePane;
use silvestris::preferences::PreferencesHost;
use silvestris::preferences::PreferencesWindow;
use silvestris::preferences::PreferencesWindowOptions;
use silvestris::preferences::PreferencesWindowSlot;
use silvestris::prefs::Preferences;
use silvestris::toolbar::ToolbarLayout;
use silvestris::toolbar::ToolbarPalette;
use silvestris::toolbar::ToolbarStore;
use silvestris::window_controller::WindowRequest;
use silvestris::window_role::WindowRole;

use crate::app::KeeperApp;
use crate::persistence::KeeperPreferences;
use crate::toolbar;

/// Stable pane identifiers (not user-visible labels).
mod pane {
    pub const GENERAL: &str = "general";
    pub const SIDEBAR: &str = "sidebar";
    pub const ADVANCED: &str = "advanced";
}

/// Open Preferences on the General pane, which holds toolbar customization.
pub fn open_toolbar_customization(app: &Rc<KeeperApp>, cx: &mut App) {
    let saved = app.preferences.update(cx, |preferences, cx| {
        preferences.set(
            "last_preferences_pane",
            |value| value.last_preferences_pane = Some(pane::GENERAL.to_string()),
            cx,
        )
    });
    if let Err(error) = saved {
        eprintln!("keeper: could not select the General pane: {error}");
    }
    let open_id = app.preferences_window_slot.window_id();
    let open = cx
        .windows()
        .into_iter()
        .find(|window| Some(window.window_id()) == open_id);
    if let Some(open) = open {
        // Close, so the window reopens on the pane just selected.
        // Failure means it already closed.
        let _ = open.update(cx, |_, window, _| window.remove_window());
    }
    open_preferences(app, cx);
}

/// Open (or activate) the Keeper preferences window. Created once per app;
/// the slot keeps it alive across opens.
pub fn open_preferences(app: &Rc<KeeperApp>, cx: &mut App) {
    let app_for_content = app.clone();
    let app_for_load = app.clone();
    let app_for_save = app.clone();
    let slot = &app.preferences_window_slot;

    let host = cx.new(|_| {
        let categories = vec![
            PreferenceCategory::new(
                "General",
                vec![PreferencePane::new(pane::GENERAL, "General")],
            ),
            PreferenceCategory::new(
                "Sidebar",
                vec![PreferencePane::new(pane::SIDEBAR, "Sidebar")],
            ),
            PreferenceCategory::new(
                "Advanced",
                vec![PreferencePane::new(pane::ADVANCED, "Advanced")],
            ),
        ];
        let content = move |pane_id: &SharedString, _window: &mut Window, cx: &mut App| {
            render_pane(&app_for_content, pane_id, cx).into_any_element()
        };
        let sizing = silvestris::preferences::PreferencesSizing::new(520.0, 0.0);
        let mut host = PreferencesHost::new("Keeper Preferences", categories, sizing, content);
        host = host.with_persistence(
            move |cx| {
                app_for_load
                    .preferences
                    .read(cx)
                    .value()
                    .last_preferences_pane
                    .clone()
                    .map(SharedString::from)
            },
            move |pane_id, cx| {
                app_for_save.preferences.update(cx, |prefs, cx| {
                    prefs.set(
                        "last_preferences_pane",
                        |value| {
                            value.last_preferences_pane = pane_id.cloned().map(|s| s.to_string());
                        },
                        cx,
                    );
                });
            },
        );
        host
    });

    let bounds = Bounds::centered(None, gpui::size(gpui::px(520.), gpui::px(460.)), cx);
    let _ = PreferencesWindow::open_or_activate(
        host,
        PreferencesWindowOptions::default(),
        bounds,
        slot,
        cx,
    );
}

/// Render the content of the currently selected preferences pane.
fn render_pane(app: &Rc<KeeperApp>, pane_id: &SharedString, cx: &App) -> gpui::AnyElement {
    match pane_id.as_ref() {
        pane::GENERAL => general_pane(app, cx).into_any_element(),
        pane::SIDEBAR => sidebar_pane(app, cx).into_any_element(),
        pane::ADVANCED => advanced_pane(app, cx).into_any_element(),
        _ => general_pane(app, cx).into_any_element(),
    }
}

/// General pane: default view mode and toolbar customization.
fn general_pane(app: &Rc<KeeperApp>, cx: &App) -> impl IntoElement {
    let app_clone = app.clone();
    let prefs = app.preferences.clone();
    let view_mode = cx.read_entity(&prefs, |p, _| p.value().default_view_mode);

    let icons_selected = view_mode == FileViewMode::Icons;
    let list_selected = view_mode == FileViewMode::List;
    let columns_selected = view_mode == FileViewMode::Columns;

    let prefs_icons = prefs.clone();
    let prefs_list = prefs.clone();
    let prefs_columns = prefs.clone();

    let items = toolbar::customizable_items();
    let store = Rc::new(app.toolbars());
    let layout = store
        .load(toolbar::KEY, cx)
        .unwrap_or_else(|| ToolbarLayout::default_for(&items));
    let palette = ToolbarPalette::new("keeper-palette", "Customize toolbar", items, layout)
        .autosave(store, toolbar::KEY)
        .on_change(|_, _, cx| cx.refresh_windows());

    gpui::div()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(gpui::div().child("Default view for new windows:"))
        .child(
            gpui::div()
                .flex()
                .gap(px(8.))
                .child(
                    gpui::div()
                        .flex()
                        .items_center()
                        .child(
                            Checkbox::new("pref-view-icons", "as Icons")
                                .checked(icons_selected)
                                .on_change(move |checked, _window, cx| {
                                    if *checked == CheckState::On {
                                        let prefs = prefs_icons.clone();
                                        cx.update_entity(&prefs, |p, cx| {
                                            p.set(
                                                "default_view_mode",
                                                |v| v.default_view_mode = FileViewMode::Icons,
                                                cx,
                                            );
                                        });
                                    }
                                }),
                        )
                        .into_any_element(),
                )
                .child(
                    gpui::div()
                        .flex()
                        .items_center()
                        .child(
                            Checkbox::new("pref-view-list", "as List")
                                .checked(list_selected)
                                .on_change(move |checked, _window, cx| {
                                    if *checked == CheckState::On {
                                        let prefs = prefs_list.clone();
                                        cx.update_entity(&prefs, |p, cx| {
                                            p.set(
                                                "default_view_mode",
                                                |v| v.default_view_mode = FileViewMode::List,
                                                cx,
                                            );
                                        });
                                    }
                                }),
                        )
                        .into_any_element(),
                )
                .child(
                    gpui::div()
                        .flex()
                        .items_center()
                        .child(
                            Checkbox::new("pref-view-columns", "as Columns")
                                .checked(columns_selected)
                                .on_change(move |checked, _window, cx| {
                                    if *checked == CheckState::On {
                                        let prefs = prefs_columns.clone();
                                        cx.update_entity(&prefs, |p, cx| {
                                            p.set(
                                                "default_view_mode",
                                                |v| v.default_view_mode = FileViewMode::Columns,
                                                cx,
                                            );
                                        });
                                    }
                                }),
                        )
                        .into_any_element(),
                ),
        )
        .child(gpui::div().child("Toolbar"))
        .child(palette)
}

/// Sidebar pane: source-list and favorite visibility.
fn sidebar_pane(_app: &Rc<KeeperApp>, _cx: &App) -> impl IntoElement {
    gpui::div()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(gpui::div().child("Sidebar"))
        .child(gpui::div().child(
            "Sidebar contents come from provider places and user favorites. \
                 Favorite order and visibility are managed in the source list itself.",
        ))
}

/// Advanced pane: hidden files and other low-level options.
fn advanced_pane(app: &Rc<KeeperApp>, cx: &App) -> impl IntoElement {
    let app_clone = app.clone();
    let prefs = app.preferences.clone();
    let show_hidden = cx.read_entity(&prefs, |p, _| p.value().show_hidden);

    let prefs2 = prefs.clone();

    gpui::div()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(gpui::div().child("Advanced"))
        .child(
            gpui::div()
                .flex()
                .items_center()
                .child(
                    Checkbox::new("pref-show-hidden", "Show hidden files")
                        .checked(show_hidden)
                        .on_change(move |checked, _window, cx| {
                            let prefs = prefs2.clone();
                            cx.update_entity(&prefs, |p, cx| {
                                p.set(
                                    "show_hidden",
                                    |v| {
                                        v.show_hidden = *checked == CheckState::On;
                                    },
                                    cx,
                                );
                            });
                        }),
                )
                .into_any_element(),
        )
}
