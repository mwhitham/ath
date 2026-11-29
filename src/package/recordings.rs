//! Device recording files in a package (3.0.0 spec section 4.7, D305).
//!
//! The record and revisions of a `device_recording` are in the main document,
//! like any record. Every version of every block is in one file per
//! recording, `recordings/<record-id>.ath-recording.json`:
//!
//! ```json
//! { "athleticstandard_version": "3.0.0",
//!   "blocks": [ { "part": 0, "reading_count": 300, "readings_json": "...",
//!                 "sha256": "...", "valid_from_revision": 1,
//!                 "valid_to_revision": null, "window_index": 0 } ],
//!   "recording_id": "..." }
//! ```
//!
//! `readings_json` is the stored text of the block's readings, so its
//! fingerprint can be checked byte for byte. The manifest lists each file with
//! its hash. A restore checks that every revision of the recording names
//! blocks the file holds, at the revisions it says, and that every block in the
//! file is used by a revision.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, Transaction};

use crate::error::{Error, Result};
use crate::files::durable;
use crate::json::{self, Map, Value};
use crate::model::*;
use crate::store::recording::{all_blocks, insert_stored, StoredBlock};

pub const RECORDING_DIRECTORY: &str = "recordings";

/// The package path of a recording's block file.
pub fn recording_file(record_id: &str) -> String {
    format!("{RECORDING_DIRECTORY}/{record_id}.ath-recording.json")
}

/// Write one file per recording. Returns `(path, sha256, byte count)` for the manifest.
pub(crate) fn write_recording_files(connection: &Connection, staging: &Path) -> Result<Vec<(String, String, u64)>> {
    let mut statement = connection.prepare("SELECT record_id FROM device_recordings ORDER BY record_id")?;
    let ids: Vec<String> = statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    std::fs::create_dir_all(staging.join(RECORDING_DIRECTORY))?;
    let mut out = Vec::new();
    for id in ids {
        let blocks: Vec<Value> = all_blocks(connection, &id)?
            .into_iter()
            .map(|block| {
                let mut map = Map::new();
                map.insert("part".into(), Value::from(block.part));
                map.insert("reading_count".into(), Value::from(block.reading_count));
                map.insert("readings_json".into(), Value::String(block.readings_json));
                map.insert("sha256".into(), Value::String(block.sha256));
                map.insert("valid_from_revision".into(), Value::from(block.valid_from_revision));
                map.insert("valid_to_revision".into(), block.valid_to_revision.map_or(Value::Null, Value::from));
                map.insert("window_index".into(), Value::from(block.window_index));
                Value::Object(map)
            })
            .collect();
        let mut document = Map::new();
        document.insert("athleticstandard_version".into(), Value::String(ATHLETIC_STANDARD_VERSION.into()));
        document.insert("blocks".into(), Value::Array(blocks));
        document.insert("recording_id".into(), Value::String(id.clone()));
        let text = json::to_deterministic_pretty(&Value::Object(document));
        let relative = recording_file(&id);
        durable::write_owner_only_durable(&staging.join(&relative), text.as_bytes())?;
        out.push((relative, durable::sha256_hex(text.as_bytes()), text.len() as u64));
    }
    Ok(out)
}

fn number(block: &Value, key: &str) -> Result<u64> {
    block.get(key).and_then(Value::as_u64).ok_or_else(|| Error::refused(format!("a recording block needs {key}")))
}

