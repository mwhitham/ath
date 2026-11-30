//! The SQLite store on a phone (D327).
//!
//! A `Database` holds one open `.ath.sqlite` file through the desktop store.
//! Edits run the protocol's record operations in this process, so a phone edit
//! gets the same checks, stale-revision refusals, and messages as the npm
//! client. One call runs at a time. `close` ends the handle; every later call
//! is refused with `Closed`.
//!
//! Calls do file and SQLite work on the calling thread. Call them away from an
//! app's main thread.
//!
//! Phones reach an app's folders through system links: `/var` on iOS and
//! `/data/user/0` on Android. The desktop store refuses any path through a
//! symbolic link, so the binding resolves the folder's real path first. A
//! database file that is itself a link is still refused.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use athleticstandard::json::{self, Value};
use athleticstandard::protocol::{run_in_process, Failure, LocalOutput};
use athleticstandard::store::{CreateOptions, OpenOptions, Store};
use athleticstandard::Error;
use sha2::{Digest, Sha256};

use athleticstandard_core::calculate::{ApplyResult, CalculateOptions, CalculationReceipt};
use athleticstandard_core::model::{CurrentRecord, RecordRevision, RecordType};

use crate::calculate::CalculationSkill;
use crate::error::AthleticStandardError;
use crate::records::{
    records_of, whole, CorrectedRecord, DeleteRequest, DeletedRecord, ExpectedRevision, MigrationPreview,
    MigrationResult, MigrationStepPreview, NewRecord, RecordChanges, RecordCorrection, WrittenRecords,
};
use crate::validate::parse_json;

impl From<Error> for AthleticStandardError {
    fn from(error: Error) -> Self {
        let detail = error.to_string();
        match error {
            Error::Invalid(validation) => validation.into(),
            Error::NotFound(_) => AthleticStandardError::NotFound { detail },
            Error::Stale(_) => AthleticStandardError::Stale { detail },
            Error::Refused(_) => AthleticStandardError::Refused { detail },
            Error::MigrationRequired(preview) => {
                AthleticStandardError::MigrationRequired { detail, preview: preview.as_ref().into() }
            }
            Error::Database(_) => AthleticStandardError::Database { detail },
            Error::Io(_) => AthleticStandardError::Io { detail },
            Error::Other(_) => AthleticStandardError::Failed { detail },
        }
    }
}

impl From<Failure> for AthleticStandardError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Error(error) => error.into(),
            Failure::Input(detail) => AthleticStandardError::Failed { detail },
            Failure::PackageRepresentation(details) => {
                AthleticStandardError::Refused { detail: json::to_string(&details) }
            }
        }
    }
}

impl From<&athleticstandard::store::migrate::MigrationPreview> for MigrationPreview {
    fn from(preview: &athleticstandard::store::migrate::MigrationPreview) -> Self {
        MigrationPreview {
            migration_needed: preview.migration_needed,
            source_sql_schema_version: preview.source_sql_schema_version,
            target_sql_schema_version: preview.target_sql_schema_version,
            database_id: preview.database_id.clone(),
            planned_steps: preview
                .planned_steps
                .iter()
                .map(|step| MigrationStepPreview {
                    target_sql_schema_version: step.target_sql_schema_version,
                    migration_file: step.migration_file.clone(),
                    description: step.description.clone(),
                })
                .collect(),
            planned_backup_path: preview.planned_backup_path.clone(),
            compatibility_effect: preview.compatibility_effect.clone(),
        }
    }
}

/// How to open a database.
#[derive(Debug, Clone, uniffi::Record)]
pub struct OpenDatabaseOptions {
    /// Open read-only. A read-only open never changes the file.
    #[uniffi(default = false)]
    pub read_only: bool,
    /// Open a database that still needs a migration, to preview or run it.
    #[uniffi(default = false)]
    pub allow_outdated_schema: bool,
    /// Refuse a different database at the same path, for example after the
    /// person replaced the file.
    #[uniffi(default = None)]
    pub expected_database_id: Option<String>,
}

