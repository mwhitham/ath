//! The one failure type every binding call returns (D329).
//!
//! Each desktop error code has a case, so an app can tell a stale edit from an
//! invalid record without reading the message. `detail` is the desktop
//! message, unchanged. Three cases exist only at the boundary:
//! `MalformedJson`, `UnknownShape`, and `Closed`.

use athleticstandard_core::model::{self, ValidationError};

/// Why a call did not return a result.
#[derive(Debug, Clone, PartialEq, uniffi::Error)]
pub enum AthleticStandardError {
    /// The bytes are not UTF-8 JSON text the library's reader accepts.
    MalformedJson {
        /// The desktop message.
        detail: String,
    },
    /// No published shape has this name.
    UnknownShape {
        /// The desktop message.
        detail: String,
    },
    /// The value does not match its shape. `issues` are in the desktop order;
    /// `detail` is the first one as a person reads it.
    Invalid {
        /// The desktop message.
        detail: String,
        /// Every issue, in the desktop order.
        issues: Vec<ValidationIssue>,
    },
    /// A named record, file, or setting does not exist.
    NotFound {
        /// The desktop message.
        detail: String,
    },
    /// The database changed, or an expected revision is not current.
    Stale {
        /// The desktop message.
        detail: String,
    },
    /// The operation is refused to protect data or files.
    Refused {
        /// The desktop message.
        detail: String,
    },
    /// The database needs a migration first. `preview` says what the
    /// migration would do.
    MigrationRequired {
        /// The desktop message.
        detail: String,
        /// The migration the database needs.
        preview: crate::records::MigrationPreview,
    },
    /// SQLite reported an error.
    Database {
        /// The desktop message.
        detail: String,
    },
    /// A file operation failed.
    Io {
        /// The desktop message.
        detail: String,
    },
    /// Any other failure, with the desktop message (desktop code `error`).
    Failed {
        /// The desktop message.
        detail: String,
    },
    /// The database handle was closed.
    Closed {
        /// The desktop message.
        detail: String,
    },
}

impl AthleticStandardError {
    /// The code a desktop caller sees for the same failure.
    pub fn code(&self) -> &'static str {
        match self {
            AthleticStandardError::MalformedJson { .. } => "malformed_json",
            AthleticStandardError::UnknownShape { .. } => "unknown_shape",
            AthleticStandardError::Invalid { .. } => "invalid",
            AthleticStandardError::NotFound { .. } => "not_found",
            AthleticStandardError::Stale { .. } => "stale",
            AthleticStandardError::Refused { .. } => "refused",
            AthleticStandardError::MigrationRequired { .. } => "migration_required",
            AthleticStandardError::Database { .. } => "database",
            AthleticStandardError::Io { .. } => "io",
            AthleticStandardError::Failed { .. } => "error",
            AthleticStandardError::Closed { .. } => "closed",
        }
    }

    /// The message a person reads.
    pub fn detail(&self) -> &str {
        match self {
            AthleticStandardError::MalformedJson { detail }
            | AthleticStandardError::UnknownShape { detail }
            | AthleticStandardError::Invalid { detail, .. }
            | AthleticStandardError::NotFound { detail }
            | AthleticStandardError::Stale { detail }
            | AthleticStandardError::Refused { detail }
            | AthleticStandardError::MigrationRequired { detail, .. }
            | AthleticStandardError::Database { detail }
            | AthleticStandardError::Io { detail }
            | AthleticStandardError::Failed { detail }
            | AthleticStandardError::Closed { detail } => detail,
        }
    }

    pub(crate) fn malformed(detail: impl Into<String>) -> Self {
        AthleticStandardError::MalformedJson { detail: detail.into() }
    }
}

impl std::fmt::Display for AthleticStandardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.detail())
    }
}

impl std::error::Error for AthleticStandardError {}

impl From<ValidationError> for AthleticStandardError {
    fn from(error: ValidationError) -> Self {
        AthleticStandardError::Invalid {
            detail: error.to_string(),
            issues: error.issues.iter().map(ValidationIssue::from).collect(),
        }
    }
}

impl From<athleticstandard_core::json::JsonError> for AthleticStandardError {
    fn from(error: athleticstandard_core::json::JsonError) -> Self {
        AthleticStandardError::malformed(error.message)
    }
}

/// One step of an issue's path: a field name or a list position. The two
/// stay distinct, so field `"0"` and position 0 are different paths.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PathSegment {
    /// A field of an object.
    Field {
        /// The field's name.
        name: String,
    },
    /// A position in a list, from 0.
    Position {
        /// The position.
        index: u64,
    },
}

/// One validation issue, as the desktop validator reports it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ValidationIssue {
    /// Where the issue is, from the top of the checked value.
    pub path: Vec<PathSegment>,
    /// The issue code, such as `invalid_type` or `custom`.
    pub code: String,
    /// The desktop message, such as `Invalid input: expected string`.
    pub message: String,
    /// The path as the desktop prints it, such as `data.value.standard_unit`,
    /// or `record` for the top level.
    pub path_text: String,
}

impl From<&model::Issue> for ValidationIssue {
    fn from(issue: &model::Issue) -> Self {
        ValidationIssue {
            path: issue
                .path
                .iter()
                .map(|segment| match segment {
                    model::PathSegment::Key(name) => PathSegment::Field { name: name.clone() },
                    model::PathSegment::Index(index) => PathSegment::Position { index: *index as u64 },
                })
                .collect(),
            code: issue.code.as_str().to_string(),
            message: issue.message.clone(),
            path_text: issue.path_text(),
        }
    }
}
