//! The `silvestris` dependency enables only the facade features Keeper
//! actually uses. Keeper is a file manager: `documents`, `workflow` and
//! `tiling` pull whole unrelated packages into the build, and any new
//! feature is a dependency-boundary change that should be a deliberate
//! edit of this rule, not a quiet manifest tweak.
//!
//! The check reads `Cargo.toml` at the project root as text, finds every
//! `silvestris` dependency block (inline table or `[dependencies.silvestris]`
//! section) up to its closing brace, and reads the `features` array.

use std::fs;
use std::path::Path;

use crate::style::rule::Rule;
use crate::style::violation::Violation;

/// Features the `silvestris` dependency may enable.
pub(crate) const ALLOWED_FEATURES: [&str; 9] = [
    "files",
    "std-fs",
    "preferences",
    "go",
    "inter",
    "source-code-pro",
    "geist-sans",
    "geist-mono",
    "test-support",
];

/// Features that are never allowed, whatever the allowed set grows to.
pub(crate) const FORBIDDEN_FEATURES: [&str; 3] = ["documents", "workflow", "tiling"];

/// Checks the keeper manifest at `root` and returns its violations.
#[must_use]
pub(crate) fn check_manifest(root: &Path) -> Vec<Violation> {
    let manifest = root.join("Cargo.toml");
    let Ok(text) = fs::read_to_string(&manifest) else {
        return vec![Violation {
            path: manifest,
            line: 1,
            rule: Rule::SilvestrisFeatures,
            message: "could not read the manifest to check Silvestris features".to_owned(),
        }];
    };
    check_manifest_text(&text)
        .into_iter()
        .map(|(line, message)| Violation {
            path: manifest.clone(),
            line,
            rule: Rule::SilvestrisFeatures,
            message,
        })
        .collect()
}

/// Returns `(line, message)` for every disallowed feature in `manifest`.
#[must_use]
pub(crate) fn check_manifest_text(manifest: &str) -> Vec<(usize, String)> {
    let mut findings = Vec::new();
    for (feature, line) in silvestris_features(manifest) {
        if FORBIDDEN_FEATURES.contains(&feature.as_str()) {
            findings.push((
                line,
                format!(
                    "the `silvestris` dependency enables `{feature}`; Keeper does not use that package"
                ),
            ));
        } else if !ALLOWED_FEATURES.contains(&feature.as_str()) {
            findings.push((
                line,
                format!(
                    "the `silvestris` dependency enables `{feature}`, which is not in the allowed feature set"
                ),
            ));
        }
    }
    findings
}

/// Returns every `(feature, line)` named in a `silvestris` dependency's
/// `features` array.
fn silvestris_features(manifest: &str) -> Vec<(String, usize)> {
    let lines: Vec<&str> = manifest.lines().collect();
    let mut features = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines[index].trim();
        let header = trimmed.starts_with('[') && trimmed.ends_with(']');
        let is_silvestris_section = header
            && trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split('.')
                .next_back()
                == Some("silvestris");
        let is_silvestris_key = !header && dependency_key(trimmed) == Some("silvestris");
        if !is_silvestris_section && !is_silvestris_key {
            index += 1;
            continue;
        }
        let block_start = index;
        let block_end = if is_silvestris_key {
            // An inline table runs to its closing brace; a bare path
            // dependency has no features at all.
            find_closing_brace(&lines, index)
        } else {
            // A section runs to the next section header.
            lines[block_start + 1..]
                .iter()
                .position(|line| line.trim().starts_with('['))
                .map_or(lines.len() - 1, |offset| block_start + 1 + offset)
        };
        features.extend(features_in(&lines, block_start, block_end));
        index = block_end + 1;
    }
    features
}

/// Returns the dependency key of a `key = value` line, if it has one.
fn dependency_key(line: &str) -> Option<&str> {
    let (key, _) = line.split_once('=')?;
    Some(key.trim())
}

