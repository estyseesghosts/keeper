//! Command-line parsing and dispatch for `cargo xtask`.

use std::process::ExitCode;

use crate::commands;
use crate::error::TaskError;
use crate::project::Project;
use crate::project::PROJECTS;

/// Usage text for `help` and bad input.
const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  fmt       Check formatting with rustfmt
  style     Style-guide rules that rustfmt and clippy cannot express
  clippy    Lint the workspace with clippy, warnings denied
  deps      Check dependencies with cargo deny (when deny.toml exists)
  features  Fail if the Silvestris feature tree enables documents, workflow or tiling
  test      Run the workspace test suite
  doc       Build the workspace documentation, warnings denied
  check     Fast gate: fmt, style, clippy, deps
  ci        Full gate: check then test
  help      Print this message";

/// A gate function: one quality check run against one project.
type Gate = fn(&Project) -> Result<(), TaskError>;

/// One task the runner can execute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    /// Check formatting.
    Fmt,
    /// Run the style rules.
    Style,
    /// Lint with clippy.
    Clippy,
    /// Check dependencies with cargo deny.
    Deps,
    /// Check the Silvestris feature tree.
    Features,
    /// Run tests.
    Test,
    /// Build documentation.
    Doc,
    /// Fast gate: fmt, style, clippy and deps.
    Check,
    /// Full gate: check and test.
    Ci,
    /// Print usage.
    Help,
}

impl Task {
    /// Parses a command name, returning `None` for anything unknown.
    fn parse(name: &str) -> Option<Self> {
        match name {
            "fmt" => Some(Self::Fmt),
            "style" => Some(Self::Style),
            "clippy" => Some(Self::Clippy),
            "deps" => Some(Self::Deps),
            "features" => Some(Self::Features),
            "test" => Some(Self::Test),
            "doc" => Some(Self::Doc),
            "check" => Some(Self::Check),
            "ci" => Some(Self::Ci),
            "help" => Some(Self::Help),
            _ => None,
        }
    }

    /// The gate functions this task runs, in order.
    fn gates(self) -> Vec<Gate> {
        let check: [Gate; 4] = [
            commands::fmt,
            commands::style,
            commands::clippy,
            commands::deps,
        ];
        match self {
            Self::Fmt => vec![commands::fmt],
            Self::Style => vec![commands::style],
            Self::Clippy => vec![commands::clippy],
            Self::Deps => vec![commands::deps],
            Self::Features => vec![commands::features],
            Self::Test => vec![commands::test],
            Self::Doc => vec![commands::doc],
            Self::Check => check.to_vec(),
            Self::Ci => {
                let mut gates = check.to_vec();
                gates.push(commands::test);
                gates
            }
            Self::Help => Vec::new(),
        }
    }
}

/// Runs one command line, turning the outcome into an exit code.
pub(crate) fn run(args: impl IntoIterator<Item = String>) -> ExitCode {
    match dispatch(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Parses one command line and runs its gates, project by project.
fn dispatch(args: impl IntoIterator<Item = String>) -> Result<(), TaskError> {
    let mut args = args.into_iter();
    let Some(name) = args.next() else {
        return Err(TaskError::Usage(USAGE.to_owned()));
    };
    let task = Task::parse(&name)
        .ok_or_else(|| TaskError::Usage(format!("unknown command `{name}`\n\n{USAGE}")))?;
    if args.next().is_some() {
        return Err(TaskError::Usage(format!(
            "extra arguments after `{name}`\n\n{USAGE}"
        )));
    }
    if task == Task::Help {
        println!("{USAGE}");
        return Ok(());
    }
    for project in PROJECTS {
        println!("==> {} ({})", project.name, project.root);
        for gate in task.gates() {
            gate(project)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Gate;
    use super::{dispatch, Task};
    use crate::commands;
    use crate::error::TaskError;

    #[test]
    fn unknown_command_is_a_usage_error() {
        let result = dispatch(["nope".to_owned()]);
        assert!(
            matches!(&result, Err(TaskError::Usage(_))),
            "expected a usage error, got {result:?}"
        );
    }

    #[test]
    fn check_runs_fmt_style_clippy_then_deps() {
        let gates = Task::Check.gates();
        let expected: [Gate; 4] = [
            commands::fmt,
            commands::style,
            commands::clippy,
            commands::deps,
        ];
        assert_eq!(gates.len(), expected.len(), "check is exactly four gates");
        for (index, gate) in expected.into_iter().enumerate() {
            assert!(
                std::ptr::fn_addr_eq(gates[index], gate),
                "gate {index} runs in the documented order"
            );
        }
    }

    #[test]
    fn ci_is_check_then_test() {
        let gates = Task::Ci.gates();
        let test: Gate = commands::test;
        assert_eq!(gates.len(), 5, "ci is check plus test");
        assert!(std::ptr::fn_addr_eq(gates[4], test), "test runs last");
    }
}
