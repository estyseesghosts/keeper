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
  fmt     Check formatting with rustfmt
  clippy  Lint the workspace with clippy, warnings denied
  test    Run the workspace test suite
  doc     Build the workspace documentation, warnings denied
  check   Fast gate: fmt then clippy
  ci      Full gate: check then test
  help    Print this message";

/// A gate function: one quality check run against one project.
type Gate = fn(&Project) -> Result<(), TaskError>;

/// One task the runner can execute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    /// Check formatting.
    Fmt,
    /// Lint with clippy.
    Clippy,
    /// Run tests.
    Test,
    /// Build documentation.
    Doc,
    /// Fast gate: fmt and clippy.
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
            "clippy" => Some(Self::Clippy),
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
        match self {
            Self::Fmt => vec![commands::fmt],
            Self::Clippy => vec![commands::clippy],
            Self::Test => vec![commands::test],
            Self::Doc => vec![commands::doc],
            Self::Check => vec![commands::fmt, commands::clippy],
            Self::Ci => vec![commands::fmt, commands::clippy, commands::test],
            Self::Help => Vec::new(),
        }
    }
}

/// Runs one command line, turning the outcome into an exit code.
pub fn run(args: impl IntoIterator<Item = String>) -> ExitCode {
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
    fn check_runs_fmt_before_clippy() {
        let gates = Task::Check.gates();
        let fmt: Gate = commands::fmt;
        let clippy: Gate = commands::clippy;
        assert_eq!(gates.len(), 2, "check is exactly fmt and clippy for now");
        assert!(std::ptr::fn_addr_eq(gates[0], fmt), "fmt runs first");
        assert!(std::ptr::fn_addr_eq(gates[1], clippy), "clippy runs second");
    }
}
