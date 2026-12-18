//! Repository task runner, invoked as `cargo xtask <command>`.
//!
//! The cargo alias lives in `.cargo/config.toml`; `cargo xtask check` runs
//! the fast quality gate over this workspace.

mod cargo;
mod cli;
mod commands;
mod error;
mod project;
mod style;

use std::process::ExitCode;

fn main() -> ExitCode {
    cli::run(std::env::args().skip(1))
}
