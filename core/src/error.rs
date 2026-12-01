//! Errors the core's checks and calculations return (D312).
//!
//! The variants are the ones a calculation or check can produce. The desktop
//! error type converts from this one with the same codes and messages, and
//! adds the SQLite, file, and migration variants.

use crate::model::ValidationError;

/// An error from a check or a calculation.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// Input does not match the record format.
    Invalid(ValidationError),
    /// A named record, file, or setting does not exist.
    NotFound(String),
    /// The operation is refused to protect data.
    Refused(String),
    /// Any other failure, with its message.
    Other(String),
}

/// A result whose error is the core's [`Error`] unless another is named.
pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// An [`Error::Other`] with this message.
    pub fn other(message: impl Into<String>) -> Self {
        Error::Other(message.into())
    }

    /// An [`Error::Refused`] with this message.
    pub fn refused(message: impl Into<String>) -> Self {
        Error::Refused(message.into())
    }

    /// An [`Error::NotFound`] with this message.
    pub fn not_found(message: impl Into<String>) -> Self {
        Error::NotFound(message.into())
    }

    /// The same short names the desktop error uses.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Invalid(_) => "invalid",
            Error::NotFound(_) => "not_found",
            Error::Refused(_) => "refused",
            Error::Other(_) => "error",
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Invalid(error) => write!(f, "{error}"),
            Error::NotFound(message) | Error::Refused(message) | Error::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

impl From<ValidationError> for Error {
    fn from(error: ValidationError) -> Self {
        Error::Invalid(error)
    }
}

impl From<crate::json::JsonError> for Error {
    fn from(error: crate::json::JsonError) -> Self {
        Error::Other(error.message)
    }
}
