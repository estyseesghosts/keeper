//! Errors returned by the task runner.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

/// Everything that can go wrong while running a task.
#[derive(Debug)]
pub(crate) enum TaskError {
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
    /// A source file could not be read.
    Read {
        /// The file that could not be read.
        path: PathBuf,
        /// The underlying I/O failure.
        source: io::Error,
    },
    /// A Rust source file could not be parsed.
    Parse {
        /// The file that could not be parsed.
        path: PathBuf,
        /// The syntax error.
        source: syn::Error,
    },
    /// The style rules reported violations.
    StyleViolations {
        /// How many violations remain after suppressions.
        count: usize,
    },
    /// The resolved Silvestris feature tree enables forbidden features.
    ForbiddenFeatures {
        /// The offending feature names, comma separated.
        features: String,
    },
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => write!(f, "{message}"),
            Self::Spawn { command, source } => write!(f, "could not run `{command}`: {source}"),
            Self::Failed { command, status } => write!(f, "`{command}` failed ({status})"),
            Self::Read { path, source } => {
                write!(f, "could not read {}: {source}", path.display())
            }
            Self::Parse { path, source } => {
                let start = source.span().start();
                write!(
                    f,
                    "{}:{}: parse error: {source}",
                    path.display(),
                    start.line
                )
            }
            Self::StyleViolations { count } => write!(f, "{count} style violation(s)"),
            Self::ForbiddenFeatures { features } => write!(
                f,
                "the Silvestris feature tree enables forbidden feature(s): {features}"
            ),
        }
    }
}

impl Error for TaskError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Spawn { source, .. } | Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
            Self::Usage(_)
            | Self::Failed { .. }
            | Self::StyleViolations { .. }
            | Self::ForbiddenFeatures { .. } => None,
        }
    }
}
