//! Preferences window for Keeper.
//!
//! General (new-window view and toolbar customization), Sidebar (whether new
//! windows show it) and Advanced (hidden files in new windows), all bound to
//! `KeeperPreferences`. The last-selected pane is saved and restored.

use std::rc::Rc;

use gpui::px;
use gpui::App;
use gpui::AppContext;
use gpui::Bounds;
use gpui::Div;
use gpui::IntoElement;
use gpui::ParentElement;
use gpui::SharedString;
use gpui::Styled;
use gpui::Window;
use silvestris::controls::Button;
use silvestris::controls::CheckState;
use silvestris::controls::Checkbox;
use silvestris::controls::ControlSize;
use silvestris::controls::RadioGroup;
use silvestris::controls::RadioOption;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileViewMode;
use silvestris::preferences::PreferenceCategory;
use silvestris::preferences::PreferencePane;
use silvestris::preferences::PreferencesHost;
use silvestris::preferences::PreferencesWindow;
use silvestris::preferences::PreferencesWindowOptions;
use silvestris::toolbar::ToolbarLayout;
use silvestris::toolbar::ToolbarPalette;
use silvestris::toolbar::ToolbarStore;

use crate::app::KeeperApp;
use crate::persistence::KeeperPreferences;
use crate::toolbar;

/// Stable pane identifiers (not user-visible labels).
// xtask-allow-file(non-leaf-module): the pane ids are three constants that
// belong beside the panes they name, not in a separate leaf module.
mod pane {
    pub(crate) const GENERAL: &str = "general";
    pub(crate) const SIDEBAR: &str = "sidebar";
    pub(crate) const ADVANCED: &str = "advanced";
}

/// Open Preferences on the General pane, which holds toolbar customization.
pub(crate) fn open_toolbar_customization(app: &Rc<KeeperApp>, cx: &mut App) {
    let open_id = app.preferences_window_slot.window_id();
    let open = cx
        .windows()
        .into_iter()
        .find(|window| Some(window.window_id()) == open_id);
    if let Some(open) = open {
        // Close, so the window reopens on the pane just selected.
        // Failure means it already closed.
        let _unused = open.update(cx, |_, window, _| window.remove_window());
    }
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
    open_preferences(app, cx);
}

/// Open (or activate) the Keeper preferences window. Created once per app;
/// the slot keeps it alive across opens.
pub(crate) fn open_preferences(app: &Rc<KeeperApp>, cx: &mut App) {
    let app_for_content = app.clone();
    let app_for_load = app.clone();
    let app_for_save = app.clone();
    let slot = &app.preferences_window_slot;

    let host = cx.new(|cx| {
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
                let pane = pane_id.map(ToString::to_string);
                let saved = app_for_save.preferences.update(cx, |preferences, cx| {
                    preferences.set(
                        "last_preferences_pane",
                        |value| value.last_preferences_pane = pane,
                        cx,
                    )
                });
                if let Err(error) = saved {
                    eprintln!("keeper: could not save the selected pane: {error}");
                }
            },
        );
        // The host does not restore the saved pane by itself.
        host.controller_mut().restore(cx);
        host
    });

    let bounds = Bounds::centered(None, gpui::size(gpui::px(520.), gpui::px(460.)), cx);
    let opened = PreferencesWindow::open_or_activate(
        host,
        PreferencesWindowOptions::default(),
        bounds,
        slot,
        cx,
    );
    if let Err(error) = opened {
        eprintln!("keeper: could not open Preferences: {error:#}");
    }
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

/// Save one preference and redraw the windows that show it.
fn save(app: &KeeperApp, key: &str, change: impl FnOnce(&mut KeeperPreferences), cx: &mut App) {
    let saved = app
        .preferences
        .update(cx, |preferences, cx| preferences.set(key, change, cx));
    if let Err(error) = saved {
        eprintln!("keeper: could not save {key}: {error}");
    }
    cx.refresh_windows();
}

