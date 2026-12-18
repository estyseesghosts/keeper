//! Projects that live in this repository, and where their roots are.

use std::path::Path;
use std::path::PathBuf;

/// One buildable project in this repository.
#[derive(Debug)]
pub struct Project {
    /// The project's name, matching its cargo package name.
    pub name: &'static str,
    /// The project's workspace root, relative to the repository root.
    pub root: &'static str,
}

impl Project {
    /// Absolute path to the project's workspace root.
    #[must_use]
    pub fn root_path(&self) -> PathBuf {
        repository_root().join(self.root)
    }
}

/// Every project the task runner knows about, at least for now.
pub const PROJECTS: &[Project] = &[Project {
    name: "keeper",
    root: ".",
}];

/// Absolute path to the repository root.
///
/// Derived from this crate's location: xtask is a member at
/// `<repository>/xtask`, so the repository root is its parent.
#[must_use]
pub fn repository_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .expect("xtask is a workspace member at <repository>/xtask")
        .to_path_buf()
}