/// Options for a new database. Both are chosen by the library when absent.
#[derive(Debug, Clone, uniffi::Record)]
pub struct CreateDatabaseOptions {
    /// The new database's ID, a UUIDv7.
    #[uniffi(default = None)]
    pub database_id: Option<String>,
    /// When the database was created.
    #[uniffi(default = None)]
    pub created_at: Option<String>,
}

/// What an open handle holds.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DatabaseInfo {
    /// The file's path, with system links resolved.
    pub path: String,
    /// The database's ID.
    pub database_id: String,
    /// Advances once with every committed change.
    pub database_revision: u64,
    /// The Athletic Standard version the database records, such as `3.1.0`.
    pub athleticstandard_version: String,
    /// The SQL schema version: the last migration step applied.
    pub sql_schema_version: u32,
    /// When the database was created.
    pub created_at: String,
    /// False for a read-only open. Writes are refused.
    pub writable: bool,
    /// Notes the store made when it opened the file.
    pub warnings: Vec<String>,
}

/// Which current records to list.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ListRecordsOptions {
    /// One record type. All types when absent.
    #[uniffi(default = None)]
    pub record_type: Option<RecordType>,
    /// Include deleted records.
    #[uniffi(default = false)]
    pub include_deleted: bool,
    /// From 1 to 10,000. The desktop default, 100, when absent.
    #[uniffi(default = None)]
    pub limit: Option<u32>,
}

/// A verified single-file copy of the database (D328).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SavedCopy {
    /// The copy's path.
    pub path: String,
    /// The database's ID, the same as the original's.
    pub database_id: String,
    /// The revision the copy holds.
    pub database_revision: u64,
    /// The number of records in the copy.
    pub record_count: u64,
    /// The SHA-256 of the copy's bytes, as lowercase hexadecimal.
    pub sha256: String,
    /// The copy's size in bytes.
    pub byte_count: u64,
}

/// The output of one operation, and the items it streamed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OperationOutput {
    /// UTF-8 JSON.
    pub output: Vec<u8>,
    /// Each streamed item as UTF-8 JSON, in order.
    pub items: Vec<Vec<u8>>,
}

/// The path with its folder resolved to the real folder. The file name is
/// kept, so a link at the file itself is still refused by the store.
fn resolve(path: &str) -> Result<PathBuf, AthleticStandardError> {
    let path = Path::new(path);
    let name = path
        .file_name()
        .ok_or_else(|| AthleticStandardError::Refused { detail: format!("{} does not name a file", path.display()) })?;
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let folder = std::fs::canonicalize(folder).map_err(Error::from)?;
    Ok(folder.join(name))
}

/// Protocol operations a phone may run on an open database with
/// `run_operation`. They read or edit records, views, and calculations of
/// this one file. Operations that read export folders, prompt a model, or
/// call back to a client are not listed.
const PHONE_OPERATIONS: &[&str] = &[
    "database.metadata",
    "database.check",
    "database.stats",
    "records.write",
    "records.write_changes",
    "records.correct",
    "records.delete",
    "records.read",
    "records.list",
    "records.revisions",
    "records.links",
    "query.measurements",
    "query.series",
    "query.sessions",
    "query.as_of",
    "view.series",
    "view.calendar_range",
    "view.as_of_time",
    "calculate.range",
];

/// Operations that change the file.
const WRITE_OPERATIONS: &[&str] = &["records.write", "records.write_changes", "records.correct", "records.delete"];

/// One open `.ath.sqlite` file.
#[derive(uniffi::Object)]
pub struct Database {
    store: Mutex<Option<Store>>,
}

impl Database {
    fn wrap(store: Store) -> Arc<Self> {
        Arc::new(Database { store: Mutex::new(Some(store)) })
    }

    fn lock(&self) -> MutexGuard<'_, Option<Store>> {
        self.store.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn with_store<T>(
        &self,
        body: impl FnOnce(&mut Option<Store>) -> Result<T, AthleticStandardError>,
    ) -> Result<T, AthleticStandardError> {
        let mut guard = self.lock();
        if guard.is_none() {
            return Err(AthleticStandardError::Closed { detail: "this database was closed".into() });
        }
        body(&mut guard)
    }

