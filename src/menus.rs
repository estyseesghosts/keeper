//! Finder-shaped menu models.
//!
//! Builds the application, File, Edit, View, Go, Window and Help menu models
//! from command descriptors published on each window's command registry.
//! Enabled/checked state comes from the descriptors (kept in sync by
//! `install_browser_commands`), not from a second selection-count tree.

use std::rc::Rc;

use gpui::App;
use gpui::Entity;
use silvestris::command;
use silvestris::command::CommandRegistry;
use silvestris::core::command::{CommandDescriptor, CommandId, MenuEntry, MenuModel};
use silvestris::file_browser;
use silvestris::menu;
use silvestris::standard_menus;
use silvestris::standard_menus::ids as std_ids;
use silvestris::window_controller;

use crate::app::KeeperApp;
use crate::commands;

/// The key context command shortcuts apply in. It matches the window's
/// `CommandScope`.
pub const KEY_CONTEXT: &str = "Keeper";

/// Bind the shortcuts of every command in `registry`. Windows register the
/// same command ids, so binding again replaces rather than accumulates.
pub fn bind_shortcuts(registry: &Entity<CommandRegistry>, cx: &mut App) {
    if let Err(error) = command::apply_bindings(registry, &[KEY_CONTEXT], cx) {
        eprintln!("keeper: could not bind command shortcuts: {error}");
    }
}

/// Show the active window's commands in the global menu bar. Only macOS has
/// one; other platforms get no menu row inside the window.
pub fn publish_native(registry: &Entity<CommandRegistry>, cx: &mut App) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let models = finder_models(registry, cx);
    let menus = menu::native_menus(&models, registry.read(cx).descriptors());
    cx.set_menus(menus);
}

/// Register Keeper-specific command handlers and Silvestris standard command
/// handlers on a window's command registry.
///
/// Standard commands (About, Preferences, Hide, Quit, Minimize, Zoom, Bring
/// All to Front, window list) are installed through [`StandardMenus`] so their
/// labels, shortcuts and handlers come from one place. Keeper-specific
/// commands (new window, preferences, sidebar/path-bar toggles) are
/// registered here.
pub fn install(registry: &Entity<CommandRegistry>, app: &Rc<KeeperApp>, cx: &mut App) {
    let app_for_new_window = app.clone();
    let app_for_preferences = app.clone();
    registry.update(cx, |registry, cx| {
        // New Finder Window — opens the default location in a new window.
        let _ = registry.register(
            CommandDescriptor::action(crate::commands::NEW_WINDOW, "New Finder Window")
                .shortcut("secondary-n"),
            move |_, _, cx| {
                crate::keeper_window::open_default(&app_for_new_window, cx);
            },
            cx,
        );
        // Preferences — opens the preferences window (Task 11).
        let _ = registry.register(
            CommandDescriptor::action(crate::commands::PREFERENCES, "Preferences…")
                .shortcut("secondary-,"),
            move |_, _, cx| {
                let app = app_for_preferences.clone();
                crate::preferences::open_preferences(&app, cx);
            },
            cx,
        );
        // Toggle sidebar visibility.
        let _ = registry.register(
            CommandDescriptor::action(crate::commands::TOGGLE_SIDEBAR, "Show Sidebar"),
            move |_, _, cx| {
                eprintln!("keeper: toggle sidebar is not yet implemented");
                let _ = cx;
            },
            cx,
        );
        // Toggle path bar visibility.
        let _ = registry.register(
            CommandDescriptor::action(crate::commands::TOGGLE_PATH_BAR, "Show Path Bar"),
            move |_, _, cx| {
                eprintln!("keeper: toggle path bar is not yet implemented");
                let _ = cx;
            },
            cx,
        );
        // Customize the toolbar.
        let _ = registry.register(
            CommandDescriptor::action(crate::commands::CUSTOMIZE_TOOLBAR, "Customize Toolbar…"),
            move |_, _, cx| {
                eprintln!("keeper: toolbar customization is not yet implemented");
                let _ = cx;
            },
            cx,
        );
    });

    // Silvestris standard commands: About, Preferences, Hide, Quit, Undo,
    // Cut, Copy, Paste, Select All, Minimize, Zoom, Bring All to Front,
    // window list. Commands already registered by the app or by
    // `install_browser_commands` keep their handlers; StandardMenus only
    // adopts their labels and shortcuts.
    let standard = standard_menus::StandardMenus::new("Keeper");
    standard.install(registry, cx);
}

