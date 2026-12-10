use std::fmt;

/// Exit codes: usage/configuration error 2, refused by a process rule 3, anything else 1.
#[derive(Debug)]
pub enum Error {
    Usage(String),
    Guard(String, Vec<String>),
    /// An unexpected failure (the JS tool crashed with an uncaught exception here).
    Other(String),
    /// A JS TypeError (malformed data); behaves like `Other`.
    Type(String),
}

impl Error {
    pub fn message(&self) -> &str {
        match self {
            Error::Usage(m) | Error::Other(m) | Error::Type(m) => m,
            Error::Guard(m, _) => m,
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

pub fn guard<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Guard(m.into(), Vec::new()))
}
