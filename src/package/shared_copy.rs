//! Shared copies: the records one recipient may see, filtered (D362).
//!
//! `ath export <folder> --share <access file>` writes `shared-copy.json`: the
//! current records an access description allows, each passed through the same
//! filter the host uses (D340). A shared copy is not a package. It holds no
//! history, no measurement series, and no attachment files, and a filtered
//! record can lack fields the full record requires, so `ath import` refuses it.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::access::{AccessDescription, Filter, RecordLookup};
use crate::error::{Error, Result};
use crate::json::{self, Map, Value};
use crate::store::Store;

/// The key that marks a shared copy. `ath import` refuses a file that has it.
pub const SHARED_COPY_KEY: &str = "athleticstandard_shared_copy";

/// The file a shared copy is written to inside the folder.
pub const SHARED_COPY_DOCUMENT: &str = "shared-copy.json";

/// What `ath export --share` wrote.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SharedCopyResult {
    pub path: String,
    pub database_id: String,
    pub database_revision: u64,
    pub record_count: usize,
}

/// Current records read from the store by ID, for the filter's links and
/// inputs.
struct StoreLookup<'a> {
    store: &'a Store,
}

impl RecordLookup for StoreLookup<'_> {
    fn current(&self, record_id: &str) -> Option<Value> {
        self.store.get_record(record_id).ok().flatten().map(|record| record.to_value())
    }
}

/// The current records of `store` that `access` may see at `now`, filtered,
/// in record ID order. Measurement samples and recording readings are not
/// included: a shared copy holds records, and readings stay with the host's
/// recording routes.
pub fn shared_records(store: &Store, access: &AccessDescription, now: &str) -> Result<Vec<Value>> {
    access.check().map_err(Error::refused)?;
    let lookup = StoreLookup { store };
    let filter = Filter::new(access, now, &lookup);
    let mut statement = store.connection().prepare(
        "SELECT records.record_id FROM records WHERE records.record_type <> 'measurement_sample' ORDER BY records.record_id",
    )?;
    let ids: Vec<String> =
        statement.query_map([], |row| row.get::<_, String>(0))?.collect::<std::result::Result<_, _>>()?;
    let mut records = Vec::new();
    for id in ids {
        if let Some(record) = store.get_record(&id)? {
            if let Some(shown) = filter.record(&record.to_value()) {
                records.push(shown);
            }
        }
    }
    Ok(records)
}

/// Read an access description from a JSON file.
pub fn read_access_file(path: &Path) -> Result<AccessDescription> {
    let text = fs::read_to_string(path)
        .map_err(|error| Error::refused(format!("cannot read the access file {}: {error}", path.display())))?;
    let value = json::parse(&text).map_err(|error| Error::refused(format!("the access file is not JSON: {error}")))?;
    crate::model::schema::decode::<AccessDescription>(&value)
        .map_err(|error| Error::refused(format!("the access file is not an access description: {error}")))
}

/// Write a shared copy into a new folder.
pub fn write_shared_copy(
    store: &Store,
    directory: &Path,
    access: &AccessDescription,
    now: &str,
) -> Result<SharedCopyResult> {
    if directory.exists() {
        return Err(Error::refused(format!("{} already exists; name a new folder", directory.display())));
    }
    let records = shared_records(store, access, now)?;
    let database_id = store.metadata().database_id.clone();
    let database_revision = store.database_revision()?;
    let mut document = Map::new();
    document.insert(SHARED_COPY_KEY.into(), Value::String(crate::model::package::ATHLETIC_STANDARD_VERSION.into()));
    document.insert("database_id".into(), Value::String(database_id.clone()));
    document.insert("database_revision".into(), Value::from(database_revision));
    document.insert("made_at".into(), Value::String(now.to_string()));
    document.insert("access".into(), json::to_value(access));
    let count = records.len();
    document.insert("records".into(), Value::Array(records));
    fs::create_dir_all(directory)?;
    let path: PathBuf = directory.join(SHARED_COPY_DOCUMENT);
    // The marker comes first, so `ath import` finds it in the file's first line.
    fs::write(&path, json::to_pretty(&Value::Object(document)))?;
    Ok(SharedCopyResult { path: path.display().to_string(), database_id, database_revision, record_count: count })
}

/// Whether a JSON value is a shared copy.
pub fn is_shared_copy(value: &Value) -> bool {
    value.get(SHARED_COPY_KEY).is_some()
}