/// Build all Finder menu models for a window: application, File, Edit, View,
/// Go, Window, Help. Commands that are not registered on the registry are
/// dropped so menus only contain actionable items.
pub fn finder_models(registry: &Entity<CommandRegistry>, cx: &App) -> Vec<MenuModel> {
    let descriptors = registry.read(cx).descriptors();
    let known = |id: &str| descriptors.get(&CommandId::new(id)).is_some();
    let cmd = |id: &str| MenuEntry::Command(CommandId::new(id));
    /// Keep only entries whose command is registered, collapsing separators.
    let pick = |entries: Vec<MenuEntry>| -> Vec<MenuEntry> {
        let kept: Vec<MenuEntry> = entries
            .into_iter()
            .filter(|entry| match entry {
                MenuEntry::Command(id) => known(id.as_str()),
                _ => true,
            })
            .collect();
        tidy_separators(kept)
    };

    let mut menus: Vec<MenuModel> = Vec::new();

    // Application menu.
    menus.push(MenuModel {
        label: "Keeper".into(),
        entries: pick(vec![
            cmd(std_ids::ABOUT),
            MenuEntry::Separator,
            cmd(crate::commands::PREFERENCES),
            MenuEntry::Separator,
            cmd(std_ids::HIDE),
            cmd(std_ids::HIDE_OTHERS),
            cmd(std_ids::SHOW_ALL),
            MenuEntry::Separator,
            cmd(std_ids::QUIT),
        ]),
    });

    // File menu.
    menus.push(MenuModel {
        label: "File".into(),
        entries: pick(vec![
            cmd(crate::commands::NEW_WINDOW),
            cmd(file_browser::commands::NEW_FOLDER),
            MenuEntry::Separator,
            cmd(std_ids::CLOSE),
            cmd(crate::commands::INFO),
            cmd(file_browser::commands::DUPLICATE),
            cmd(file_browser::commands::TRASH),
        ]),
    });

    // Edit menu.
    menus.push(MenuModel {
        label: "Edit".into(),
        entries: pick(vec![
            cmd(file_browser::commands::UNDO),
            MenuEntry::Separator,
            cmd(file_browser::commands::CUT),
            cmd(file_browser::commands::COPY),
            cmd(file_browser::commands::PASTE),
            cmd(std_ids::SELECT_ALL),
        ]),
    });

    // View menu.
    menus.push(MenuModel {
        label: "View".into(),
        entries: pick(vec![
            cmd(file_browser::commands::VIEW_ICONS),
            cmd(file_browser::commands::VIEW_LIST),
            cmd(file_browser::commands::VIEW_COLUMNS),
            MenuEntry::Separator,
            cmd(crate::commands::TOGGLE_SIDEBAR),
            cmd(crate::commands::TOGGLE_PATH_BAR),
            MenuEntry::Separator,
            cmd(crate::commands::CUSTOMIZE_TOOLBAR),
        ]),
    });

    // Go menu — Finder-specific, missing from Silvestris StandardMenus.
    menus.push(MenuModel {
        label: "Go".into(),
        entries: pick(vec![
            cmd(file_browser::commands::BACK),
            cmd(file_browser::commands::FORWARD),
            MenuEntry::Separator,
            cmd(file_browser::commands::UP),
            cmd(file_browser::commands::HOME),
            MenuEntry::Separator,
            cmd(file_browser::commands::GO_TO_LOCATION),
        ]),
    });

    // Window menu: standard items plus the live window list.
    let mut window_entries = pick(vec![
        cmd(std_ids::MINIMIZE),
        cmd(std_ids::ZOOM),
        MenuEntry::Separator,
        cmd(std_ids::BRING_ALL_TO_FRONT),
    ]);
    let list = window_controller::window_menu(cx);
    if !list.is_empty() {
        window_entries.push(MenuEntry::Separator);
        for item in list {
            window_entries.push(cmd(&format!("{}{}", std_ids::WINDOW_ITEM, item.id.0)));
        }
    }
    menus.push(MenuModel {
        label: "Window".into(),
        entries: window_entries,
    });

    // Help menu.
    menus.push(MenuModel {
        label: "Help".into(),
        entries: pick(vec![cmd(std_ids::HELP)]),
    });

    menus
}

/// Collapse adjacent separators and trim leading/trailing separators.
fn tidy_separators(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::new();
    for entry in entries {
        let separator = matches!(entry, MenuEntry::Separator);
        if separator
            && out
                .last()
                .is_none_or(|last| matches!(last, MenuEntry::Separator))
        {
            continue;
        }
        out.push(entry);
    }
    while out
        .last()
        .is_some_and(|last| matches!(last, MenuEntry::Separator))
    {
        out.pop();
    }
    out
}
