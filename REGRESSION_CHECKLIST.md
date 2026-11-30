# Keeper Manual Regression Checklist (Task 13)

This checklist covers the final polish pass for Keeper, a Snow Leopard-style
file manager built on Silvestris. Verify each item before considering the
project complete.

## Build and Style Gates

- [ ] `cargo fmt --check` passes
- [ ] `cargo check` passes with no errors
- [ ] `cargo test` passes (3 persistence tests)
- [ ] `cargo clippy --all-targets` passes with no errors
- [ ] `cargo tree -e features -i silvestris` shows no document/workflow/tiling packages
- [ ] No `Finder`/`finder` type names in source (only descriptive references)
- [ ] No glob imports
- [ ] No casual `unwrap()` in production code (only `expect` with context strings)
- [ ] All `#[non_exhaustive]` matches have fallback `_` arms

## Visual Structure (compare against HIG-09 references)

### Main Window
- [ ] One unified title/toolbar (Aqua, not brushed metal)
- [ ] Blue source-list sidebar on the left
- [ ] White browser content area
- [ ] Toolbar groups in correct order:
  - [ ] Back/Forward grouped together
  - [ ] Icons/List/Columns segmented control (3 segments, no Cover Flow)
  - [ ] Action pop-down
  - [ ] Flexible space
  - [ ] Search field at the right
- [ ] Bottom status bar with item count and free space
- [ ] Icon-size slider visible only in Icon view
- [ ] Dynamic folder title from provider label (not full path)
- [ ] No application menu row inside a Keeper window
- [ ] macOS: global menu bar shows Keeper, File, Edit, View, Go, Window, Help and follows the active window

### Get Info Panel
- [ ] Separate `WindowRole::Panel` window
- [ ] Narrow/tall proportions (not a right-side inspector)
- [ ] Title: `"<name> Info"` for single item, `"Multiple Items Info"` for multiple
- [ ] No fake editable properties (Labels, Open With, Sharing & Permissions)

## Interaction Tests

### Navigation
- [ ] Double-click folder → same window navigates into it
- [ ] Double-click file → system default application opens it
- [ ] Multi-select two folders → two new Keeper windows
- [ ] Sidebar place selection → navigates browser
- [ ] Nested folder navigation clears misleading sidebar row selection
- [ ] Back/Forward navigation works after view mode changes
- [ ] Home and Enclosing Folder commands work
- [ ] Go to Folder accepts valid paths, rejects non-folders with visible message

### Views
- [ ] Icons ↔ List ↔ Columns switching preserves location and selection
- [ ] View mode segments reflect current mode

### Search
- [ ] Type query → streamed search results without blocking UI
- [ ] Clear field → return to exact same folder/view
- [ ] Reveal a hit → real containing folder with item selected
- [ ] Rename/delete a hit externally → reveal reports it disappeared (no panic)

### File Operations
- [ ] New Folder → creates folder via operation queue
- [ ] Rename → submits through operation queue (not direct fs rename)
- [ ] Copy → `Copy` operation request
- [ ] Cut/Paste → `Move` operation request via clipboard
- [ ] Duplicate → `Duplicate` operation request
- [ ] Trash → `Trash` operation request (no permanent delete)
- [ ] Same-volume move vs cross-volume copy behaves correctly
- [ ] Paste collision handled by conflict sheet
- [ ] Cancel operation works
- [ ] Source window closed while copy runs → operation continues

### Context Menus
- [ ] Right-click item → Open, Reveal, Rename, Copy, Cut, Copy Path, Trash, Duplicate, Get Info
- [ ] Right-click background → New Folder, Paste
- [ ] Context menu, toolbar, and menu enabled states agree

### Menus and Shortcuts
- [ ] Command-, opens Preferences
- [ ] Command-N opens new Finder window
- [ ] Command-I opens Get Info (disabled when nothing selected)
- [ ] Command-O, Command-C, Command-V, Command-X work
- [ ] Command-A selects all
- [ ] Go menu: Back, Forward, Enclosing Folder, Home, Go to Folder…
- [ ] Window menu lists open windows, marks active one
- [ ] Two windows: activate each, menu commands operate on active window

### Get Info Panel
- [ ] One file → `"<name> Info"` panel
- [ ] Multiple files → `"Multiple Items Info"` panel
- [ ] Selection change while panel open → panel updates targets
- [ ] Panel close → no stale references

### Preferences
- [ ] Command-, opens preferences window
- [ ] General pane: default view mode change persists
- [ ] Sidebar pane: contents described
- [ ] Advanced pane: show hidden files toggle persists
- [ ] Last selected pane remembered on reopen
- [ ] Toolbar customization via ToolbarPalette persists

### Restoration
- [ ] Open three windows at different folders/view modes, quit, relaunch → all three restored
- [ ] Delete one saved folder between launches → parent fallback with status message
- [ ] Operations running before quit are not resurrected
- [ ] First launch (no saved windows) → exactly one default window

### Host Integration
- [ ] OS open request for directory → opens in Keeper window
- [ ] OS open request for file → opens in default application
- [ ] Dock click / activation with no windows → opens one window
- [ ] Activation with existing windows → brings existing window forward

### Themes
- [ ] Aqua light theme is usable (target reference)
- [ ] Aqua dark theme is usable (no Finder-specific color constants)
- [ ] Geist fonts render correctly

## What Is NOT Tested (Out of Scope)

- Cover Flow view
- Spotlight smart searches (Today, Yesterday, All Images, All Movies)
- Quick Look
- Network discovery beyond places
- Eject/unmount
- Permanent delete
- Finder labels/tags
- Full Open With / Sharing & Permissions
- Dragging files out to other applications
- Desktop management
- Finder tabs
- Document registry / tiling / workflow

## Sign-off

Reviewer: ____________________  Date: ____________________
All items verified: [ ] Yes  [ ] No (list exceptions: ____________________)
