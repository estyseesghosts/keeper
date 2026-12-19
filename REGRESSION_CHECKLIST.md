# Keeper regression checklist

Run the gates first, then check the rest by hand with a clean profile. Set
`KEEPER_CONFIG_DIR` to an empty folder to get one.

Items marked *(tested)* also have an automated test. Those tests dispatch input
inside GPUI, so they cannot catch faults in operating-system hit testing. Check
toolbar clicks by hand on Windows even though they are tested.

## Gates

```text
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets
cargo tree -e features -i silvestris
```

The feature tree must not include documents, workflow or tiling.

## Window

- [ ] A fresh launch opens the default folder or Home, never the working
  directory *(tested)*
- [ ] No application menu row appears inside the window
- [ ] macOS: the global menu bar follows the active window
- [ ] Title, toolbar, source list, browser and bottom bar match the structure of
  the Finder Home reference in `hig-09`
- [ ] The title, taskbar entry and Window menu show the folder name *(tested)*
- [ ] The empty part of the title row drags the window

## Toolbar and shortcuts

- [ ] Real mouse clicks work on Back, Forward, each view button, Action and the
  search field *(tested, but see above)*
- [ ] Shortcuts still work after switching views *(tested)*
- [ ] `secondary-alt-s`, `secondary-alt-p`, `secondary-alt-t` and `secondary-/`
  toggle the sidebar, path bar, toolbar and status bar *(tested)*
- [ ] `secondary-n` opens a new window *(tested)*
- [ ] `secondary-i` opens Get Info; Get Info is unavailable with no selection
  *(tested)*
- [ ] Undo is shown as unavailable
- [ ] Context menus and the Action menu run their commands *(tested)*

## Sidebar

- [ ] Provider places appear with icons
- [ ] Choosing a place navigates *(tested)*
- [ ] A resized width persists and applies after restoration
- [ ] A folder dragged into Places becomes a favorite *(tested)*
- [ ] Favorites reorder without touching files *(tested)*
- [ ] Files dragged onto a place are copied or moved *(tested)*
- [ ] A folder dragged onto itself is refused with a message *(tested)*

## Search

- [ ] Clearing the field cancels the search *(tested)*
- [ ] Navigating leaves search *(tested)*
- [ ] Revealing a result selects it and empties the field *(tested)*
- [ ] A result that has disappeared shows a message

## File operations

- [ ] Rename, copy and paste, duplicate and New Folder work *(tested)*
- [ ] Trash moves items to the system trash
- [ ] A conflict sheet appears over the window that started the operation
- [ ] A copy into a folder shown in another window updates that window
- [ ] Closing the source window does not stop the operation *(tested)*
- [ ] A failed or partial operation shows a message in the bottom bar

## Get Info

- [ ] One frame only, in its own narrow window
- [ ] It stays open when Keeper is inactive and appears in the Window menu
- [ ] The window list shows `<name> Info` or `Multiple Items Info`
  *(tested for one item)*
- [ ] It stays on its file when the selection changes, another file opens another window, and all close with their owner
  *(tested)*

## Bottom bar

- [ ] Item or selection count and free space are centered
- [ ] The icon size slider is short, at the trailing edge, in icon view only
- [ ] Recoverable errors replace the count until the next successful action

## Preferences and restoration

- [ ] The default view applies to new windows only *(tested)*
- [ ] A restored window keeps its own view and sidebar width *(tested)*
- [ ] Preferences reopens on the last pane *(tested)*
- [ ] Preferences > Sidebar removes a favorite
- [ ] A favorite path that is not valid UTF-8 round-trips through preferences
- [ ] Without `KEEPER_CONFIG_DIR`, state lives in the platform config directory
- [ ] The hidden files checkbox saves *(tested)*
- [ ] A missing saved folder falls back to a containing folder or the default,
  with a message *(fallback choice tested)*

## Known limits

- The title Silvestris draws on the Get Info window is always `Info`.
- On Windows, the toolbar row does not drag the window; the title row does.
- Customize Toolbar is a View-menu command without a shortcut, so the menu
  command is unreachable on Windows; Preferences > General customizes the
  same toolbar.
- Favorites are removed in Preferences > Sidebar, not from the sidebar.
- A folder dragged onto the Places section is added as a favorite, so it cannot
  be moved into one of those places from the sidebar.
- The Action button shows Silvestris's dot-grid glyph, not a gear.
- Cover Flow, smart searches, Quick Look, eject, permanent delete, labels,
  tabs and dragging files to other applications are out of scope.
