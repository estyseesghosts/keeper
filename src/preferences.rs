//! Preferences window for Keeper.
//!
//! General (new-window view, the default-location pop-up and toolbar
//! customization), Sidebar (whether new
//! windows show it) and Advanced (hidden files in new windows), all bound to
//! `KeeperPreferences`. The last-selected pane is saved and restored.

use std::path::Path;
use std::path::PathBuf;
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
use silvestris::controls::PopUpButton;
use silvestris::controls::RadioGroup;
use silvestris::controls::RadioOption;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileViewMode;
use silvestris::file_browser::PlaceSection;
use silvestris::file_panel::OpenPanel;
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

/// The rows of the "New windows show" pop-up.
struct DefaultLocationMenu {
    labels: Vec<SharedString>,
    /// One path per row; `None` for the separator and `Other…`.
    paths: Vec<Option<PathBuf>>,
    selected: usize,
    separators: Vec<usize>,
}

/// Build the pop-up rows: Home, provider places, favorites, the saved folder
/// when it is not already listed, a separator and `Other…`, deduplicated by
/// path in that order.
fn default_location_menu(
    home: Option<(PathBuf, SharedString)>,
    places: Vec<(PathBuf, SharedString)>,
    favorites: Vec<(PathBuf, SharedString)>,
    saved: Option<PathBuf>,
    saved_label: Option<SharedString>,
) -> DefaultLocationMenu {
    let mut entries: Vec<(PathBuf, SharedString)> = Vec::new();
    for (path, label) in home.into_iter().chain(places).chain(favorites) {
        if !entries.iter().any(|(known, _)| *known == path) {
            entries.push((path, label));
        }
    }
    let mut selected = saved
        .as_ref()
        .and_then(|saved| entries.iter().position(|(path, _)| path == saved));
    if selected.is_none() {
        if let Some(saved) = saved {
            let label = saved_label.unwrap_or_else(|| path_label(&saved));
            entries.push((saved, label));
            selected = Some(entries.len() - 1);
        }
    }
    let separator = entries.len();
    let selected = selected.unwrap_or(if separator == 0 {
        // No real rows: the only choice is `Other…`, which sits after the
        // separator.
        separator + 1
    } else {
        // Otherwise fall back to the first row.
        0
    });
    let mut labels: Vec<SharedString> = entries.iter().map(|(_, label)| label.clone()).collect();
    let mut paths: Vec<Option<PathBuf>> = entries.into_iter().map(|(path, _)| Some(path)).collect();
    labels.push(SharedString::from(""));
    paths.push(None);
    labels.push(SharedString::from("Other…"));
    paths.push(None);
    DefaultLocationMenu {
        labels,
        paths,
        selected,
        separators: vec![separator],
    }
}

/// The pop-up rows for this app: places from the shared cache, favorites and
/// the saved folder.
fn location_choices(app: &KeeperApp, cx: &App) -> DefaultLocationMenu {
    let home = app.provider.home().and_then(|location| {
        let path = app.provider.resolve(&location)?;
        Some((path, app.provider.label(&location, cx)))
    });
    let places: Vec<(PathBuf, SharedString)> = app
        .default_location_places
        .read(cx)
        .iter()
        .filter(|place| place.section == PlaceSection::Places)
        .filter_map(|place| {
            let path = app.provider.resolve(&place.id)?;
            Some((path, place.label.clone()))
        })
        .collect();
    let favorites: Vec<(PathBuf, SharedString)> = app
        .preferences
        .read(cx)
        .value()
        .favorites
        .iter()
        .map(|path| (path.clone(), folder_label(app, path, cx)))
        .collect();
    let saved = app.preferences.read(cx).value().default_location.clone();
    let saved_label = saved.as_ref().map(|path| folder_label(app, path, cx));
    default_location_menu(home, places, favorites, saved, saved_label)
}

/// A folder's name for the pop-up. Never touches the filesystem, so a
/// disconnected folder still has a label.
fn folder_label(app: &KeeperApp, path: &Path, cx: &App) -> SharedString {
    app.provider
        .location_for(path)
        .map(|location| app.provider.label(&location, cx))
        .unwrap_or_else(|| path_label(path))
}

fn path_label(path: &Path) -> SharedString {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
        .into()
}