    fn operation(&self, name: &str, input: Value) -> Result<LocalOutput, AthleticStandardError> {
        self.with_store(|store| {
            if WRITE_OPERATIONS.contains(&name) && store.as_ref().is_some_and(Store::is_read_only) {
                return Err(AthleticStandardError::Refused {
                    detail: "this database was opened read-only; open it again for writing to change it".into(),
                });
            }
            let output = run_in_process(name, input, store)?;
            if store.is_none() {
                return Err(AthleticStandardError::Closed { detail: "the operation closed the database".into() });
            }
            Ok(output)
        })
    }
}

#[uniffi::export]
impl Database {
    /// Create a new, empty database at `path`. The file must not exist.
    #[uniffi::constructor]
    pub fn create(path: String, options: CreateDatabaseOptions) -> Result<Arc<Self>, AthleticStandardError> {
        let store = Store::create(
            resolve(&path)?,
            CreateOptions { database_id: options.database_id, created_at: options.created_at },
        )?;
        Ok(Database::wrap(store))
    }

    /// Open the database at `path`. A database that needs a migration is
    /// refused with `MigrationRequired` unless `allow_outdated_schema` is set.
    #[uniffi::constructor]
    pub fn open(path: String, options: OpenDatabaseOptions) -> Result<Arc<Self>, AthleticStandardError> {
        let store = Store::open(
            resolve(&path)?,
            OpenOptions { read_only: options.read_only, allow_outdated_schema: options.allow_outdated_schema },
        )?;
        if let Some(expected) = &options.expected_database_id {
            if &store.metadata().database_id != expected {
                let found = store.metadata().database_id.clone();
                store.close()?;
                return Err(AthleticStandardError::Refused {
                    detail: format!(
                        "The database at {path} is not the one expected: database ID {found} differs from {expected}"
                    ),
                });
            }
        }
        if !options.read_only && !options.allow_outdated_schema {
            store.enable_wal()?;
        }
        Ok(Database::wrap(store))
    }

    /// The database's identity, revision, and whether it takes writes.
    pub fn info(&self) -> Result<DatabaseInfo, AthleticStandardError> {
        self.with_store(|store| {
            let store = store.as_mut().expect("checked open");
            if !store.is_read_only() {
                store.reload_metadata()?;
            }
            let metadata = store.metadata().clone();
            Ok(DatabaseInfo {
                path: store.path().display().to_string(),
                database_id: metadata.database_id,
                database_revision: store.database_revision()?,
                athleticstandard_version: metadata.athleticstandard_version,
                sql_schema_version: metadata.sql_schema_version,
                created_at: metadata.created_at,
                writable: !store.is_read_only(),
                warnings: store.warnings.clone(),
            })
        })
    }

    /// The current record with this ID, or `None`.
    pub fn get_record(&self, record_id: String) -> Result<Option<CurrentRecord>, AthleticStandardError> {
        let mut input = json::Map::new();
        input.insert("record_id".into(), Value::String(record_id));
        let output = self.operation("records.read", Value::Object(input))?.output;
        if output.is_null() {
            return Ok(None);
        }
        Ok(Some(CurrentRecord::from_value(&output)?))
    }

    /// Current records in creation order.
    pub fn list_records(&self, options: ListRecordsOptions) -> Result<Vec<CurrentRecord>, AthleticStandardError> {
        let mut input = json::Map::new();
        if let Some(record_type) = options.record_type {
            input.insert("record_type".into(), Value::String(record_type.as_str().into()));
        }
        input.insert("include_deleted".into(), Value::Bool(options.include_deleted));
        if let Some(limit) = options.limit {
            input.insert("limit".into(), Value::from(limit));
        }
        let items = self.operation("records.list", Value::Object(input))?.items;
        Ok(items.iter().map(CurrentRecord::from_value).collect::<Result<_, _>>()?)
    }

    /// Every retained revision of a record, oldest first.
    pub fn record_revisions(&self, record_id: String) -> Result<Vec<RecordRevision>, AthleticStandardError> {
        let mut input = json::Map::new();
        input.insert("record_id".into(), Value::String(record_id));
        let items = self.operation("records.revisions", Value::Object(input))?.items;
        Ok(items.iter().map(RecordRevision::from_value).collect::<Result<_, _>>()?)
    }

