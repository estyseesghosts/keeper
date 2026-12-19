//! App-specific command IDs.
//!
//! Silvestris browser commands keep their existing `browser.*` IDs; this
//! module defines only commands that belong to Keeper itself (Get Info,
//! preferences, new window, toolbar/sidebar toggles). Command execution still
//! routes through the shared `CommandRegistry`/responder chain.

/// Open a new Keeper window.
pub(crate) const NEW_WINDOW: &str = "keeper.new-window";
/// Show the Get Info window for the current selection.
pub(crate) const INFO: &str = "keeper.get-info";
/// Open the preferences window.
pub(crate) const PREFERENCES: &str = "keeper.preferences";
/// Show/hide the sidebar.
pub(crate) const TOGGLE_SIDEBAR: &str = "keeper.toggle-sidebar";
/// Show/hide the path bar.
pub(crate) const TOGGLE_PATH_BAR: &str = "keeper.toggle-path-bar";
/// Show/hide the toolbar.
pub(crate) const TOGGLE_TOOLBAR: &str = "keeper.toggle-toolbar";
/// Show/hide the status bar.
pub(crate) const TOGGLE_STATUS_BAR: &str = "keeper.toggle-status-bar";
/// Customize the toolbar.
pub(crate) const CUSTOMIZE_TOOLBAR: &str = "keeper.customize-toolbar";
/// Focus the toolbar search field.
pub(crate) const FOCUS_SEARCH: &str = "keeper.focus-search";
