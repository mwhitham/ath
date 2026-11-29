//! Athletic Standard for iPhone and Android apps (D325).
//!
//! UniFFI generates the Swift and Kotlin bindings from this crate. Every rule
//! lives in Rust: this crate only turns calls and values into the generated
//! types. Record bodies and results cross as UTF-8 JSON bytes (D329).
//!
//! Without the `sqlite` feature the crate depends only on the storage-free
//! core: it checks records and runs calculations on records the app supplies.
//! With it, `Database` opens and edits `.ath.sqlite` files through the
//! desktop store (D327).

uniffi::setup_scaffolding!();

mod calculate;
mod error;
#[cfg(feature = "sqlite")]
mod store;
mod validate;

pub use calculate::{
    shipped_calculation_names, shipped_skill_text, CalculationSkill, RangeGroup, RangeOperation, RangeRecordKind,
    RangeRequest, RecordSnapshot, RecordSnapshotBuilder,
};
pub use error::{AthleticStandardError, PathSegment, ValidationIssue};
#[cfg(feature = "sqlite")]
pub use store::{
    file_sha256, CreateDatabaseOptions, Database, DatabaseInfo, ListRecordsOptions, OpenDatabaseOptions,
    OperationOutput, SavedCopy,
};
pub use validate::{validate, validate_current_record};

/// The Athletic Standard version this library writes and reports, such as
/// `3.1.0`. The packages and the desktop program share it (D152).
#[uniffi::export]
pub fn library_version() -> String {
    athleticstandard_core::model::package::ATHLETIC_STANDARD_VERSION.to_string()
}
