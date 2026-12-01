//! App-specific command IDs.
//!
//! Silvestris browser commands keep their existing `browser.*` IDs; this
//! module defines only commands that belong to Keeper itself (Get Info,
//! preferences, new window, toolbar/sidebar toggles). Command execution still
//! routes through the shared `CommandRegistry`/responder chain.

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
/// Focus the toolbar search field.
pub const FOCUS_SEARCH: &str = "keeper.focus-search";