/// Read and check one recording file against the recording's revisions.
pub(crate) fn read_recording_file(
    path: &Path,
    record_id: &str,
    revisions: &[&RecordRevision],
) -> Result<Vec<StoredBlock>> {
    let text = std::fs::read_to_string(path)?;
    let value = json::parse(&text).map_err(|error| Error::refused(format!("{}: {}", path.display(), error.message)))?;
    let Value::Object(map) = &value else { return Err(Error::refused("a recording file is a JSON object")) };
    let keys: Vec<&str> = map.keys().map(String::as_str).collect();
    if keys != ["athleticstandard_version", "blocks", "recording_id"] {
        return Err(Error::refused(format!(
            "{}: a recording file has exactly athleticstandard_version, blocks, and recording_id",
            path.display()
        )));
    }
    if map["recording_id"].as_str() != Some(record_id) {
        return Err(Error::refused(format!("{}: names another recording", path.display())));
    }
    let version = map["athleticstandard_version"].as_str().unwrap_or_default();
    if RecordFormatVersion::parse(version).is_none_or(|version| version < RecordFormatVersion::V3_0_0) {
        return Err(Error::refused(format!(
            "{}: a recording file needs Athletic Standard 3.0.0 or later",
            path.display()
        )));
    }
    let mut blocks = Vec::new();
    for block in map["blocks"].as_array().ok_or_else(|| Error::refused("blocks is an array"))? {
        let valid_to = match block.get("valid_to_revision") {
            Some(Value::Null) => None,
            Some(value) => {
                Some(value.as_u64().ok_or_else(|| Error::refused("valid_to_revision is a revision or null"))?)
            }
            None => return Err(Error::refused("a recording block needs valid_to_revision")),
        };
        blocks.push(StoredBlock {
            window_index: number(block, "window_index")?,
            part: number(block, "part")?,
            valid_from_revision: number(block, "valid_from_revision")?,
            valid_to_revision: valid_to,
            reading_count: number(block, "reading_count")?,
            sha256: block.get("sha256").and_then(Value::as_str).unwrap_or_default().to_string(),
            readings_json: block.get("readings_json").and_then(Value::as_str).unwrap_or_default().to_string(),
        });
    }
    // Every revision names blocks the file holds at that revision, and every
    // block is used by some revision.
    let mut used = vec![false; blocks.len()];
    for revision in revisions {
        let RecordData::DeviceRecording(data) = &revision.data else { continue };
        for listed in &data.blocks {
            let found = blocks.iter().position(|block| {
                block.window_index == listed.window_index
                    && block.part == listed.part
                    && block.valid_from_revision == listed.version
                    && block.sha256 == listed.sha256
                    && block.valid_from_revision <= revision.revision
                    && block.valid_to_revision.is_none_or(|to| to > revision.revision)
            });
            match found {
                Some(index) => used[index] = true,
                None => {
                    return Err(Error::refused(format!(
                        "recording {record_id} revision {} names block {}.{} version {}, which its file does not hold",
                        revision.revision, listed.window_index, listed.part, listed.version
                    )))
                }
            }
        }
    }
    if let Some(index) = used.iter().position(|used| !used) {
        return Err(Error::refused(format!(
            "recording {record_id} file holds block {}.{} version {}, which no revision uses",
            blocks[index].window_index, blocks[index].part, blocks[index].valid_from_revision
        )));
    }
    Ok(blocks)
}

/// The block files of the recordings in a package, checked.
pub(crate) fn recording_paths(
    source_directory: &Path,
    records: &[CurrentRecord],
) -> Result<Vec<(String, PathBuf, String, u64)>> {
    let mut out = Vec::new();
    for record in records {
        if record.record_type() != RecordType::DeviceRecording {
            continue;
        }
        let relative = recording_file(&record.record_id);
        let path = source_directory.join(&relative);
        let bytes =
            std::fs::read(&path).map_err(|_| Error::refused(format!("the recording file is missing: {relative}")))?;
        out.push((record.record_id.clone(), path, durable::sha256_hex(&bytes), bytes.len() as u64));
    }
    Ok(out)
}

/// Write the blocks of every recording in a package.
pub(crate) fn restore_blocks(
    tx: &Transaction<'_>,
    records: &[CurrentRecord],
    revisions: &[RecordRevision],
    files: &std::collections::BTreeMap<String, PathBuf>,
    merge: bool,
) -> Result<()> {
    for record in records {
        let RecordData::DeviceRecording(data) = &record.data else { continue };
        let path = files.get(&record.record_id).ok_or_else(|| Error::refused("a recording file is missing"))?;
        let own: Vec<&RecordRevision> =
            revisions.iter().filter(|revision| revision.record_id == record.record_id).collect();
        let blocks = read_recording_file(path, &record.record_id, &own)?;
        let start_ms = time::parse_utc_timestamp(&data.start_at).unwrap_or_default();
        for block in &blocks {
            // Each revision of a recording names its own start; a block is
            // placed in time by the start of the revision that wrote it.
            let block_start = own
                .iter()
                .find(|revision| revision.revision == block.valid_from_revision)
                .and_then(|revision| match &revision.data {
                    RecordData::DeviceRecording(data) => time::parse_utc_timestamp(&data.start_at),
                    _ => None,
                })
                .unwrap_or(start_ms);
            if merge {
                let exists: bool = tx.query_row(
                    "SELECT EXISTS (SELECT 1 FROM device_recording_blocks WHERE recording_id = ?1 AND window_index = ?2
                       AND part = ?3 AND valid_from_revision = ?4)",
                    rusqlite::params![
                        record.record_id,
                        block.window_index as i64,
                        block.part as i64,
                        block.valid_from_revision as i64
                    ],
                    |row| row.get(0),
                )?;
                if exists {
                    tx.execute(
                        "UPDATE device_recording_blocks SET valid_to_revision = ?5 WHERE recording_id = ?1 AND window_index = ?2
                           AND part = ?3 AND valid_from_revision = ?4 AND valid_to_revision IS NULL AND ?5 IS NOT NULL",
                        rusqlite::params![
                            record.record_id,
                            block.window_index as i64,
                            block.part as i64,
                            block.valid_from_revision as i64,
                            block.valid_to_revision.map(|value| value as i64)
                        ],
                    )?;
                    continue;
                }
            }
            insert_stored(tx, &record.record_id, data.quantity, block_start, block)?;
        }
    }
    Ok(())
}
