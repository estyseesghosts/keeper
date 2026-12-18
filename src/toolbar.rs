//! The one declaration of Keeper's toolbar items.
//!
//! The browser window builds its live toolbar from [`items`]; Preferences
//! builds the customization palette from [`customizable_items`]. Item ids are
//! saved in toolbar layouts, so changing one discards that part of a user's
//! arrangement.

use gpui::Entity;
use silvestris::core::command::MenuModel;
use silvestris::file_browser::chrome;
use silvestris::file_browser::commands;
use silvestris::icons::TemplateImage;
use silvestris::toolbar::ToolbarItem;
use silvestris::toolbar::ToolbarSegment;
use silvestris_controls::text_field::TextField;

/// The key the toolbar's arrangement is saved under.
pub(crate) const KEY: &str = "keeper-toolbar";

// Sampled from the 10.6 Finder captures in HIG-09
// (`vm-screenshots/finder.png` and the Finder Home image).
const NAVIGATION_SEGMENT_WIDTH: f32 = 27.0;
const VIEW_SEGMENT_WIDTH: f32 = 28.0;
const SEARCH_WIDTH: f32 = 227.0;

/// Space the Finder leaves at both ends of its toolbar.
pub(crate) const EDGE_INSET: f32 = 8.0;

/// The items a user may rearrange or remove, in their default order.
#[must_use]
pub(crate) fn customizable_items() -> Vec<ToolbarItem> {
    let segment = |id: &'static str, label: &'static str, image, command| {
        ToolbarSegment::new(id, label).image(image).command(command)
    };
    let view = ToolbarItem::segmented(
        "view",
        "View",
        vec![
            segment(
                "view-icons",
                "as Icons",
                TemplateImage::IconView,
                commands::VIEW_ICONS,
            ),
            segment(
                "view-list",
                "as List",
                TemplateImage::ListView,
                commands::VIEW_LIST,
            ),
            segment(
                "view-columns",
                "as Columns",
                TemplateImage::ColumnView,
                commands::VIEW_COLUMNS,
            ),
        ],
        // The command registry owns which segment is checked.
        None::<&str>,
        // Each segment runs its command; there is nothing else to do.
        |_, _, _| {},
    )
    .width(VIEW_SEGMENT_WIDTH);
    // Finder joins Back and Forward into one two-segment control.
    let navigation = ToolbarItem::segmented(
        "navigation",
        "Back/Forward",
        vec![
            segment("back", "Back", TemplateImage::Back, commands::BACK),
            segment(
                "forward",
                "Forward",
                TemplateImage::Forward,
                commands::FORWARD,
            ),
        ],
        None::<&str>,
        |_, _, _| {},
    )
    .width(NAVIGATION_SEGMENT_WIDTH);
    let action = ToolbarItem::pop_down(
        "action",
        "Action",
        MenuModel {
            label: "Action".into(),
            entries: chrome::action_menu_entries(),
        },
    )
    .image(TemplateImage::Action);
    vec![
        navigation.optional(true),
        view.optional(true),
        action.optional(true),
    ]
}

/// The live toolbar's items: the customizable ones, then Search held at the
/// trailing edge.
#[must_use]
pub(crate) fn items(search: Entity<TextField>) -> Vec<ToolbarItem> {
    let mut items = customizable_items();
    items.push(ToolbarItem::flexible_space("flexible-space"));
    items.push(ToolbarItem::search("search", "Search", search).width(SEARCH_WIDTH));
    items
}

#[cfg(test)]
mod tests {
    use silvestris::toolbar::ToolbarLayout;

    use super::customizable_items;

    // Saved arrangements refer to these ids. Changing one needs a migration.
    #[test]
    fn default_arrangement_keeps_its_saved_ids() {
        let layout = ToolbarLayout::default_for(&customizable_items());
        assert_eq!(layout.order, ["navigation", "view", "action"]);
        assert!(layout.hidden.is_empty());
    }
}
