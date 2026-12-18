//! The cargo-based quality gates: formatting, lints, tests, documentation.

use crate::cargo::CargoInvocation;
use crate::error::TaskError;
use crate::project::Project;

/// Checks that every source file is rustfmt-clean.
///
/// # Errors
///
/// Returns [`TaskError`] if cargo cannot start or rustfmt reports a diff.
pub fn fmt(project: &Project) -> Result<(), TaskError> {
    CargoInvocation::new()
        .args(&["fmt", "--all", "--", "--check"])
        .run_in(project)
}

/// Lints the whole workspace with clippy, warnings denied.
///
/// # Errors
///
/// Returns [`TaskError`] if cargo cannot start or clippy reports a warning.
pub fn clippy(project: &Project) -> Result<(), TaskError> {
    CargoInvocation::new()
        .args(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ])
        .run_in(project)
}

/// Runs the workspace test suite.
///
/// # Errors
///
/// Returns [`TaskError`] if cargo cannot start or a test fails.
pub fn test(project: &Project) -> Result<(), TaskError> {
    CargoInvocation::new()
        .args(&["test", "--workspace", "--locked"])
        .run_in(project)
}

/// Builds the workspace documentation, rustdoc warnings denied.
///
/// Private items are included so internal modules are checked too.
///
/// # Errors
///
/// Returns [`TaskError`] if cargo cannot start or rustdoc emits a warning.
pub fn doc(project: &Project) -> Result<(), TaskError> {
    CargoInvocation::new()
        .args(&[
            "doc",
            "--workspace",
            "--no-deps",
            "--locked",
            "--document-private-items",
        ])
        .env("RUSTDOCFLAGS", "-D warnings")
        .run_in(project)
}
