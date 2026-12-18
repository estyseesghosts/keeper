//! Errors returned by the task runner.

use std::error::Error;
use std::fmt;
use std::io;
use std::process::ExitStatus;

/// Everything that can go wrong while running a task.
#[derive(Debug)]
pub enum TaskError {
    /// The command line could not be understood.
    Usage(String),
    /// The child process could not be started.
    Spawn {
        /// The command line that failed to start.
        command: String,
        /// The underlying I/O failure.
        source: io::Error,
    },
    /// The child process ran and exited unsuccessfully.
    Failed {
        /// The command line that ran.
        command: String,
        /// The non-zero exit status it produced.
        status: ExitStatus,
    },
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => write!(f, "{message}"),
            Self::Spawn { command, source } => {
                write!(f, "failed to start `{command}`: {source}")
            }
            Self::Failed { command, status } => {
                write!(f, "`{command}` failed with {status}")
            }
        }
    }
}

impl Error for TaskError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Usage(_) | Self::Failed { .. } => None,
            Self::Spawn { source, .. } => Some(source),
        }
    }
}
