//! The `features` gate: the resolved Silvestris feature tree must not
//! enable the unrelated document, workflow or tiling packages.

use std::process::Command;

use crate::error::TaskError;
use crate::project::Project;

/// Words that must not appear as Silvestris features in the tree.
const FORBIDDEN_FEATURES: [&str; 3] = ["documents", "workflow", "tiling"];

/// Runs `cargo tree -e features -i silvestris` and fails if the output
/// enables a forbidden feature.
///
/// # Errors
///
/// Returns [`TaskError`] if cargo cannot start or exits unsuccessfully,
/// or [`TaskError::ForbiddenFeatures`] when the tree enables one.
pub(crate) fn features(project: &Project) -> Result<(), TaskError> {
    let command = "cargo tree -e features -i silvestris";
    println!("$ {command}");
    let output = Command::new("cargo")
        .args(["tree", "-e", "features", "-i", "silvestris"])
        .current_dir(project.root_path())
        .output()
        .map_err(|source| TaskError::Spawn {
            command: command.to_owned(),
            source,
        })?;
    if !output.status.success() {
        return Err(TaskError::Failed {
            command: command.to_owned(),
            status: output.status,
        });
    }
    let tree = String::from_utf8_lossy(&output.stdout);
    let enabled: Vec<&str> = FORBIDDEN_FEATURES
        .into_iter()
        .filter(|feature| enables_feature(&tree, feature))
        .collect();
    if enabled.is_empty() {
        Ok(())
    } else {
        Err(TaskError::ForbiddenFeatures {
            features: enabled.join(", "),
        })
    }
}

/// Returns whether `tree` contains a `silvestris feature "name"` line.
fn enables_feature(tree: &str, feature: &str) -> bool {
    let quoted = format!("silvestris feature \"{feature}\"");
    tree.lines().any(|line| line.contains(&quoted))
}

#[cfg(test)]
mod tests {
    use super::enables_feature;

    #[test]
    fn only_whole_feature_names_match() {
        let tree = r#"silvestris v0.1.3
├── silvestris feature "files"
│   └── silvestris feature "documents"
"#;
        assert!(enables_feature(tree, "documents"));
        assert!(
            !enables_feature(tree, "workflow"),
            "a prefix of another feature is not a match"
        );
        assert!(
            !enables_feature(tree, "file"),
            "a feature name must match whole"
        );
    }
}
