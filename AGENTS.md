# Keeper

A basic Snow Leopard-style file manager built on Silvestris (pinned to
`47160066f7c4856cebe420598b22784cfa0b3af8`).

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

- The application is one crate at the workspace root, with a tooling-only
  `xtask` member; no shared library crates yet.
- Silvestris pinned to the audited revision in `Cargo.toml`; no unbounded
  branches, no vendored or forked Silvestris.
- Feature set is narrow and intentional:
  `files`, `std-fs`, `preferences`, `inter`, `source-code-pro`, `geist-sans`,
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

## Quality gates

- `cargo xtask check` runs every fast gate: `fmt`, `style`, `clippy`, `deps`.
- `cargo xtask ci` runs `check` and then `test`.
- `cargo xtask doc` builds the documentation with rustdoc warnings denied.
- `cargo xtask features` fails if the Silvestris feature tree enables
  `documents`, `workflow` or `tiling`.
- A rule that cannot be followed at one site is suppressed with a comment,
  never by weakening the rule:

  ```rust
  // xtask-allow(<rule-name>): <why this site is an exception>
  ```

  `xtask-allow-file(<rule-name>): <reason>` covers the whole file. The reason
  is required; a malformed comment is itself reported.

## Source layout

```
keeper/
├── Cargo.toml
├── AGENTS.md
├── xtask/
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── cli.rs
│       ├── cargo.rs
│       ├── commands.rs
│       ├── commands/
│       │   ├── cargo_gates.rs
│       │   ├── features.rs
│       │   └── style_gate.rs
│       ├── style.rs
│       ├── style/
│       │   ├── check.rs
│       │   ├── rule.rs
│       │   ├── rules.rs
│       │   ├── rules/
│       │   │   ├── bool_parameter.rs
│       │   │   ├── catch_unwind.rs
│       │   │   ├── glob_import.rs
│       │   │   ├── non_leaf_module.rs
│       │   │   ├── rustfmt_skip_reason.rs
│       │   │   ├── silvestris_features.rs
│       │   │   ├── tuple_struct.rs
│       │   │   ├── unstable_feature.rs
│       │   │   ├── use_granularity.rs
│       │   │   └── visitor.rs
│       │   ├── scope.rs
│       │   ├── source_file.rs
│       │   └── violation.rs
│       ├── project.rs
│       └── error.rs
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
    ├── status_ledger/
    │   └── tests.rs
    ├── status_ledger.rs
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
