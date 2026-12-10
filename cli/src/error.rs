use std::fmt;

use crate::value::{Obj, Value};

/// Error codes and exit codes of the v1 protocol (docs/protocol.md).
#[derive(Debug)]
pub enum Error {
    /// Invalid request (exit 2).
    Usage(String),
    /// Unknown task, repository or file (exit 2).
    NotFound(String),
    /// A task directory that is neither format, or unreadable task data (exit 2).
    InvalidTask(String),
    /// The user must decide (D8) (exit 3).
    Confirm(String, Value),
    /// Another writer holds the task lock (exit 4).
    Locked(String),
    /// The request conflicts with the task state (exit 4).
    Conflict(String),
    /// A legacy Harness task is read-only (exit 4).
    Legacy(String),
    /// git or the file system failed (exit 1).
    Other(String),
    /// Malformed data reached code that expected another shape (exit 1).
    Type(String),
}

impl Error {
    pub fn message(&self) -> &str {
        match self {
            Error::Usage(m)
            | Error::NotFound(m)
            | Error::InvalidTask(m)
            | Error::Confirm(m, _)
            | Error::Locked(m)
            | Error::Conflict(m)
            | Error::Legacy(m)
            | Error::Other(m)
            | Error::Type(m) => m,
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            Error::Usage(_) => "usage",
            Error::NotFound(_) => "not_found",
            Error::InvalidTask(_) => "invalid_task",
            Error::Confirm(..) => "confirmation_required",
            Error::Locked(_) => "locked",
            Error::Conflict(_) => "conflict",
            Error::Legacy(_) => "legacy_task",
            Error::Other(_) | Error::Type(_) => "tool_error",
        }
    }
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::Usage(_) | Error::NotFound(_) | Error::InvalidTask(_) => 2,
            Error::Confirm(..) => 3,
            Error::Locked(_) | Error::Conflict(_) | Error::Legacy(_) => 4,
            Error::Other(_) | Error::Type(_) => 1,
        }
    }
    pub fn details(&self) -> Value {
        match self {
            Error::Confirm(_, d) => d.clone(),
            _ => Value::Obj(Obj::new()),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn usage<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Usage(m.into()))
}

pub fn not_found<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::NotFound(m.into()))
}
