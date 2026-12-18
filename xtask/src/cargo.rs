//! Cargo invocation builder: echo the command, then run it in a project.

use std::env;
use std::process::Command;

use crate::error::TaskError;
use crate::project::Project;

/// A cargo command under construction.
#[derive(Debug, Default)]
pub(crate) struct CargoInvocation {
    /// Arguments passed to cargo.
    args: Vec<String>,
    /// Environment overrides applied to the child process.
    env: Vec<(String, String)>,
}

impl CargoInvocation {
    /// Starts an empty invocation.
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Appends command-line arguments.
    #[must_use]
    pub(crate) fn args(mut self, args: &[&str]) -> Self {
        self.args.extend(args.iter().map(|arg| (*arg).to_owned()));
        self
    }

    /// Appends one environment variable override for the child process.
    #[must_use]
    pub(crate) fn env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_owned(), value.to_owned()));
        self
    }

    /// Runs the command in the project's root, failing on a non-zero exit.
    ///
    /// The command line is printed before the child starts, so a failing
    /// gate names exactly what it ran.
    pub(crate) fn run_in(&self, project: &Project) -> Result<(), TaskError> {
        let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
        let command_line = self.command_line(&cargo);
        println!("$ {command_line}");
        let status = Command::new(&cargo)
            .args(&self.args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .current_dir(project.root_path())
            .status()
            .map_err(|source| TaskError::Spawn {
                command: command_line.clone(),
                source,
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(TaskError::Failed {
                command: command_line,
                status,
            })
        }
    }

    /// Renders the command line for display, including environment overrides.
    fn command_line(&self, cargo: &str) -> String {
        let mut parts: Vec<String> = self
            .env
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        parts.push(cargo.to_owned());
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }
}
