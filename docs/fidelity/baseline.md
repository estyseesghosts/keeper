# Fidelity baseline

The Task 1 baseline for `keeper-silvestris-aqua-fidelity-plan.md`, taken
2026-11-30. Captures stay outside the repository; this file records hashes,
positions and values only.

## Environment

*   Keeper before the repin: `4116d06`, Silvestris `9d07ad2`.
*   Keeper after the repin: `ae0f6ef`, Silvestris `14240ca`.
*   GPUI `6b720973027999bae402df23d469026f4cced988`, Rust 1.98.1
    (`x86_64-pc-windows-gnu`), Windows 11 build 26300.
*   Silvestris features: `files`, `std-fs`, `preferences`, `go`,
    `source-code-pro`, `geist-sans`, `geist-mono`. No `documents`, `workflow` or
    `tiling`.
*   Appearance: default preference (Aqua Light), Go font.
*   Display scale 175%. The window is 1439×912 device pixels, about 822×521
    logical. No 100% capture was possible on this display.
*   References: HIG-09 `08e42df`; style guides `e20629c`.

## Reproduce

```powershell
pwsh -NoProfile -File tools/fidelity/New-Fixture.ps1 -Path <new folder>
pwsh -NoProfile -File tools/fidelity/Save-KeeperCapture.ps1 -Executable target/debug/keeper.exe -Fixture <folder> -OutDirectory <folder> -CaptureScript <silvestris>/tools/capture/capture-window.ps1
```

The fixture's image and document files hold placeholder text, so they have no
real thumbnails. Its non-writable case is a read-only file, not a folder ACL.
The first captures were taken before the fixture fixed folder dates.

## Capture hashes (SHA-256)

| Capture | `9d07ad2` | `14240ca` |
|---|---|---|
| `icons-active.png` | `fa344a1da45ff84c2fabcc997b08b6addb05389171b497911f4773b78c8ed228` | `fa97f7f2d5ee5872779abc2a9111888b0c90160d887e12619cd9d0b2fdb467d9` |
| `icons-inactive.png` | `503c8382bb7767bfe8af80d40e8799ed147cd5fd1244bd4278d3b1f9182b0908` | `504cbc3f0e4a8fe676f1294dc2092f3cdfc487910b6b154313d5f6b92c66bee7` |
| `list-active.png` | `80e6f9e2354b06da7dddc963a873b0715d309d01662153de21bd3e902e0cc13e` | `4aec24b65f144067b2d00ea90989c729521e7023e699d708475d10ff94cbabd7` |
| `columns-active.png` | `d04a26b00593c1faa4646ebd4956dca529bf7e4f76335cdd4adf75b616472282` | `9515228bb507a2903bf759c80418860eea21b1f3362213c558fe77f433889662` |

## Migration delta

*   Source: `TableDrag::ids` is now a method that resolves the selection at drop
    time. `src/sidebar.rs` calls it, and the tests build `TableDrag::single`.
*   Pixels: each pair differs in 187 pixels, all inside the status text, where
    free space changed from 141 GB to 140 GB. No visual change from the repin.
*   Gates after the repin: format, clippy and 29 tests pass, the same count as
    before.
*   Not run: the Silvestris test suite at `14240ca`, and a manual check of
    scroll anchoring.

## Ledger

Reference: `10-6-Snow-Leopard-Finder-Home.png`, SHA-256
`b29c5f91ab6deb5682e7f98e5d96813dcebd77f46aabcf69da3c981b8c7cb162`, window
origin (40, 25). Sample coordinates and values are the entries named in
Silvestris `reference/measurements.json`. Keeper values come from the
`14240ca` captures; device pixels are divided by 1.75.

**Basis** is *sampled* when both sides were read from pixels, and *estimated*
when either side was judged by eye (allow ±3 px).

| Region | Reference | Keeper | Basis | Verdict |
|---|---|---|---|---|
| Title and toolbar gradient (`chrome.unified.active`) | `#e2e2e2` to `#a8a8a8` | `#e2e2e2` to `#a8a8a8` (x=500) | sampled | match |
| Frame separator | `#515151`, row 53 | `#515151`, device rows 92–93 | sampled | match |
| Bottom bar gradient (`bottombar.column`) | `#cbcbcb` to `#a7a7a7` | `#cbcbcb` to `#a7a7a7` (x=300) | sampled | match |
| Bottom bar height with separator | 24 px | 58 device px, about 33 | sampled | too tall |
| Sidebar fill (`sidebar.background`) | `#dee4ea` | `#dee4ea` | sampled | match |
| Sidebar row pitch (`sidebar.row_pitch`) | 20 px | about 20 | estimated | match |
| List row pitch | about 19 px | about 19 | estimated | match |
| Back/Forward width | about 53 px | about 41 | estimated | narrow |
| View segment width | about 28 px | about 21 | estimated | narrow |
| Toolbar leading inset | about 8 px | about 2 | estimated | tight |
| Search field width | about 249 px | about 106 | estimated | narrow |
| Icon column pitch | about 134 px | about 172 | estimated | wide |
| Icon row pitch | about 112 px | about 109 | estimated | close |

The icon-view rows use
`vm-screenshots/sl-archive/finder/finder--view-icon--documents--crop.png` in
HIG-09, whose icon size may differ from Keeper's default.

