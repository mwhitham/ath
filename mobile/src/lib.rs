//! Athletic Standard for iPhone and Android apps (D325).
//!
//! UniFFI generates the Swift and Kotlin bindings from this crate and from the
//! core's record and result types, so every record shape and every
//! calculation answer is a Swift and a Kotlin type (D329). Every rule lives in
//! Rust: this crate only turns calls and values into the generated types.
//!
//! Without the `sqlite` feature the crate depends only on the storage-free
//! core: it checks records and runs calculations on records the app supplies.
//! With it, `Database` opens and edits `.ath.sqlite` files through the
//! desktop store (D327).

// `AthleticStandardError::MigrationRequired` carries the whole migration
// preview, so an app can show it without another call. That makes the error
// type large. Errors cross to Swift or Kotlin once and are rare, so its size
// does not matter here.
#![allow(clippy::result_large_err)]
// Every exported call, type, field, and case needs a description: UniFFI copies
// it into the Swift and Kotlin that Xcode and Android Studio show.
#![deny(missing_docs)]

uniffi::setup_scaffolding!();

mod access;
mod calculate;
mod error;
mod records;
#[cfg(feature = "sqlite")]
mod store;
mod validate;

pub use access::{
    category_from_name, category_name, category_permissions_from_json, category_permissions_to_json,
    check_app_permissions, data_categories, restricted_categories, CategoryDescription,
};
pub use calculate::{
    shipped_calculation_names, shipped_skill_text, CalculationSkill, RecordSnapshot, RecordSnapshotBuilder,
};
pub use error::{AthleticStandardError, PathSegment, ValidationIssue};
pub use records::{
    apply_result_to_json, calculation_receipt_to_json, check_record_data, current_record_from_json,
    current_record_to_json, current_records_from_json, extension_json, record_data_from_json, record_data_to_json,
    record_history_from_json, record_revision_from_json, record_revision_to_json, record_type_from_name,
    record_type_name, record_type_of, with_extension_json, CorrectedRecord, DeleteRequest, DeletedRecord,
    ExpectedRevision, MigrationPreview, MigrationResult, MigrationStepPreview, NewRecord, RecordChanges,
    RecordCorrection, RecordHistory, WrittenRecords,
};
#[cfg(feature = "sqlite")]
pub use store::{
    file_sha256, CreateDatabaseOptions, Database, DatabaseInfo, ListRecordsOptions, OpenDatabaseOptions,
    OperationOutput, SavedCopy,
};
pub use validate::{validate, validate_current_record};

/// The software version of this library, such as `3.2.1`. The Swift and
/// Android packages and the desktop program share it. It is the version an app
/// installs. The record format version a database declares is in
/// `DatabaseInfo`, and a patch release leaves that one alone (D366).
#[uniffi::export]
pub fn library_version() -> String {
    athleticstandard_core::model::package::SOFTWARE_VERSION.to_string()
}