/// Returns the index of the line where the inline table starting at
/// `start` closes, or `start` itself if it closes on that line.
fn find_closing_brace(lines: &[&str], start: usize) -> usize {
    let mut depth = 0usize;
    let mut opened = false;
    for (offset, line) in lines.iter().enumerate().skip(start) {
        for character in line.chars() {
            match character {
                '{' => {
                    depth += 1;
                    opened = true;
                }
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        if opened && depth == 0 {
            return offset;
        }
    }
    lines.len() - 1
}

/// Returns the quoted entries of every `features = [...]` array between
/// `start` and `end`, inclusive, with their 1-based line numbers.
fn features_in(lines: &[&str], start: usize, end: usize) -> Vec<(String, usize)> {
    let mut entries = Vec::new();
    let mut in_features = false;
    for (offset, line) in lines.iter().enumerate().take(end + 1).skip(start) {
        let line_number = offset + 1;
        let mut rest = *line;
        if !in_features {
            let Some((before, after)) = rest.split_once("features") else {
                continue;
            };
            if before
                .trim()
                .ends_with(|character: char| character.is_alphanumeric() || character == '_')
            {
                continue;
            }
            let after = after.trim_start();
            let Some(after) = after.strip_prefix('=') else {
                continue;
            };
            in_features = true;
            rest = after;
        }
        for entry in quoted_entries(rest) {
            entries.push((entry, line_number));
        }
        if rest.contains(']') {
            in_features = false;
        }
    }
    entries
}

/// Returns the strings inside double quotes in `line`.
fn quoted_entries(line: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut rest = line;
    while let Some((_, after_open)) = rest.split_once('"') {
        let Some((entry, after_close)) = after_open.split_once('"') else {
            break;
        };
        if !entry.is_empty() {
            entries.push(entry.to_owned());
        }
        rest = after_close;
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::check_manifest_text;

    fn manifest(dependencies: &str) -> String {
        format!(
            "[package]\nname = \"keeper\"\n\n[dependencies]\ngpui = {{ version = \"0.2\" }}\n{dependencies}"
        )
    }

    #[test]
    fn the_allowed_feature_set_passes() {
        let text = manifest(
            "silvestris = { git = \"https://example.com/s.git\", default-features = false, features = [\n    \"files\",\n    \"std-fs\",\n] }\n",
        );
        assert!(check_manifest_text(&text).is_empty());
    }

    #[test]
    fn forbidden_features_are_named_in_the_message() {
        let text = manifest(
            "silvestris = { git = \"https://example.com/s.git\", default-features = false, features = [\n    \"files\",\n    \"workflow\",\n] }\n",
        );
        let findings = check_manifest_text(&text);
        assert_eq!(findings.len(), 1, "one offending feature: {findings:?}");
        assert_eq!(findings[0].0, 8, "the line of the \"workflow\" entry");
        assert!(findings[0].1.contains("workflow"));
    }

    #[test]
    fn unknown_features_are_flagged_too() {
        let text = manifest("silvestris = { features = [\"files\", \"mystery\"] }\n");
        let findings = check_manifest_text(&text);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].1.contains("mystery"));
    }

    #[test]
    fn a_section_style_dependency_is_scanned() {
        let text =
            "[dependencies.silvestris]\ngit = \"https://example.com/s.git\"\nfeatures = [\"documents\"]\n"
                .to_owned();
        let findings = check_manifest_text(&text);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].1.contains("documents"));
    }

    #[test]
    fn other_silvestris_packages_are_not_mistaken_for_the_facade() {
        let text = manifest(
            "silvestris-controls = { features = [\"documents\"] }\nsilvestris-views = { features = [\"tiling\"] }\n",
        );
        assert!(check_manifest_text(&text).is_empty());
    }

    #[test]
    fn a_default_features_dependency_without_a_list_is_fine() {
        let text = manifest("silvestris = { git = \"https://example.com/s.git\" }\n");
        assert!(check_manifest_text(&text).is_empty());
    }
}