/// A pane's padded column.
fn column() -> Div {
    gpui::div().p(px(16.)).flex().flex_col().gap(px(12.))
}

/// General pane: the view new windows open in, and the toolbar's contents.
fn general_pane(app: &Rc<KeeperApp>, cx: &App) -> impl IntoElement {
    const MODES: [(FileViewMode, &str); 3] = [
        (FileViewMode::Icons, "as Icons"),
        (FileViewMode::List, "as List"),
        (FileViewMode::Columns, "as Columns"),
    ];
    let current = app.preferences.read(cx).value().default_view_mode;
    let chosen = app.clone();
    let view_mode = RadioGroup::new(
        "pref-view",
        "Default view for new windows",
        MODES
            .iter()
            .map(|(_, label)| RadioOption::new(*label))
            .collect(),
    )
    .selected(MODES.iter().position(|(mode, _)| *mode == current))
    .on_select(move |index, _, cx| {
        if let Some(&(mode, _)) = MODES.get(*index) {
            save(
                &chosen,
                "default_view_mode",
                |value| value.default_view_mode = mode,
                cx,
            );
        }
    });

    let items = toolbar::customizable_items();
    let store = Rc::new(app.toolbars());
    let layout = store
        .load(toolbar::KEY, cx)
        .unwrap_or_else(|| ToolbarLayout::default_for(&items));
    let palette = ToolbarPalette::new("keeper-palette", "Customize toolbar", items, layout)
        .autosave(store, toolbar::KEY)
        .on_change(|_, _, cx| cx.refresh_windows());

    column()
        .child("Default view for new windows:")
        .child(view_mode)
        .child("Toolbar")
        .child(palette)
}

/// Sidebar pane: whether new windows show the source list, and which
/// favorites the user can remove. Open windows follow a removal through their
/// preferences observer.
fn sidebar_pane(app: &Rc<KeeperApp>, cx: &App) -> impl IntoElement {
    let shown = app.preferences.read(cx).value().sidebar.expanded;
    let chooser = app.clone();
    let visibility = Checkbox::new("pref-show-sidebar", "Show sidebar in new windows")
        .checked(shown)
        .on_change(move |checked, _, cx| {
            let expanded = *checked == CheckState::On;
            save(
                &chooser,
                "sidebar",
                |value| value.sidebar.expanded = expanded,
                cx,
            );
        });

    let favorites = app.preferences.read(cx).value().favorites.clone();
    let mut rows = gpui::div().flex().flex_col().gap(px(4.));
    if favorites.is_empty() {
        rows = rows.child("Drag a folder into the sidebar to add a favorite.");
    }
    for (index, path) in favorites.iter().enumerate() {
        let label = app
            .provider
            .location_for(path)
            .map(|location| app.provider.label(&location, cx))
            .unwrap_or_else(|| SharedString::from(path.display().to_string()));
        let remover = app.clone();
        let path = path.clone();
        rows = rows.child(
            gpui::div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(gpui::div().flex_1().child(label))
                .child(
                    Button::new(
                        SharedString::from(format!("remove-favorite-{index}")),
                        "Remove",
                    )
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let path = path.clone();
                        save(
                            &remover,
                            "favorites",
                            |value| value.favorites.retain(|saved| saved != &path),
                            cx,
                        );
                    }),
                ),
        );
    }

    column().child(visibility).child("Favorites").child(rows)
}

/// Advanced pane: hidden files.
fn advanced_pane(app: &Rc<KeeperApp>, cx: &App) -> impl IntoElement {
    let show_hidden = app.preferences.read(cx).value().show_hidden;
    let app = app.clone();
    column().child(
        Checkbox::new("pref-show-hidden", "Show hidden files in new windows")
            .checked(show_hidden)
            .on_change(move |checked, _, cx| {
                let show = *checked == CheckState::On;
                save(&app, "show_hidden", |value| value.show_hidden = show, cx);
            }),
    )
}
