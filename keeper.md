# Finder-Like File Manager — Bounded Implementation Plan

## Repair state

The first implementation of this plan was repaired as set out in
`keeper-repair.md`. This document records the original intent, so its
acceptance language is not a statement that every item works.
`REGRESSION_CHECKLIST.md` lists what is covered by tests, what still needs a
manual check and the known limits.

## Baseline and hard scope boundary

This plan is grounded in these exact source revisions:

- **Silvestris:** [`9d07ad287774a89520db95276a56d4de065e95c6`](https://github.com/estyseesghosts/silvestris/commit/9d07ad287774a89520db95276a56d4de065e95c6), the current `main` head when this plan was written.
- **hig-09:** [`08e42df94a60ce97d56c07950ab1e8183903b3aa`](https://github.com/estyseesghosts/hig-09/commit/08e42df94a60ce97d56c07950ab1e8183903b3aa).
- **Rust style guide:** [`e20629c942d3d29ce5301bb417f07da60ff344ca`](https://github.com/estyseesghosts/style-guides/blob/e20629c942d3d29ce5301bb417f07da60ff344ca/rust-style-guide.md).

**Do not modify Silvestris for this project.** If an API is imperfect, constrain the application around the API that exists. Do not add a Silvestris patch, local fork, copied Silvestris control, or application-only extension hidden inside the Silvestris repository.

The target is a **basic Snow Leopard Finder lookalike**, not a complete Finder clone. The first usable release must provide:

- multiple normal file-browser windows;
- a Snow Leopard-style unified window with toolbar, blue source-list sidebar, browser body, and bottom status bar;
- icon, list, and column views through the existing `FileBrowserView`;
- provider-driven places and user favorites;
- Back, Forward, Enclosing Folder, Home, Go to Folder, view selection, Action menu, and toolbar search;
- file activation through the host OS;
- rename, new folder, copy, move, duplicate, trash, clipboard, drag/drop, conflicts, and progress through Silvestris;
- a separate Get Info panel built around `FileInfoView`;
- Finder-shaped menus and keyboard commands, including the otherwise-easy-to-miss **Go** menu;
- persistent app preferences, favorites, toolbar layout, sidebar width, and window/browser restoration;
- no custom recreation of controls Silvestris already provides.

The following are explicitly **out of scope for this pass** because the current tree does not provide the required behavior or because they would turn this into a much larger project:

- Cover Flow;
- Spotlight indexing or Finder's `Search For` smart searches such as Today, Yesterday, All Images, and All Movies;
- Quick Look parity;
- network discovery beyond places returned by `StdFsProvider`;
- eject/unmount;
- permanent delete;
- Finder labels/tags;
- full `Open With` and Sharing & Permissions editing in Get Info;
- dragging files out to other applications;
- desktop management;
- Finder tabs;
- document registry, tiling, workflow, or other unrelated Silvestris packages.

Do not add dead buttons for any excluded feature. A missing control is preferable to a control that looks authentic but cannot behave correctly.

---

## Corrections to the supplied starting assumptions

The supplied direction is coherent, but several details need to be corrected before implementation.

1. [`workbench.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-demo/src/bin/workbench.rs) is the correct integration reference, but its own module comment explicitly says **“It is not a file manager.”** Use its ownership and API wiring, not its UI composition.
2. The workbench demonstrates multiple windows, optional tabs, browser models/views, command registries, search, `FileInfoView`, operations, preferences infrastructure, and restoration. It **does not** contain a Finder source list, does not launch ordinary files in the host OS, does not install a Finder menu structure, and does not persist its settings between launches.
3. The workbench's Get Info presentation is an embedded right-side pane. Snow Leopard Finder uses a separate narrow Get Info window. Use `FileInfoView`, but host it in a `WindowRole::Panel`.
4. The workbench uses one text field as a local filter while typing and changes to recursive search on submit. A Finder toolbar search should instead drive `FileSearchView`; do not present the normal Finder search field as a name-filter box.
5. `BrowserDescriptor` is the right browser-restoration object, but [`BrowserDescriptor::capture`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/descriptor.rs) cannot capture host-owned state by itself. In particular, `sidebar_width` and `toolbar` must be filled in by this application before the descriptor is stored.
6. `MemoryToolbars` is intentionally process-local. It is appropriate in the workbench and tests, but **not** in the finished application. Put `SavedToolbars` in the application's persistent preferences and implement `ToolbarStore` over that data.
7. `StdFsProvider::places()` does not promise the exact historical Finder sidebar on every OS. Windows supplies known folders and drives; Linux supplies the home/XDG folders, filesystem root, and removable mounts; macOS supplies home/common folders, `/Applications`, the system volume, and `/Volumes`. `place_nodes()` deliberately omits empty sections. Do not fabricate Shared or Search For entries merely to fill the screenshot.
8. `StdFsProvider` advertises `eject: false` and `delete_permanently: false`. Do not display an eject control or permanent-delete command.
9. `FileSearch` is a bounded name search, not Spotlight. It has no index and does not implement Finder smart folders.
10. `FileBrowserView` already owns icon, list, and column presentations and synchronizes their selection/navigation state. The supplied instruction not to build three separate browsers is correct and is a hard requirement.
11. The proposed `Shell` use is unnecessary for this first Finder window and its default geometry is explicitly `LOTUS_LEGACY`, not a Finder measurement. Use `Sidebar` directly beside the browser body with a small application-owned `ShellGeometry` only for splitter limits. Do not inherit Lotus's automatic sidebar rail behavior into Finder.
12. Snow Leopard's unified titlebar/toolbar is **not brushed metal**. The HIG-09 window notes explicitly record that 10.5+ uses unified titlebar/toolbar and no brushed-metal window style. Use Silvestris Aqua window chrome without adding a metal texture.
13. The historical Finder toolbar has a fourth Cover Flow view control. Silvestris currently has Icons/List/Columns. Render **three** working view segments; do not fake a fourth segment.
14. Finder's menus include a **Go** menu. The original outline omitted it. `StandardMenus` is useful for the standard application/window/help machinery but does not by itself produce a Finder Go menu or map all `browser.*` command IDs into Finder's desired menu positions. The app must compose its final `MenuModel`s explicitly while still routing actions through the shared `CommandRegistry`/responder chain.
15. Silvestris already has [`host`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/host.rs): platform default-open, reveal, OS open requests, and single-instance routing. Do **not** create a second platform-launch subsystem.
16. A historically complete Finder Preferences window would include **General, Labels, Sidebar, and Advanced**. Labels are outside this bounded file-manager pass. Do not pretend a three-pane preferences window is a complete historical clone; expose only settings the application actually implements.

---

## Application structure

Start with **one application crate**. Do not create a workspace or shared library crates yet. The Rust style guide explicitly says application code should prefer simple, direct solutions and avoid premature generalization.

Use this initial source layout:

```text
finder/
├── Cargo.toml
├── AGENTS.md
└── src/
    ├── main.rs
    ├── app.rs
    ├── finder_window.rs
    ├── browser.rs
    ├── sidebar.rs
    ├── toolbar.rs
    ├── commands.rs
    ├── operations.rs
    ├── search.rs
    ├── info_window.rs
    ├── preferences.rs
    └── persistence.rs
```

Do **not** create empty placeholder modules in advance. Add each file when the task that owns it is implemented. `finder_window.rs` is preferable to a generic `window.rs` because the Rust style guide says leaf modules should be named after their primary user-defined item.

The ownership model should remain:

```text
FinderApp
├── StdFsProvider                  shared
├── OperationQueue                shared
├── OperationPresenter            shared
├── Preferences<FinderPreferences> shared
└── open FinderWindow instances
    └── FinderWindow
        ├── one FinderBrowser
        │   ├── FileBrowserModel
        │   ├── FileBrowserView
        │   └── FileSearchView/search state
        ├── CommandRegistry
        ├── ResponderChain / CommandScope
        ├── SourceList
        ├── toolbar/search field
        └── window-local subscriptions/state
```

The app shares services. Each window owns navigation, selection, view mode, search presentation, sidebar selection, and command routing. Closing a window must **not** cancel the shared operation queue.

---

# Task 1 — Bootstrap the standalone application and freeze the dependency boundary

### Objective

Create the smallest compilable GPUI/Silvestris application crate, pinned to the audited Silvestris revision, with only the Silvestris features this file manager actually needs.

### Silvestris grounding

Use:

- [`crates/silvestris/Cargo.toml`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris/Cargo.toml)
- [`docs/features.md`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/docs/features.md)
- [`crates/silvestris/src/lib.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris/src/lib.rs)

The correct facade feature set for this pass is:

```toml
default-features = false
features = [
    "files",
    "std-fs",
    "preferences",
    "go",
    "source-code-pro",
    "geist-sans",
    "geist-mono",
]
```

`files` already brings `views` and `windows`; `std-fs` adds `StdFsProvider`; `preferences` supplies the preferences infrastructure. Do not enable `documents`, `document-panels`, `workflow`, or `tiling`.

### Rust-style grounding

Follow the project Rust guide's rules to favor simple application code, avoid premature abstraction, avoid glob imports, import type names and use them unqualified, qualify top-level functions with their module name, and format with `rustfmt`.

Create `AGENTS.md` for the new Rust project and include the local style guide plus the Google Rust Style Guide link:

- <https://github.com/estyseesghosts/style-guides/blob/e20629c942d3d29ce5301bb417f07da60ff344ca/rust-style-guide.md>
- <https://google.github.io/styleguide/rust/>

### Instructions

1. Create the single crate and `src/main.rs`.
2. Pin Silvestris to the audited Git revision rather than an unbounded branch reference.
3. Add only direct dependencies the app actually uses. Do not copy dependency lists from `silvestris-demo`.
4. In `main.rs`, start the GPUI application and call `silvestris::init(...)` once.
5. Install Silvestris platform host services with `silvestris::host::install_platform(cx)`. This will later be used for opening ordinary files and receiving host open requests.
6. Open one placeholder document-role window through `window_controller`; render a `WindowFrame`. Do not build browser UI yet.
7. Add a dev/test profile that can enable Silvestris `test-support` without adding it to production features.
8. Verify dependency resolution with `cargo tree -e features -i silvestris`.

### Deliverables

- Compilable standalone crate.
- `AGENTS.md`.
- Silvestris pinned to `9d07ad287774a89520db95276a56d4de065e95c6`.
- Minimal startup that initializes Silvestris and opens one normal `WindowRole::Document` window.
- A recorded `cargo tree -e features -i silvestris` check showing no document, workflow, or tiling packages pulled in by this app.

### Avoidables

- Do not make a workspace.
- Do not fork or vendor Silvestris.
- Do not copy `workbench.rs` wholesale.
- Do not use `silvestris` default features.
- Do not add app-specific code to Silvestris.
- Do not create empty `sidebar.rs`, `toolbar.rs`, etc. just to match the planned tree.

### Regression traps

- A transitive dependency that enables default Silvestris features can silently rebuild the full facade. Check the feature tree.
- Calling `silvestris::init` repeatedly from each window is wrong; initialization is app-level.
- Opening raw GPUI windows without `window_controller` will make restoration/window-menu work harder later.
- A first window using the wrong `WindowRole` will create incorrect resize/titlebar behavior that later UI work may accidentally preserve.

### Acceptance checks

- `cargo fmt --check`
- `cargo check`
- `cargo tree -e features -i silvestris`
- Opening and closing the placeholder window does not panic.

---

# Task 2 — Implement typed persistent application state and shared services

### Objective

Replace the workbench's temporary state with one real `FinderApp` service owner and one versioned preferences document.

### Silvestris grounding

Use the ownership pattern from [`workbench.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-demo/src/bin/workbench.rs), but use the persistent preferences machinery in:

- [`crates/silvestris-runtime/src/prefs.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-runtime/src/prefs.rs)
- [`crates/silvestris-windows/src/toolbar.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/toolbar.rs)
- [`docs/file-browser.md`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/docs/file-browser.md)

The workbench's `Rc<Cell<bool>>` and `MemoryToolbars` are fixture choices. The docs explicitly say its settings are not saved between launches.

### Rust-style grounding

Keep the state model concrete. Do not define a generic settings trait or persistence framework. Use named fields rather than tuple-heavy data. Use enums when a setting has more meaning than a boolean. Handle malformed preferences explicitly instead of `unwrap()`.

### Instructions

1. Add `app.rs` with a single `FinderApp` or `AppServices` type that owns:
   - `Rc<StdFsProvider>`;
   - `Entity<OperationQueue>`;
   - `Entity<OperationPresenter>`;
   - `Entity<Preferences<FinderPreferences>>`;
   - the path used for restoration snapshots.
2. Add `persistence.rs` with a versioned `FinderPreferences` structure. Keep schema version `1` initially.
3. Persist only genuinely app-global data:
   - `favorites: Vec<PathBuf>`;
   - `sidebar` preference: expanded + width;
   - `toolbars: SavedToolbars`;
   - default location for a new window;
   - default browser view mode if this app exposes one;
   - last selected preferences pane;
   - any explicit app-level appearance choice if the app exposes one.
4. Do **not** put current selection, active window folder, current scroll position, or active search query into global preferences. Those are window/browser state and belong in `BrowserDescriptor`/restoration.
5. Implement a small `ToolbarStore` adapter backed by `Preferences<FinderPreferences>`. Do not use `MemoryToolbars` outside tests.
6. On malformed preferences, preserve the in-memory default produced by Silvestris and surface a nonfatal error. Do not overwrite the malformed file.
7. Create one `OperationQueue` and one `OperationPresenter` at app startup. Keep them alive even when all individual browser windows are replaced.
8. Register the queue's completion observation once. Do not install one queue subscription per window.
9. Choose the app's config directory in one function in `persistence.rs`. Do not scatter environment-variable parsing through UI modules.

### Deliverables

- `FinderApp`/shared service owner.
- Versioned `FinderPreferences`.
- Persistent `ToolbarStore`.
- One provider, queue, and presenter shared by all windows.
- Unit tests for default preferences, a round-trip save/load, and malformed-file handling.

### Avoidables

- No global mutable statics.
- No `Rc<Cell<...>>` preference fields.
- No per-window `StdFsProvider`.
- No per-window `OperationQueue`.
- No persistence of opaque `LocationId` handles.
- No persistence of running operations.
- No “settings JSON” written manually beside Silvestris's typed preference store.

### Regression traps

- Persisting `LocationId` would make restoration provider-instance-dependent.
- Persisting both global defaults and live browser state into the same fields creates confusing “last window changed my defaults” behavior.
- Using `MemoryToolbars` will make toolbar customization appear to work until restart.
- Attaching the queue to a window entity can cancel or strand operations when that window closes.

### Acceptance checks

- Change a preference, restart, and confirm it returns.
- Corrupt the preference file manually; the app starts with defaults and does not destroy the corrupt file.
- Open two windows and confirm both share the same operation queue/provider.

---

# Task 3 — Build `FinderBrowser` from the workbench's browser integration

### Objective

Extract the **browser ownership pattern** from `workbench.rs` into a clean window-local `FinderBrowser` without carrying over the workbench's fixture UI.

### Silvestris grounding

Use:

- [`file_browser/mod.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/mod.rs)
- [`file_browser/model.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/model.rs)
- [`file_browser/browser_view.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/browser_view.rs)
- [`file_browser/commands.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/commands.rs)
- the `Workbench::add_page` pattern in [`workbench.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-demo/src/bin/workbench.rs)

`FileBrowserView::set_view` already keeps location, history, sort, and selection intact across Icon/List/Column changes.

### Rust-style grounding

Make `FinderBrowser` a concrete application type. Do not wrap every Silvestris type in a trait. Keep event handling in small named methods rather than one enormous subscription closure. Prefer pattern matching over “check then unwrap.” When matching Silvestris `#[non_exhaustive]` events, include a fallback arm.

### Instructions

1. Add `browser.rs` with a `FinderBrowser` that owns:
   - `Entity<FileBrowserModel>`;
   - `Entity<FileBrowserView>`;
   - any browser-specific subscriptions;
   - temporary search state added later.
2. Construct the model from the shared provider and a `LocationId` obtained through `StdFsProvider::location_for`.
3. Construct `FileBrowserViewOptions` with:
   - multiple selection enabled;
   - drops enabled;
   - rename callback wired to the shared operation path, not direct `std::fs::rename`.
4. Install browser commands with `install_browser_commands`.
5. Supply `BrowserCommandOptions` for Home, open, reveal, mutations, undo, and Go to Folder. If a later task owns an adapter, initially register a narrow placeholder that reports “not implemented” rather than doing something incorrect.
6. Subscribe to `FileBrowserViewEvent` once and route it through named handling code.
7. Keep the model as the one source of truth for location/history/view/sort/filter. Do not mirror those fields in `FinderBrowser`.
8. Implement `capture_descriptor()` by calling `BrowserDescriptor::capture` and later enriching the result with host-owned fields.
9. Implement restoration location validation through `BrowserDescriptor::location`; if the exact folder is missing, use the readable ancestor and show a visible status message.
10. Do not add tabs. One `FinderWindow` owns exactly one `FinderBrowser` in this pass.

### Deliverables

- A reusable window-local `FinderBrowser`.
- Working Icon/List/Column switching through the one view.
- Multiple selection, rename callback, drop events, and browser command installation.
- Browser descriptor capture/apply round trip.

### Avoidables

- No `IconBrowser`, `ListBrowser`, or `ColumnBrowser` application types.
- No separate application history stack.
- No direct filesystem mutation from the view.
- No fake selection synchronization.
- No tabs.

### Regression traps

- Recreating `FileBrowserModel` on every view-mode switch destroys navigation and selection state.
- Capturing display labels instead of provider paths makes restoration ambiguous.
- Directly mutating files during rename bypasses operation reporting, conflict/error behavior, and browser refresh policy.
- Treating `FileBrowserView` as a stateless renderer will lead to duplicate state and subtle jitter.

### Acceptance checks

- Navigate through several folders, switch Icons → List → Columns → Icons, and confirm location and selection remain.
- Back/Forward works after view changes.
- A restored descriptor reopens at the same view/sort/selection when the paths still exist.
- A deleted restored folder falls back to the nearest readable ancestor without crashing.

---

# Task 4 — Compose the first real Finder window and freeze the visual hierarchy

### Objective

Build the Finder-shaped window now, using Silvestris controls exactly as they exist. This task is about composition, not new control design.

### Silvestris grounding

Use:

- [`WindowFrame`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/chrome.rs)
- [`window_controller`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/window_controller.rs)
- [`WindowRole::Document`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/window_role.rs)
- [`Toolbar`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/toolbar.rs)
- [`Sidebar`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/sidebar.rs)
- [`BottomBar`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/bottom_bar.rs)
- [`file_browser::chrome`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/chrome.rs)

Visual reference:

- [Snow Leopard Finder Home](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/images/10-6-Snow-Leopard-Finder-Home.png)
- [HIG-09 Windows](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/03-aqua-interface/windows.md)
- [Toolbar item spec](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/specs/toolbar-item.md)

### Required visual tree

Implement this shape and do not improvise additional panes:

```text
FinderWindow
└── WindowFrame (Document)
    ├── Toolbar
    │   ├── Back / Forward group
    │   ├── Icons / List / Columns segmented control
    │   ├── Action pop-down
    │   ├── flexible space
    │   └── Search field
    └── body
        ├── Sidebar
        │   └── SourceList
        └── browser column
            ├── FileBrowserView OR FileSearchView
            ├── optional PathControl row
            └── BottomBar
                ├── status text
                ├── flexible space
                └── icon-size slider when Icon view is active
```

### Instructions

1. Add `finder_window.rs`.
2. Open windows with `WindowRequest`/`window_controller`, role `Document`.
3. Set the title from the provider's label for the current location. **Do not put the full filesystem path in the title.**
4. Do not add a brushed-metal background. Let the Aqua theme draw the unified frame.
5. Use `Sidebar` directly beside the browser. Do not use `Shell`'s default `LOTUS_LEGACY` behavior.
6. Define one application-side `ShellGeometry` only to bound the sidebar divider. Use conservative estimated values, clearly marked as app estimates, not HIG-mandated dimensions. Set `sidebar_rail` to `0.0` so a hidden Finder sidebar becomes hidden, not a Lotus-style icon rail.
7. Build the toolbar in this exact default order:
   - Back/Forward grouped together;
   - three view segments: Icons, List, Columns;
   - Action pop-down using `file_browser::chrome::action_menu_entries()`;
   - flexible space;
   - Search field at the right.
8. Supply external labels for every toolbar item even though the default visual mode should be **Icon Only** to match the reference more closely.
9. Do not add Up, New Folder, Get Info, Preferences, Stop, or arbitrary app commands to the default toolbar. They remain reachable through menus/contextual commands.
10. Use the existing Silvestris toolbar glyph/artwork system. Do not draw new button bezels or custom selection backgrounds in this app.
11. The bottom status text should come from `file_browser::chrome::status_text`, including selected-item count and free space when available.
12. Use `file_browser::chrome::icon_size_slider`; show it only where it is meaningful for icon view.
13. Keep the path bar default off. When enabled later, use `file_browser::chrome::path_bar`; do not build custom breadcrumbs.
14. At narrow widths, allow ordinary clipping/toolbar overflow behavior supplied by Silvestris. Do not add a new responsive layout algorithm.

### HIG-09 constraints

- One blue primary source list per main window.
- Toolbar controls are window-scoped frequent actions.
- Every toolbar item has a descriptive external label.
- Do not vertically stretch controls.
- Do not mix text and image segments inside one segmented control.
- Preserve visible focus and keyboard activation.
- The 10.5+ window is unified Aqua, not brushed metal.

### Deliverables

- One visually recognizable Finder-like window.
- Correct toolbar ordering.
- Correct body/sidebar/browser/bottom-bar hierarchy.
- Working resize behavior.
- Dynamic folder title.
- No app-painted Aqua chrome.

### Avoidables

- No custom gradients, shadows, titlebars, toolbar bezels, source-list backgrounds, scrollbars, or focus rings.
- No fourth Cover Flow button.
- No decorative buttons with no handler.
- No permanent toolbar labels visible merely because they are easier to implement.
- No `Shell` inspector or rail.

### Regression traps

- Copying the workbench's generic top controls will produce a demo, not Finder.
- Using `ToolbarDisplayMode` default (`IconAndLabel`) without overriding it produces the wrong default shape.
- Hardcoding a full path into the title contradicts Finder/HIG title behavior.
- Making sidebar width a fixed layout constant instead of a user preference will make the UI feel wrong immediately.
- Adding “helpful” toolbar actions changes the visual hierarchy and defeats the reference.

### Acceptance checks

Compare directly against `10-6-Snow-Leopard-Finder-Home.png` at the structural level: toolbar groups, source-list placement, white browser body, title treatment, bottom status area. Pixel identity is not required; hierarchy and control type are.

---

# Task 5 — Build the provider-driven Finder source list and favorites model

### Objective

Populate the left sidebar from actual filesystem places and persisted favorites without inventing unsupported Finder content.

### Silvestris grounding

Use:

- [`file_browser/places.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/places.rs)
- [`FileProvider::places`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/provider.rs)
- [`StdFsProvider`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/std_fs/mod.rs)
- [`SourceList`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-views/src/source_list.rs)
- [HIG-09 Source List spec](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/specs/source-list.md)

`place_nodes()` already groups in **Devices, Shared, Places, Search For** order and omits empty groups. `Favorites` owns user order but intentionally does not persist anything.

### Rust-style grounding

Keep path identity separate from display labels. Do not stringify a path and later parse it back. Use one small structure mapping source-list row IDs to `LocationId`/place data. Avoid clever iterator chains when direct loops make duplicate handling and ordering easier to understand.

### Instructions

1. Add `sidebar.rs` with a `FinderSidebar` that owns:
   - the `SourceList` entity;
   - the latest provider places;
   - `Favorites`;
   - a row-ID-to-place/location mapping if needed.
2. Call `provider.places(cx)` asynchronously. Do not run platform directory/volume discovery on the UI thread yourself.
3. Load favorite **host paths** from preferences. For each readable favorite:
   - convert with `provider.location_for`;
   - get display label with `provider.label`;
   - get icon role with `provider.location_icon`;
   - create a `FilePlace` in `PlaceSection::Places`;
   - add through `Favorites` to preserve de-duplication/order.
4. Merge provider places and favorite places carefully. Do not duplicate a provider place already represented by the same `LocationId`.
5. Pass the merged set through `place_nodes()`. Do not hand-build section nodes unless a later app-specific section genuinely requires it.
6. Use `SourceListStyle::Primary`.
7. On `SourceListEvent::Selected(id)`, resolve that row back to its `LocationId` and call the active browser model's `navigate`.
8. Keep source-list selection synchronized with navigation:
   - if the current browser location exactly matches a displayed place, select that place;
   - if the browser is inside an arbitrary subfolder that has no exact sidebar row, clear the sidebar selection rather than falsely selecting a parent.
9. Enable favorite row drag/reorder only for favorite rows. A Devices row must never be reorderable into Places.
10. For drops from browser items into the sidebar:
    - dropping a folder into the Places/favorites area adds a favorite;
    - dropping files onto an actual place uses Silvestris `plan_drop` and submits the resulting file operation;
    - do not interpret a favorite reorder as a filesystem move.
11. Persist favorites as resolved host `PathBuf`s after add/remove/reorder.
12. If a saved favorite no longer resolves, omit it and leave the saved path intact only if you want it to return when the volume returns; choose one policy and test it. For this first pass, preserve the path but do not show a broken row.

### HIG-09 constraints

- One primary blue source list.
- At most two hierarchy levels.
- Section titles are appropriate.
- Selection is navigation, not mutation.
- Source-list contents should be customizable.
- The splitter is user-resizable.
- Up/Down changes rows; Left/Right handles disclosure; focus remains visible.

### Deliverables

- Devices/Places/etc. exactly as returned by the provider.
- Persistent ordered favorites.
- Sidebar selection/navigation synchronization.
- Favorite add/remove/reorder.
- File drop onto a real place routed to Silvestris operations.

### Avoidables

- Do not hard-code Windows drive letters, Linux mount paths, `/Volumes`, or home subfolders in the UI layer.
- Do not create fake Shared hosts.
- Do not create Today/Yesterday/All Images smart-search rows.
- Do not show eject buttons; provider capability is false.
- Do not turn source-list labels back into filesystem paths.

### Regression traps

- Using row labels as identity breaks duplicate names and localization.
- Selecting a parent favorite while browsing a child folder misrepresents current location.
- Letting all rows be draggable can reorder Devices/Shared sections into nonsense.
- Treating a reorder drop as a file move can move actual user data.
- Rebuilding the entire source list on every browser selection change can reset scroll/focus.

### Acceptance checks

- Windows/Linux/macOS place sets differ naturally without app conditionals.
- Empty Shared/Search For sections do not appear.
- Favorite order survives restart.
- Sidebar keyboard navigation works without a mouse.
- Navigating to a nested folder clears any misleading exact-row selection.

---

# Task 6 — Complete navigation, activation, Go to Folder, host opening, and reveal behavior

### Objective

Make navigation behave like a file manager rather than the workbench fixture, using the host and browser APIs Silvestris already supplies.

### Silvestris grounding

Use:

- [`BrowserCommandOptions`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/commands.rs)
- [`LocationEntry`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/location_entry.rs)
- [`StdFsProvider::resolve_location_input`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/std_fs/mod.rs)
- [`host`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/host.rs)

Silvestris explicitly leaves Open/Reveal behavior to the host. The workbench intentionally refuses to launch ordinary files; the real app must supply that policy.

### Instructions

1. Implement browser activation policy in one named function, not scattered event handlers.
2. For a **single selected folder**, Open/activation should navigate the current window into that folder.
3. For a **single selected ordinary file**, call `silvestris::host::open_with(path, None, cx)`.
4. For multiple selected items:
   - ordinary files: open each through host default handling;
   - folders: open each folder in a new Finder window, rather than repeatedly replacing the current window;
   - mixed selection: apply those rules per item.
5. Surface host-open failures to the user. Do not only log them.
6. Implement Reveal using the target's parent: navigate to its enclosing folder and select the item. Do not call the OS's Finder/Explorer reveal command for an item that this app can reveal itself.
7. Reserve `host::reveal` for external requests where the app cannot internally represent the target.
8. Implement Home with the provider's home location.
9. Implement Enclosing Folder using the browser's ancestor command; do not derive a parent by splitting display text.
10. Implement Go to Folder with `LocationEntry` and the provider's typed-location/completion APIs. Do not write a second parser.
11. Wire the existing browser command shortcuts. Do not register conflicting app shortcuts for the same actions.
12. Register `host::set_open_handler` so operating-system requests to open/reveal filesystem paths can create or activate Finder windows sensibly.
13. If using Silvestris single-instance support, keep it in `main.rs`/app startup and route forwarded paths through the same open handler. Do not invent a second IPC channel.

### Deliverables

- Folder activation.
- Default-application file opening.
- Multiple-selection activation policy.
- internal Reveal.
- Home/Enclosing Folder.
- Go to Folder with completion.
- OS file-open request handling.

### Avoidables

- No `std::process::Command` launcher in this app.
- No `platform.rs` whose only job is to duplicate `silvestris::host`.
- No display-string path parsing.
- No silent host errors.
- No “Open always makes a new window” behavior copied from the workbench.
  The opt-in, default-off Finder preference “Always open folders in a new
  window” is an explicit exception: it changes folder activation only, never
  file opening.

### Regression traps

- Opening a directory through the OS default handler can bounce the user into Explorer/Finder instead of this app.
- Calling `host::reveal` for every Reveal command will open a second file manager.
- Multiple selected folders cannot all replace the same current window; define the policy explicitly as above.
- A typed-location dialog that bypasses `FileProvider` will break Windows drive/UNC semantics and non-Unicode location identity.

### Acceptance checks

- Double-activate folder → same window navigates.
- Double-activate file → system default app opens.
- Multi-select two folders → two new Finder windows.
- Go to Folder accepts valid native paths and rejects non-folders with a visible message.
- Reveal returns to the parent and selects the item.

---

# Task 7 — Implement Finder-style toolbar search without confusing it with filtering

### Objective

Use the toolbar search field as a real file search surface backed by `FileSearchView`. Do not inherit the workbench's “filter while typing, search after Return” behavior.

### Silvestris grounding

Use:

- [`file_browser/search.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/search.rs)
- [`file_browser/search_view.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/search_view.rs)
- search guidance in [`docs/file-browser.md`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/docs/file-browser.md)

Current behavior is bounded: name matching, no index, no followed links, up to 10,000 hits. The search implementation already debounces work.

### Instructions

1. Add `search.rs` only now, with a small `FinderSearch` state owner if the logic no longer fits cleanly in `FinderBrowser`.
2. Create one toolbar `TextField` and one `FileSearchView` per Finder window/browser.
3. The search field placeholder should communicate search, not filter.
4. When the query becomes nonempty:
   - resolve the current browser location to a host path;
   - call `FileSearchView::set_query`;
   - switch the workspace from `FileBrowserView` to `FileSearchView`.
5. When the query is cleared:
   - stop presenting search results;
   - restore the existing browser view without recreating its model or losing its state.
6. Let `FileSearchView` own its scope controls. Do not create a second scope bar.
7. On `FileSearchViewEvent::Reveal(hit)`:
   - navigate the normal browser to `hit.parent`;
   - select `hit.path`;
   - clear/exit search so the user sees the revealed file in its real folder.
8. Handle `Missing` results visibly because files may disappear between search and reveal.
9. Do not advertise “This Mac,” Spotlight, metadata queries, content indexing, date smart folders, image/movie/document categories, or saved searches unless the backend actually gains those capabilities in a future project.
10. Do not feed the toolbar query into `FileBrowserModel::set_name_filter`. That API can remain useful for future internal filter surfaces, but it is not this Finder toolbar search.

### HIG-09 grounding

Use the search/scope-bar guidance in [Windows](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/03-aqua-interface/windows.md): toolbar/scope filtering belongs in the window chrome and should not become an unrelated left-side source-list hierarchy.

### Deliverables

- Live toolbar name search.
- Existing `FileSearchView` scope/result/status UI.
- Result reveal into the normal browser.
- Correct cancel/clear behavior.

### Avoidables

- No homegrown recursive walker.
- No local name-filter semantics masquerading as Finder search.
- No fake Spotlight branding.
- No Search For sidebar entries based on unsupported metadata.

### Regression traps

- Recreating the browser when search starts loses navigation/selection.
- Leaving the search result table visible after navigation creates two competing notions of current folder.
- Starting one independent search task per keystroke outside `FileSearch` defeats its cancellation/debounce design.
- Persisting a live search task in restoration is wrong; restore the folder/browser, not an in-flight search.

### Acceptance checks

- Type a query and see streamed results without blocking UI.
- Clear the field and return to the exact same folder/view.
- Reveal a hit and see the real containing folder with the item selected.
- Rename/delete a hit externally and ensure reveal reports that it disappeared rather than panicking.

---

# Task 8 — Wire file operations, clipboard, drag/drop, context menus, progress, and failures

### Objective

Turn the browser into a usable file manager by connecting the already-implemented operation stack. This task must not create a second file-operation engine.

### Silvestris grounding

Use:

- [`operations/types.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/operations/types.rs)
- [`operations/queue.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/operations/queue.rs)
- [`operations/presentation.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/operations/presentation.rs)
- [`file_browser/transfer.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/transfer.rs)
- operation/clipboard guidance in [`docs/file-browser.md`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/docs/file-browser.md)

`OperationPresenter` already owns the file-operations progress window and conflict sheets.

### Instructions

1. Add `operations.rs` with one thin `OperationCoordinator`; it should coordinate Silvestris objects, not reimplement them.
2. All mutations must become `OperationRequest` values and go to the shared queue.
3. For each submitted request, associate the operation with its originating Finder window using `OperationPresenter::set_owner` so conflicts appear against the correct window.
4. Use the presenter's progress window for long/multi-item copy, move, and duplicate operations. Do not build an inline progress bar in every Finder window.
5. Route:
   - New Folder → `CreateDirectory`;
   - Rename → `Rename`;
   - Copy/drag copy → `Copy`;
   - Cut/drag move → `Move`;
   - Duplicate → `Duplicate`;
   - Move to Trash → `Trash`.
6. Never expose `DeletePermanently` in this pass. The standard provider capability is false.
7. Use the browser's installed clipboard commands and `SystemFileClipboard`; do not create an app-private clipboard format.
8. When paste/cut reports finish, allow Silvestris clipboard state to clear only successfully moved items as documented.
9. For browser drag/drop, accept `FileBrowserViewEvent::Dropped(request)` and submit the request. Do not recompute destination semantics after Silvestris already planned the drop.
10. For source-list file drops, use `plan_drop` against the resolved destination place.
11. Build context menus from the active command registry and current command descriptors. Do not hard-code enabled/disabled state independently.
12. The context menu may include Open, Show in Enclosing Folder, Rename, Move to Trash, Duplicate, Copy, Cut, Paste where contextually valid, Copy Path, Get Info, and New Folder when background context is appropriate.
13. Every contextual command that matters must also be reachable by menu/keyboard/toolbar where HIG conventions require it. Context menus are not the sole path.
14. Surface operation completion failures/partial failures. Conflict sheets are already handled by `OperationPresenter`; do not add a second conflict dialog.
15. Let provider watches refresh affected folders. Do not add an app timer that rescans the directory after every operation.

### Rust-style grounding

Use exhaustive named request construction. Keep the coordinator small. Do not introduce a generic “filesystem action” trait over `OperationRequest`. Return `Result` from app-level submission helpers where setup itself can fail. Do not `unwrap` resolved paths.

### Deliverables

- New folder, rename, copy, cut/move, paste, duplicate, trash.
- Browser and source-list drag/drop.
- Context menu with command-derived state.
- Shared progress window.
- Conflict sheets.
- Visible operation errors.

### Avoidables

- No direct `std::fs::copy`, `rename`, `remove_file`, or trash implementation.
- No custom conflict resolver.
- No duplicate polling/watch loop.
- No permanent delete.
- No outgoing cross-application drag claim; GPUI currently does not provide it.

### Regression traps

- Closing the source window must not cancel a queued operation.
- Moving a folder into itself must remain rejected by Silvestris; do not bypass `plan_drop`.
- A context menu whose enabled state is calculated separately from the command registry will drift from keyboard/toolbar state.
- Forcing a full refresh of every window after every operation can create visible jitter and unnecessary I/O.

### Acceptance checks

Exercise same-volume move, cross-volume copy, duplicate beside itself, trash, paste collision, cancel, conflict Keep Both/Replace/Skip, and a source window closed while a copy is still running.

---

# Task 9 — Implement a separate Finder-style Get Info panel using `FileInfoView`

### Objective

Replace the workbench's embedded info pane with a separate panel that resembles Snow Leopard Finder's Get Info shape as closely as the current `FileInfoView` allows.

### Silvestris grounding

Use:

- [`file_browser/info/view.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/info/view.rs)
- [`file_browser/info`](https://github.com/estyseesghosts/silvestris/tree/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/info)
- `WindowRole::Panel` in [`window_role.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/window_role.rs)
- visual reference: [Snow Leopard Finder Get Info](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/images/10-6-Snow-Leopard-Finder-Get-Info.png)

`FileInfoView` already provides bounded details/preview and multi-selection summary. There is no Quick Look parity and no complete editable Finder Get Info model.

### Instructions

1. Add `info_window.rs`.
2. Register an app command `finder.get-info` with the conventional shortcut appropriate to the target command model.
3. When invoked, read `FileBrowserView::targets`.
4. If nothing is selected, disable the command rather than opening an empty panel.
5. Open or activate one `WindowRole::Panel` associated with the originating Finder window.
6. Put a `FileInfoView` in a `WindowFrame`. Set its targets from the current selection.
7. Title a single-item panel `"<name> Info"`. For multiple items, use a stable summary title such as `"Multiple Items Info"` instead of manufacturing one filename.
8. Keep the panel narrow/tall rather than turning it into a right inspector column.
9. A Get Info window stays on the item it was opened for; selection changes never alter it. Invoking Get Info on another item opens another window, and on an item that already has one brings that window forward.
10. Use only sections/data `FileInfoView` actually provides. Do not add inert Spotlight Comments, Labels, Open With, Sharing & Permissions, lock controls, or editable extension fields merely to match the screenshot.
11. Let the panel relationship determine activation/deactivation behavior. Do not fake floating with z-index hacks.

### HIG-09 constraints

The reference shows Get Info as a separate, narrow information window with disclosure sections. The app should preserve that overall shape even though the available data/controls are a subset.

### Deliverables

- Reusable Get Info panel.
- Single- and multi-selection behavior.
- Selection-following updates.
- Correct panel window role.

### Avoidables

- No embedded right-side inspector in the main Finder window.
- No fake editable properties.
- No Quick Look claim.
- No copied Apple artwork.

### Regression traps

- Creating the info view per render can restart expensive preview work.
- Leaving a stale panel attached to a closed owner window creates bad lifecycle behavior.
- A panel that steals normal browser shortcuts without proper responder scoping can make the main window appear broken.

### Acceptance checks

- One file, one folder, multiple files, unsupported preview, damaged preview, and owner-window close.
- Compare the window's general proportions/disclosure-section feel against the HIG-09 Get Info capture.

---

# Task 10 — Build Finder-shaped menus and make command routing authoritative

### Objective

Expose the existing browser/application commands through a coherent Finder-style menu structure. Do not duplicate command logic in menu callbacks.

### Silvestris grounding

Use:

- [`standard_menus.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/standard_menus.rs)
- [`menu.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-controls/src/menu.rs)
- [`command.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-runtime/src/command.rs)
- [`responder.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-runtime/src/responder.rs)
- [HIG-09 Menus](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/03-aqua-interface/menus.md)
- [Finder menu reference](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/images/10-6-Snow-Leopard-Finder-Menu.png)

`StandardMenus` supplies standard descriptors/window-list behavior, while `MenuBar` and `menu::native_menus` can project arbitrary `MenuModel`s. The Finder-specific menu structure therefore belongs in the app, but command execution still belongs in the registry/responder chain.

### Instructions

1. Add `commands.rs` and define only app-specific command IDs there: new Finder window, Get Info, preferences, toolbar/sidebar/path-bar toggles, etc.
2. Keep Silvestris browser commands under their existing `browser.*` IDs. Do not duplicate `browser.back` as `finder.back`.
3. Install `StandardMenus` descriptors/handlers for standard application/window behavior where they apply, including Window menu tracking and About metadata.
4. Compose the final menu models explicitly so their order is:
   - application menu;
   - File;
   - Edit;
   - View;
   - **Go**;
   - Window;
   - Help.
5. Do not add Format; Finder does not need a document-format menu.
6. Minimum File menu for this pass:
   - New Finder Window;
   - New Folder;
   - Close Window;
   - Get Info;
   - duplicate/trash commands where the active selection makes sense.
7. Minimum Edit menu:
   - Undo where supported;
   - Cut;
   - Copy;
   - Paste;
   - Select All.
8. Minimum View menu:
   - as Icons;
   - as List;
   - as Columns;
   - Show/Hide Sidebar;
   - Show/Hide Path Bar;
   - Customize Toolbar if Task 11 enables it;
   - Show Hidden Files may live here if kept as an advanced app feature.
9. Minimum Go menu:
   - Back;
   - Forward;
   - Enclosing Folder;
   - Home;
   - Go to Folder… .
10. Window menu should retain the Silvestris-managed Minimize/Zoom/Bring All to Front/window list. Do not enable tab menu commands.
11. Help should remain minimal.
12. Build menu entries from `CommandId`s and command descriptors. Do not write a second “enabled if selection_count > 0” tree for menus.
13. On Windows/Linux, use the Silvestris in-window `MenuBar`. On macOS, project the same models to native menus through `menu::native_menus`. Keep one model, two presentations.
14. Route command activation through the responder chain/active browser scope so shortcuts act on the active Finder window, not whichever window registered last.
15. Update menu models when command state or Window-menu records change, rather than reconstructing arbitrary menu UI in render loops.
16. Audit ellipses: commands that require further input, such as Go to Folder… and Preferences… where appropriate, should use the Unicode ellipsis `…`.

### Rust-style grounding

Command IDs should be constants, not duplicated strings. Keep menu construction in small functions by menu. Do not use giant nested closures for behavior; menu models describe commands, while handlers live with command registration.

### Deliverables

- Finder-shaped menu order including Go.
- One command source of truth.
- Correct keyboard shortcuts and enabled/checked state.
- Native/in-window menu projection from the same models.

### Avoidables

- No menu callbacks that directly mutate browser state outside the command registry.
- No tab commands.
- No File/Open document semantics that make sense for a text editor but not a file manager.
- No contextual-menu-only essential actions.
- No three-dot `...` in labels; use `…`.

### Regression traps

- Blindly using `StandardMenus::models()` as the final menu bar omits Finder's Go menu and will not position all `browser.*` commands correctly.
- Registering standard Edit aliases and browser Edit commands independently can create duplicate shortcuts.
- A global registry not scoped to the active browser can send commands to the wrong window.
- Rebuilding command descriptors in each menu causes checked/enabled states to disagree with toolbar/context menus.

### Acceptance checks

- Open two Finder windows; activate each; menu commands operate on the active one.
- Keyboard Back/Forward/View mode/Get Info/Go to Folder work.
- Window menu lists both windows and marks the active one.
- Context menu, toolbar, and menu enabled states agree.

---

# Task 11 — Add only the preferences and toolbar/sidebar customization this bounded app can honestly support

### Objective

Use Silvestris preferences infrastructure for the small set of persistent behaviors the app actually implements. Do not create a cosmetic Finder Preferences clone full of nonfunctional controls.

### Silvestris grounding

Use:

- [`PreferencesHost`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-preferences/src/host.rs)
- [`PreferencesWindow`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-preferences/src/window.rs)
- [`docs/preferences.md`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/docs/preferences.md)
- [`ToolbarPalette`/`ToolbarStore`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/toolbar.rs)
- HIG-09 preferences/window guidance in [Windows](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/03-aqua-interface/windows.md)

### Scope

Do not claim historical completeness. Implement these app-relevant panes only:

- **General** — new Finder windows open at: Home or another selected favorite/place; default view mode if desired.
- **Sidebar** — show/hide user-configurable favorite/place entries that this app can actually represent.
- **Advanced** — only real advanced behavior already supported, for example default hidden-file visibility if you choose to make that a global default.

Do not add a Labels pane in this pass because label/tag metadata is not implemented. Document this as a deliberate scope omission, not an oversight.

### Instructions

1. Add `preferences.rs`.
2. Open one reusable Preferences window through `PreferencesWindowSlot`.
3. Declare stable pane IDs. Labels displayed to the user are not persistence keys.
4. Bind controls directly to `FinderPreferences`. Changes should write through immediately as Silvestris expects.
5. Remember the last selected preferences pane.
6. For Sidebar preferences, do not create a second independent list of places. Bind to the same favorite/place visibility data used by `FinderSidebar`.
7. Add toolbar customization with `ToolbarPalette` only after the default toolbar is correct.
8. Store toolbar layouts in `FinderPreferences.toolbars` through the `ToolbarStore` adapter from Task 2.
9. Keep Back/Forward, the view selector, Action menu, and Search as the default set. Decide which are required versus optional deliberately; required controls must not disappear from the palette.
10. Make the default toolbar `IconOnly`, but support Silvestris's Icon & Label and Text Only modes if toolbar customization exposes them.
11. Restore-default toolbar must clear only the Finder toolbar's saved layout key, not all app preferences.
12. Sidebar width/visibility changes must persist immediately and update all windows that are intended to share the global preference. If window-specific sidebar widths are desired, do **not** also store one global width; for this bounded pass, use the global value as default and let each restored `BrowserDescriptor.sidebar_width` override it for that restored window.

### HIG-09 constraints

- Preferences are modeless and opened by Command-comma.
- Multi-pane Preferences may use a fixed, noncustomizable preferences navigation toolbar.
- Do not repurpose the Finder main toolbar customization rules for the Preferences window's own pane navigation.
- Source-list contents should be user-customizable.

### Deliverables

- Functional General/Sidebar/Advanced preferences.
- Persisted last pane.
- Persisted Finder toolbar customization.
- Persisted sidebar customization.
- Restore Default Toolbar action.

### Avoidables

- No fake Labels pane.
- No inert “warn before emptying Trash,” secure-delete, extension-warning, or search-scope controls unless their behavior is implemented.
- No second preferences storage system.
- No customizable Preferences-window category toolbar.
- No `MemoryToolbars` in production.

### Regression traps

- Storing a default view and restoring a per-window view can conflict; restored state wins for restored windows, global default only applies to new windows.
- Treating global sidebar width and descriptor sidebar width as two always-authoritative values creates feedback loops.
- Updating preference UI without updating open windows makes settings look broken.
- Reusing labels as pane IDs breaks persistence when wording changes.

### Acceptance checks

- Preferences reopen on the last pane.
- New-window defaults affect only newly created windows.
- Toolbar layout/display mode survives restart.
- Restore Default Toolbar returns to the exact Task 4 order.
- Sidebar customization survives restart.

---

# Task 12 — Finish restoration, multi-window lifecycle, host reopening, and state ownership

### Objective

Turn the application from “a Finder-looking window” into a stable multi-window file manager that reopens correctly.

### Silvestris grounding

Use:

- [`BrowserDescriptor`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-files/src/file_browser/descriptor.rs)
- [`restoration`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/restoration.rs)
- [`window_controller`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/window_controller.rs)
- [`host`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-windows/src/host.rs)
- workbench restoration pattern in [`workbench.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris-demo/src/bin/workbench.rs)

### Instructions

1. Give each Finder window a stable `AppWindowId`.
2. After meaningful browser/window changes, capture `BrowserDescriptor`.
3. Before serializing it, explicitly add:
   - current sidebar width;
   - current toolbar layout if this window can differ from the global default.
4. Store it with the window controller's content descriptor.
5. Persist window frames through the existing restoration system. Do not store x/y/width/height a second time in `FinderPreferences`.
6. Register one restoration factory for Finder browser windows.
7. During restore:
   - validate the saved folder with `BrowserDescriptor::location`;
   - Exact → use it;
   - Ancestor → use it and show “saved folder is gone; showing its parent”;
   - Missing → fall back to the configured new-window location/Home and show a status message.
8. Restore browser view/sort/show-hidden/filter/selection/scroll anchor using `BrowserDescriptor::apply`.
9. Restore sidebar width and toolbar state outside `BrowserDescriptor::apply`, because they are host-owned.
10. Do not restore an active search query or in-flight operation.
11. On a normal startup, attempt restoration once. If no windows restore, open exactly one default Finder window. Do not reproduce the workbench's fixture behavior of opening two example windows.
12. On “New Finder Window,” open the configured default location, not a copy of a random active browser unless that is explicitly chosen as a later preference.
13. Route host reopen/activation to an existing window when possible rather than always creating another one.
14. Decide quit-on-last-window behavior deliberately. A Finder-like application may remain an application after its last window closes on macOS, but cross-platform behavior can remain simpler in this bounded pass. Whatever policy is chosen, keep it in app lifecycle code, not inside `FinderWindow`.

### Deliverables

- Multi-window operation.
- Restored folder/view/sort/selection/scroll.
- Restored window frames.
- Restored sidebar width and toolbar state.
- Safe fallback for missing folders.
- Correct first-launch/no-restore behavior.

### Avoidables

- No tab restoration.
- No running-operation serialization.
- No duplicate frame store.
- No two-window fixture startup.
- No opaque provider IDs in JSON.

### Regression traps

- `BrowserDescriptor::capture` does not populate sidebar/toolbar host fields automatically.
- Restoring before the provider can resolve a path can produce a misleading “missing” result.
- Applying global defaults after `BrowserDescriptor::apply` can overwrite restored per-window state.
- Persisting after every render creates excessive disk I/O; persist on actual state changes.

### Acceptance checks

- Open three windows at different folders/view modes, quit, relaunch, and restore all three.
- Delete one saved folder between launches and verify parent fallback.
- Disconnect a volume containing a saved folder and verify safe fallback.
- Operations that were running before quit are **not** resurrected.

---

# Task 13 — Final visual, interaction, performance, and regression pass

### Objective

Do one bounded polish pass against the actual Finder references and the current Silvestris contracts. Do not use this task as permission to add new features.

### Silvestris grounding

Use existing browser tests/docs as expected behavior:

- [`docs/file-browser.md`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/docs/file-browser.md)
- [`tests/file_browser_model.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris/tests/file_browser_model.rs)
- [`tests/file_operations.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris/tests/file_operations.rs)
- [`tests/file_search.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris/tests/file_search.rs)
- [`tests/restoration.rs`](https://github.com/estyseesghosts/silvestris/blob/9d07ad287774a89520db95276a56d4de065e95c6/crates/silvestris/tests/restoration.rs)

HIG references:

- [Finder Home](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/images/10-6-Snow-Leopard-Finder-Home.png)
- [Finder Get Info](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/images/10-6-Snow-Leopard-Finder-Get-Info.png)
- [Source List spec](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/specs/source-list.md)
- [Toolbar spec](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/specs/toolbar-item.md)
- [Accessibility checklist](https://github.com/estyseesghosts/hig-09/blob/08e42df94a60ce97d56c07950ab1e8183903b3aa/notes/accessibility-checklist.md)

### Instructions

1. Perform a structural visual comparison at normal DPI:
   - one unified title/toolbar;
   - blue source list;
   - white browser content;
   - toolbar groups in the correct order;
   - search at the right;
   - bottom status and icon slider;
   - no extra app chrome.
2. Do not chase exact HIG pixel values where the HIG itself says values are unspecified. If you tune sidebar width or window size from a screenshot, document it as a measured/estimated application value.
3. Test Aqua light first because the target reference is Snow Leopard. Then verify Aqua dark/Geist do not become unusable; do not add Finder-specific color constants that bypass themes.
4. Perform keyboard-only journeys:
   - focus source list;
   - Up/Down navigation;
   - toolbar focus/Space activation;
   - view-mode shortcuts;
   - Go to Folder;
   - rename and Escape cancel;
   - context/menu commands;
   - search field and result reveal.
5. Confirm focus rings remain visible. Do not paint a second focus effect.
6. Test inactive-window selection appearance by opening two Finder windows and switching activation.
7. Test long folders. `StdFsProvider` already handles listing, metadata enrichment, watches, and bounded provider identity. Do not eagerly clone or resort full directory listings in app code.
8. Confirm the app has not added its own filesystem polling. The standard provider watches one current location per browser and polls on its background executor.
9. Test operation progress while rapidly navigating away from the source/destination.
10. Test search while external files appear/disappear.
11. Audit all UI-thread code for direct recursive I/O or expensive directory scanning added by this app.
12. Run style/lint/test gates.
13. Stop. Do not use this pass to add Cover Flow, smart folders, tabs, Quick Look, eject, labels, permissions editing, or a desktop.

### Rust-style acceptance gate

At minimum:

```text
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets
cargo tree -e features -i silvestris
```

Review app source specifically for:

- no glob imports;
- no casual `unwrap()`;
- no unnecessary `Rc`/`Arc` layers beyond GPUI/Silvestris ownership requirements;
- named modules/types;
- no prematurely generic application APIs;
- top-level free functions qualified by module;
- `#[non_exhaustive]` matches have fallback arms;
- error messages provide user/action context.

### Deliverables

- Passing build/test/style gate.
- A short manual regression checklist committed with the app.
- Screenshots of the final main window and Get Info window beside the two HIG-09 references for review.
- No known dead controls.
- No known duplicated Silvestris functionality.

### Avoidables

- No last-minute redesign.
- No custom Aqua constants to “fix” theme differences.
- No framework patch.
- No feature expansion.

### Regression traps

- Visual polish often introduces local fixed sizes that break resizing.
- “Optimizing” by caching provider data in app state can recreate stale duplicate models.
- Adding per-render sorting/filtering around `FileBrowserModel` can create the same large-folder hot paths Silvestris is designed to avoid.
- Adding a periodic refresh because one edge case looked stale defeats the provider watch contract and raises idle CPU usage.

---

## Definition of done for this pass

The pass is complete when a fresh install can open a Finder-like window, navigate real files through a provider-driven source list, switch among Icon/List/Column views, open files in their default applications, use Finder-shaped menus and shortcuts, search by name, perform ordinary file operations with progress/conflict handling, inspect selection in a separate Get Info panel, customize/persist the limited supported preferences, and reopen its windows after restart.

The result is **not** complete Finder parity. The correct stopping point is a coherent, usable basic file manager whose visible structure resembles Snow Leopard Finder and whose behavior is almost entirely composed from the current Silvestris public APIs. Any missing capability that requires changing Silvestris belongs to a later project, not this implementation pass.