    /// Write new records in one change, the npm client's `writeRecords`. A
    /// record in `expected_current_revisions` at another revision refuses the
    /// whole write with `Stale`.
    #[uniffi::method(default(expected_current_revisions = []))]
    pub fn write_records(
        &self,
        records: Vec<NewRecord>,
        expected_current_revisions: Vec<ExpectedRevision>,
    ) -> Result<WrittenRecords, AthleticStandardError> {
        let mut input = json::Map::new();
        input.insert("inputs".into(), Value::Array(records.iter().map(NewRecord::to_input).collect()));
        input.insert(
            "expected_current_revisions".into(),
            Value::Array(expected_current_revisions.iter().map(ExpectedRevision::to_input).collect()),
        );
        let output = self.operation("records.write", Value::Object(input))?.output;
        Ok(WrittenRecords {
            records: records_of(&output["records"])?,
            database_revision: whole(&output, "database_revision"),
        })
    }

    /// Corrections and new records in one change, the npm client's
    /// `writeRecordChanges`. A correction here keeps the record's extensions.
    pub fn write_record_changes(&self, changes: RecordChanges) -> Result<WrittenRecords, AthleticStandardError> {
        let mut input = json::Map::new();
        input.insert(
            "corrections".into(),
            Value::Array(changes.corrections.iter().map(RecordCorrection::to_input).collect()),
        );
        input.insert("records".into(), Value::Array(changes.records.iter().map(NewRecord::to_input).collect()));
        input.insert(
            "expected_current_revisions".into(),
            Value::Array(changes.expected_current_revisions.iter().map(ExpectedRevision::to_input).collect()),
        );
        let output = self.operation("records.write_changes", Value::Object(input))?.output;
        Ok(WrittenRecords {
            records: records_of(&output["records"])?,
            database_revision: whole(&output, "database_revision"),
        })
    }

    /// A new revision of one record, the npm client's `correctRecord`. A
    /// correction whose `expected_revision` is not current is refused with
    /// `Stale` and changes nothing.
    pub fn correct_record(&self, correction: RecordCorrection) -> Result<CorrectedRecord, AthleticStandardError> {
        let output = self.operation("records.correct", correction.to_input())?.output;
        Ok(CorrectedRecord {
            record: CurrentRecord::from_value(&output["record"])?,
            database_revision: whole(&output, "database_revision"),
        })
    }

    /// A normal deletion that keeps history, the npm client's `deleteRecord`.
    pub fn delete_record(&self, deletion: DeleteRequest) -> Result<DeletedRecord, AthleticStandardError> {
        let output = self.operation("records.delete", deletion.to_input())?.output;
        Ok(DeletedRecord {
            record_id: output["record_id"].as_str().unwrap_or_default().to_string(),
            record_revision: whole(&output, "record_revision"),
            database_revision: whole(&output, "database_revision"),
        })
    }

    /// Run a calculation skill on one current record of this file, inside one
    /// read snapshot. The result is the `ath apply --json` object.
    pub fn apply(&self, record_id: String, skill: CalculationSkill) -> Result<ApplyResult, AthleticStandardError> {
        let text = skill.text()?;
        self.with_store(|store| {
            Ok(athleticstandard::calculate::apply_text(store.as_ref().expect("checked open"), &text, &record_id)?)
        })
    }

    /// Run a calculation skill on this file with the options of `ath apply
    /// --set`, inside one read snapshot: a threshold method may run without a
    /// record, and takes `name=value` parameters. Every other skill needs a
    /// record and takes none.
    pub fn apply_with(
        &self,
        record_id: Option<String>,
        skill: CalculationSkill,
        parameters: HashMap<String, String>,
    ) -> Result<ApplyResult, AthleticStandardError> {
        let text = skill.text()?;
        let parameters = crate::calculate::parameters(parameters);
        self.with_store(|store| {
            Ok(athleticstandard::calculate::apply_text_with(
                store.as_ref().expect("checked open"),
                &text,
                record_id.as_deref(),
                &parameters,
            )?)
        })
    }