The HIG-09 icon Documents crop above (SHA-256
`ab91ce764ef495fc9e2a5cd4d8877976d156e32f90721fdfffcf6cdb04ccf58d`)
places the status hairline at y=558 and the bottom edge at y=581 (inclusive).
The window spans x=20–919. Dark status text pixels span approximately
x=379–561 and y=565–575, centered over the whole window. The slider track spans
x=818–895 at y=570, leaving 24 px to the right window edge. The crop has the
path bar hidden.

## Discrepancy checklist

*   [x] Action shows a grid of squares, not a gear (Task 6). Redrawn in
    Silvestris `f598ef3`; not yet recaptured.
*   [x] Navigation, view and search controls are narrow and crowd the left edge
    (Task 7). Keeper `61c5d47` sets 27 px per navigation segment, 28 px per view
    segment, a 227 px search field, and an 8 px inset at both toolbar edges.
    These settings use the HIG-09 `vm-screenshots/finder.png` and Finder Home
    captures. The table above records the original baseline estimates.
*   [x] The Action gear lacks the downward indicator specified by HIG-09
    `03-aqua-interface/controls.md`, p. 293 (Tasks 6 and 7). Keeper adopts
    Silvestris `af4cc51`, which uses a 41 px control width from
    a Finder capture. Arrow size and spacing are estimates documented in
    Silvestris `docs/exceptions.md`. The user confirmed the arrow is visible
    in Keeper.
*   [ ] The title has no folder proxy icon (Task 8, needs a decision).
*   [ ] The sidebar's drive and place artwork differs from Finder's (Task 10).
*   [ ] Icon columns are widely spaced (Task 11).
*   [x] The baseline list view hid Size and Kind (Task 11). Keeper now shows
    both by default, matching the order in the HIG-09 Documents list capture
    (`vm-screenshots/sl-archive/finder/finder--view-list--documents--crop.png`).
    At 100%, the crop (SHA-256
    `1564567e1cebd5549e4ba5f23b9d7c635fe688924d21fc8e77232a14a1a3ae07`)
    places the header dividers at x=212, 512, 693, 790 and 905 (sampled at y=75).
    Keeper uses the measured widths of 300, 181, 97 and 115 px as defaults,
    with Kind filling the remaining viewport. Explicit saved column settings
    still take precedence. Narrow-width behavior and native visual comparison
    remain open.
*   [x] List view opened with no sorted column, while the HIG-09 `finder.png` shows
    the Name header sorted (blue gradient, triangle). Keeper now opens sorted by
    Name ascending. Capture `sort-header/list-active.png` (private, not
    committed) matches the reference header treatment (Task 11).
*   [ ] Columns view with a folder selected is not captured, so further columns
    and dividers are unchecked (Task 11).
*   [ ] The baseline bottom bar was too tall and its text too large (Task 13).
    Keeper `9d745ec` adopted the measured 24 px band. Silvestris `3ce0be8`
    supplies the centered layout and uses the theme's status text role (11 px
    in Aqua). The full value is available as a help tag and accessibility
    label. Headless layout checks cover centering, truncation, and the
    trailing control at narrow widths. Silvestris `9b38f6c` reserves 23 px
    at the trailing edge in Aqua, including the resize grip's hit region.
    Silvestris `b8c5b45` enables keyboard focus and activation of the path
    crumbs. Visual comparison of the text baseline, path divider, and active
    and inactive states remains open.
*   [ ] Inactive appearance is unverified: the inactive capture's traffic lights
    match the active ones, so either the window kept activation or the inactive
    state is not drawn (Task 8).

## Get Info and panels (Task 14, Task 12)

*   [ ] Get Info compared against the three HIG-09 `vm-screenshots/get-info`
    captures. Before: bare General list, bold `▾` text headers, redundant Name
    row, no header, 320 px window. Silvestris `c923ac7` adds the icon/name/
    size/modified header, gray disclosure triangles with `Title:` headings,
    hairline-separated sections, right-aligned labels, Where, exact byte
    count and a collapsed Sharing & Permissions section. Keeper `980eb60`
    opens it 266 px wide (measured); the 340 px height is estimated. Omitted
    because nothing backs them: Spotlight Comments, Label, Stationery pad,
    Locked, Name & Extension, Open with, More Info. A rendering inside a
    running Keeper is still needed to confirm.
*   [x] Silvestris-rendered Open panel (columns) against
    `sl-archive/dialogs/dialogs--open-panel.png`: toolbar, sidebar, column
    browser and button row match closely. The selection band is a Silvestris
    design (Panther-style File/Kind/Size rows), not a 10.6 element.

## Not captured

Expanded Open and Save panels, Get Info, Preferences, toolbar customization,
menus and tooltips need input driving. Capture each before the task that
changes it.

## Drag and drop verification

Task 3 release validation is in Silvestris `aa91e1f`. Headless transfer tests
exercise a real same-volume move and refuse missing sources, invalid receiving
folders, and mixed batches containing items already at the destination. The
Windows test also covers canonical path spellings for same-volume, same-folder,
and self-drop checks. A live transfer across distinct volumes remains unverified.

Silvestris `712265e` uses the visible-item index for icon drop outlines. This
removes a scan of the listing during feedback redraw. The 30,000-item timing
comparison, provider-aware hover validation, and manual icon placement remain
open.
