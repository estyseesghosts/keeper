//! App-specific command IDs.
//!
//! Silvestris browser commands keep their existing `browser.*` IDs; this
//! module defines only commands that belong to Keeper itself (Get Info,
//! preferences, new window, toolbar/sidebar toggles). Command execution still
//! routes through the shared `CommandRegistry`/responder chain.

use silvestris::core::command::CommandId;

/// Open a new Keeper window.
pub const NEW_WINDOW: &str = "keeper.new-window";
/// Show the Get Info panel for the current selection.
pub const INFO: &str = "keeper.get-info";
/// Open the preferences window.
pub const PREFERENCES: &str = "keeper.preferences";
/// Show/hide the sidebar.
pub const TOGGLE_SIDEBAR: &str = "keeper.toggle-sidebar";
/// Show/hide the path bar.
pub const TOGGLE_PATH_BAR: &str = "keeper.toggle-path-bar";
/// Customize the toolbar.
pub const CUSTOMIZE_TOOLBAR: &str = "keeper.customize-toolbar";

pub fn new_window() -> CommandId {
    CommandId::new(NEW_WINDOW)
}

pub fn info() -> CommandId {
    CommandId::new(INFO)
}

pub fn preferences() -> CommandId {
    CommandId::new(PREFERENCES)
}

pub fn toggle_sidebar() -> CommandId {
    CommandId::new(TOGGLE_SIDEBAR)
}

pub fn toggle_path_bar() -> CommandId {
    CommandId::new(TOGGLE_PATH_BAR)
}

pub fn customize_toolbar() -> CommandId {
    CommandId::new(CUSTOMIZE_TOOLBAR)
}