    /// Run a named range calculation on this file, inside one read snapshot.
    /// The receipt is the `ath calculate --json` object.
    pub fn calculate(&self, request: CalculateOptions) -> Result<CalculationReceipt, AthleticStandardError> {
        self.with_store(|store| {
            Ok(athleticstandard::calculate::calculate_range(store.as_ref().expect("checked open"), &request)?)
        })
    }

    /// Run one of the protocol operations a phone may run on this database,
    /// with the npm client's input and output shapes as UTF-8 JSON.
    pub fn run_operation(&self, name: String, input: Vec<u8>) -> Result<OperationOutput, AthleticStandardError> {
        if !PHONE_OPERATIONS.contains(&name.as_str()) {
            return Err(AthleticStandardError::Refused {
                detail: format!("{name} is not an operation a phone runs on an open database"),
            });
        }
        let input = parse_json(&input)?;
        let output = self.operation(&name, input)?;
        Ok(OperationOutput {
            output: json::to_string(&output.output).into_bytes(),
            items: output.items.iter().map(|item| json::to_string(item).into_bytes()).collect(),
        })
    }

    /// The migration this database needs, as the desktop previews it. Open
    /// with `allow_outdated_schema` to read it.
    pub fn migration_preview(&self) -> Result<MigrationPreview, AthleticStandardError> {
        self.with_store(|store| {
            let preview =
                athleticstandard::store::migrate::migration_preview(store.as_ref().expect("checked open"), None)?;
            Ok((&preview).into())
        })
    }

    /// Make a verified backup at `backup_path`, then apply every pending
    /// migration step in one transaction. The desktop rules apply: no backup,
    /// no migration.
    pub fn migrate(&self, backup_path: String) -> Result<MigrationResult, AthleticStandardError> {
        self.with_store(|store| {
            let store = store.as_mut().expect("checked open");
            let options = athleticstandard::store::migrate::MigrationOptions {
                backup_path: Some(resolve(&backup_path)?),
                now_millis: None,
            };
            let result = athleticstandard::store::migrate::execute_confirmed_migration(store, &options)?;
            Ok(MigrationResult {
                backup_path: result.backup_path.clone(),
                migrated: result.migrated,
                preview: (&result.preview).into(),
            })
        })
    }

    /// Write a verified single-file copy to `destination`, which must not
    /// exist (D328). Committed edits still in SQLite's companion log are in
    /// the copy. Attachment files are not: use a package export for them.
    pub fn save_copy(&self, destination: String) -> Result<SavedCopy, AthleticStandardError> {
        self.with_store(|store| {
            let destination = resolve(&destination)?;
            let verified = store.as_ref().expect("checked open").create_verified_backup(&destination)?;
            let (sha256, byte_count) = file_digest(&verified.path)?;
            Ok(SavedCopy {
                path: verified.path.display().to_string(),
                database_id: verified.database_id,
                database_revision: verified.database_revision,
                record_count: verified.record_count,
                sha256,
                byte_count,
            })
        })
    }

    /// Close the database. Committed edits are in the file; the companion
    /// log is checkpointed. Later calls are refused with `Closed`.
    pub fn close(&self) -> Result<(), AthleticStandardError> {
        let store = self.lock().take();
        match store {
            Some(store) => Ok(store.close()?),
            None => Ok(()),
        }
    }

    /// True after `close`.
    pub fn is_closed(&self) -> bool {
        self.lock().is_none()
    }
}

/// The SHA-256 of a file as lowercase hexadecimal, and its length. Apps use
/// it to tell whether a picked document changed since it was copied (D328).
#[uniffi::export]
pub fn file_sha256(path: String) -> Result<String, AthleticStandardError> {
    Ok(file_digest(Path::new(&path))?.0)
}

fn file_digest(path: &Path) -> Result<(String, u64), AthleticStandardError> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(Error::from)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer).map_err(Error::from)?;
        if read == 0 {
            break;
        }
        total += read as u64;
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    Ok((digest.iter().map(|byte| format!("{byte:02x}")).collect(), total))
}