/// Ask for a folder with Silvestris's Open panel and save it as the
/// new-window default. Only an accepted directory is saved.
fn choose_folder(app: &Rc<KeeperApp>, window: &mut Window, cx: &mut App) {
    let provider: Rc<dyn FileProvider> = app.provider.clone();
    let start = app
        .preferences
        .read(cx)
        .value()
        .default_location
        .clone()
        .or_else(|| {
            app.provider
                .home()
                .and_then(|location| app.provider.resolve(&location))
        });
    let saver = app.clone();
    let mut panel = OpenPanel::new(provider)
        .title("Choose a folder")
        .confirmation_label("Choose")
        .can_choose_files(false)
        .can_choose_directories(true)
        .allows_multiple(false)
        .on_finish(move |outcome, cx| {
            if !outcome.accepted() {
                return;
            }
            if let Some(path) = outcome.first_path() {
                let path = path.clone();
                save(
                    &saver,
                    "default_location",
                    |value| value.default_location = Some(path),
                    cx,
                );
            }
        });
    if let Some(start) = start {
        panel = panel.directory_path(start);
    }
    let _panel = panel.run_modal(window, cx);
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

    let menu = location_choices(app, cx);
    let separators = menu.separators;
    let paths = menu.paths;
    let chooser = app.clone();
    let default_location =
        PopUpButton::new("pref-default-location", "New windows show", menu.labels)
            .selected(Some(menu.selected))
            .separators(separators)
            .on_choose(
                move |index, window, cx| match paths.get(*index).cloned().flatten() {
                    Some(path) => save(
                        &chooser,
                        "default_location",
                        |value| value.default_location = Some(path),
                        cx,
                    ),
                    None => choose_folder(&chooser, window, cx),
                },
            );

    let open_in_new_window = app.preferences.read(cx).value().open_folders_in_new_window;
    let opener = app.clone();
    let open_folders = Checkbox::new(
        "pref-open-folders-in-new-window",
        "Always open folders in a new window",
    )
    .checked(open_in_new_window)
    .on_change(move |checked, _, cx| {
        let open = *checked == CheckState::On;
        save(
            &opener,
            "open_folders_in_new_window",
            |value| value.open_folders_in_new_window = open,
            cx,
        );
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
        .child("New windows show:")
        .child(default_location)
        // Its own group, not part of the "New windows show" choice above.
        .child(gpui::div().pt(px(8.)).child(open_folders))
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

#[cfg(test)]
mod tests {
    use super::default_location_menu;
    use gpui::SharedString;
    use std::path::PathBuf;

    fn entry(path: &str) -> (PathBuf, SharedString) {
        (PathBuf::from(path), SharedString::from(path))
    }

    #[test]
    fn home_is_first_and_selected_without_a_saved_folder() {
        let menu = default_location_menu(
            Some(entry("/home/me")),
            vec![entry("/home/me/Documents")],
            Vec::new(),
            None,
            None,
        );
        assert_eq!(
            menu.labels.first().map(|label| label.as_ref()),
            Some("/home/me")
        );
        assert_eq!(menu.paths[menu.selected], Some(PathBuf::from("/home/me")));
    }

    #[test]
    fn a_saved_folder_selects_its_row() {
        let menu = default_location_menu(
            Some(entry("/home/me")),
            vec![entry("/home/me/Documents")],
            Vec::new(),
            Some(PathBuf::from("/home/me/Documents")),
            None,
        );
        assert_eq!(menu.selected, 1);
        assert_eq!(
            menu.paths[menu.selected],
            Some(PathBuf::from("/home/me/Documents"))
        );
    }

    #[test]
    fn duplicate_favorites_are_dropped() {
        let menu = default_location_menu(
            Some(entry("/home/me")),
            vec![entry("/home/me/Documents")],
            vec![entry("/home/me/Documents"), entry("/home/me/Projects")],
            None,
            None,
        );
        let documents = PathBuf::from("/home/me/Documents");
        let count = menu
            .paths
            .iter()
            .filter(|path| path.as_deref() == Some(documents.as_path()))
            .count();
        assert_eq!(count, 1);
        assert!(menu
            .paths
            .contains(&Some(PathBuf::from("/home/me/Projects"))));
    }

    #[test]
    fn an_unlisted_saved_folder_is_added_before_other() {
        let menu = default_location_menu(
            Some(entry("/home/me")),
            Vec::new(),
            Vec::new(),
            Some(PathBuf::from("/mnt/projects")),
            Some(SharedString::from("projects")),
        );
        let other = menu.labels.len() - 1;
        assert_eq!(menu.selected, other - 2);
        assert_eq!(
            menu.paths[menu.selected],
            Some(PathBuf::from("/mnt/projects"))
        );
    }

    #[test]
    fn other_is_last_and_pathless() {
        let menu =
            default_location_menu(Some(entry("/home/me")), Vec::new(), Vec::new(), None, None);
        assert_eq!(
            menu.labels.last().map(|label| label.as_ref()),
            Some("Other…")
        );
        assert_eq!(menu.paths.last(), Some(&None));
        assert_eq!(menu.separators, vec![menu.paths.len() - 2]);
    }
}
