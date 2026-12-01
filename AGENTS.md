# Keeper

A basic Snow Leopard-style file manager built on Silvestris (pinned to
`6a6456bf4bc4cd2fdd91307896858e67a2823526`).

## Golden rules

- Read `keeper.md` (the bounded implementation plan) and every style guide in
  `~\workdir\style-guides` before writing code.
- AGENTS never invent new UI; never ship UI without confirming with the user.
- Always commit work as you go, as `terezi <jules@foxtails.me>`.
- Never attribute yourself or the agent harness to a commit.

## Style guides

Rust code follows:

- Local checkout: `~\workdir\style-guides\rust-style-guide.md`
- Google Rust Style Guide:
  <https://google.github.io/styleguide/rust/>
- Local review standard: `~\workdir\style-guides\README.md`

Key conventions applied here:

- Single application crate; no workspace, no shared library crates yet.
- Silvestris pinned to the audited revision in `Cargo.toml`; no unbounded
  branches, no vendored or forked Silvestris.
- Feature set is narrow and intentional:
  `files`, `std-fs`, `preferences`, `go`, `source-code-pro`, `geist-sans`,
  `geist-mono` with `default-features = false`. No `documents`, `workflow`,
  or `tiling`.
- `test-support` lives only in `[dev-dependencies]`, never in production
  features.
- No glob imports. Import type names and use them unqualified. Qualify
  top-level functions with their module name. Format with `rustfmt` (`max_width
  = 100`).
- Prefer `expect` over `unwrap`; avoid casual `unwrap()` on recoverable
  failures. Use pattern matching over check-then-unwrap.
- `#[non_exhaustive]` matches include a fallback arm.
- Name leaf modules after their primary user-defined item (e.g.
  `keeper_window.rs` owns `KeeperWindow`).

## Source layout

```
keeper/
├── Cargo.toml
├── AGENTS.md
└── src/
    ├── main.rs
    ├── app.rs
    ├── keeper_window.rs
    ├── browser.rs
    ├── sidebar.rs
    ├── toolbar.rs
    ├── commands.rs
    ├── operations.rs
    ├── go_to_folder.rs
    ├── status.rs
    ├── menus.rs
    ├── search.rs
    ├── info_window.rs
    ├── preferences.rs
    ├── persistence.rs
    ├── restoration.rs
    └── window_tests.rs
```

## Git identity

The only git identity used in this repository:

```sh
git config user.name terezi
git config user.email jules@foxtails.me
```
