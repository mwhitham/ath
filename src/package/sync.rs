//! Keeping two copies of one record in step (D313).
//!
//! A sync moves complete record histories between a host and a local copy of the
//! same database, as partial packages (`ExportOptions::records`). Both sides
//! merge with the package rule, so they end with the same revisions, the same
//! times, and the same authors.
//!
//! [`merge_changes`] merges one partial package into a store. Merge already adds
//! new records and the later revisions of a record whose history here is the
//! start of the incoming one. This module adds what a sync also needs:
//!
//! - an incoming erasure erases the record here first, with the same time and
//!   reason, so the erasure marker then matches;
//! - an incoming deletion of a record that is not deleted here, at the same
//!   revision, deletes it here with the same time and actor;
//! - a record that is further on here than in the package keeps its own history.
//!   Its changes have not reached the other copy yet;
//! - a record changed on both copies is a conflict. A host refuses the whole
//!   package. A local copy holds the record as it is and reports it; the person
//!   then chooses with [`resolve_held`] (D91: a merge never chooses a conflict).

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use super::conflicts::ConflictChoice;
use super::erase::{erase_record, preview_erasure};
use super::load::{load_package, LoadedPackage};
use super::restore::{apply_package_import, preview_package_import, PackageImportResolution};
use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::model::*;
use crate::store::{encode, read, Changes, Deletion, Store};

/// What to do with a record that changed on both copies.
#[derive(Debug, Clone)]
pub enum OnConflict {
    /// Refuse the whole package and change nothing. A host does this, so a
    /// person's change is never lost on the copy others read.
    Refuse,
    /// Leave the record here as it is, merge everything else, and report the
    /// record. A local copy does this, and keeps the package so the person can
    /// choose later with [`resolve_held`].
    Hold,
}

/// Which version of a held record to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The other copy's history, as it is. This copy's own changes are dropped.
    Theirs,
    /// The other copy's history, then this copy's version as a new revision on
    /// top, so both versions stay in the history.
    Mine,
}

/// What a merge did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SyncMerge {
    pub added: u64,
    pub changed: u64,
    pub deleted: Vec<String>,
    pub erased: Vec<String>,
    /// Records further on here than in the package. Their changes are still to
    /// be sent.
    pub kept_here: Vec<String>,
    /// Records changed on both copies, held as they are here.
    pub conflicts: Vec<String>,
}

/// The records changed after `revision`, from this database's change log, or
/// `None` when the log no longer reaches back that far.
pub fn records_changed_since(store: &Store, revision: u64) -> Result<Option<BTreeSet<String>>> {
    let changes = store.changes_since(revision)?;
    if !changes.complete {
        return Ok(None);
    }
    Ok(Some(changes.changes.into_iter().map(|change| change.record_id).collect()))
}

enum Plan {
    /// Merge takes it: new here, the same, or further on in the package.
    Take,
    /// Further on here; keep this history.
    KeepHere,
    /// Delete it here as the package did.
    Delete(RecordDeletion),
    /// Changed on both copies. The first `shared` revisions are the same.
    Conflict { shared: u64 },
}

fn deletion_here(connection: &rusqlite::Connection, record_id: &str) -> Result<Option<RecordDeletion>> {
    let row: Option<(i64, String, String)> = connection
        .query_row(
            "SELECT record_revision, deleted_at, deleted_by_json FROM record_deletions WHERE record_id = ?1",
            [record_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    row.map(|(revision, deleted_at, deleted_by)| {
        let mut map = json::Map::new();
        map.insert("record_id".into(), Value::String(record_id.to_string()));
        map.insert("record_revision".into(), Value::from(revision));
        map.insert("deleted_at".into(), Value::String(deleted_at));
        map.insert("deleted_by".into(), json::parse(&deleted_by).map_err(|error| Error::other(error.to_string()))?);
        Ok(crate::model::schema::from_checked_value::<RecordDeletion>(&Value::Object(map))?)
    })
    .transpose()
}

fn same_deletion(left: &RecordDeletion, right: &RecordDeletion) -> bool {
    json::semantic_eq(&json::to_value(left), &json::to_value(right))
}

fn plan_for(
    connection: &rusqlite::Connection,
    record_id: &str,
    incoming: &[&RecordRevision],
    incoming_deletion: Option<&RecordDeletion>,
) -> Result<Plan> {
    let local = read::revisions(connection, record_id)?;
    if local.is_empty() {
        return Ok(Plan::Take);
    }
    let shared = local
        .iter()
        .zip(incoming)
        .take_while(|(here, there)| json::semantic_eq(&here.to_value(), &there.to_value()))
        .count();
    let local_deletion = deletion_here(connection, record_id)?;
    let (here, there) = (local.len(), incoming.len());
    Ok(if shared == here && shared == there {
        match (&local_deletion, incoming_deletion) {
            (None, None) => Plan::Take,
            (Some(a), Some(b)) if same_deletion(a, b) => Plan::Take,
            (None, Some(deletion)) => Plan::Delete(deletion.clone()),
            (Some(_), None) => Plan::KeepHere,
            (Some(_), Some(_)) => Plan::Conflict { shared: shared as u64 },
        }
    } else if shared == here {
        if local_deletion.is_some() {
            Plan::Conflict { shared: shared as u64 }
        } else {
            Plan::Take
        }
    } else if shared == there {
        if incoming_deletion.is_some() {
            Plan::Conflict { shared: shared as u64 }
        } else {
            Plan::KeepHere
        }
    } else {
        Plan::Conflict { shared: shared as u64 }
    })
}

/// This copy's version of a held record: what is here now, and every revision
/// and deletion the other copy does not have. It is written to a file before
/// [`resolve_held`] changes anything, so a failure cannot lose it.
fn own_version(connection: &rusqlite::Connection, record_id: &str, shared: u64) -> Result<Value> {
    let current = read::get_record(connection, record_id)?
        .ok_or_else(|| Error::other(format!("record {record_id} disappeared during a sync")))?;
    let revisions: Vec<Value> = read::revisions(connection, record_id)?
        .into_iter()
        .filter(|revision| revision.revision > shared)
        .map(|revision| revision.to_value())
        .collect();
    let mut map = json::Map::new();
    map.insert("record_id".into(), Value::String(record_id.into()));
    map.insert(
        "explanation".into(),
        Value::String(
            "This record changed on both copies. This file holds this copy's version, saved while the choice was made."
                .into(),
        ),
    );
    map.insert("current_record".into(), current.to_value());
    map.insert("revisions_not_kept".into(), Value::Array(revisions));
    if let Some(deletion) = deletion_here(connection, record_id)? {
        map.insert("deletion_not_kept".into(), json::to_value(&deletion));
    }
    Ok(Value::Object(map))
}

/// Remove this copy's revisions after the first `shared`, and its deletion, so
/// the record's history here is the start of the incoming one.
fn keep_shared_history(store: &mut Store, record_id: &str, shared: u64) -> Result<()> {
    if shared == 0 {
        return Err(Error::refused(format!(
            "record {record_id} has a different first revision on each copy; the copies are not of one record"
        )));
    }
    let layout = store.layout();
    store.transaction(|tx| {
        let revisions = read::revisions(tx, record_id)?;
        let kept = revisions
            .iter()
            .find(|revision| revision.revision == shared)
            .ok_or_else(|| Error::other(format!("record {record_id} has no revision {shared}")))?;
        tx.execute("DELETE FROM record_deletions WHERE record_id = ?1", [record_id])?;
        tx.execute("UPDATE records SET current_revision = ?1, is_deleted = 0 WHERE record_id = ?2", params![
            shared as i64,
            record_id
        ])?;
        if layout.has_table("device_recording_blocks") {
            tx.execute(
                "DELETE FROM device_recording_blocks WHERE recording_id = ?1 AND valid_from_revision > ?2",
                params![record_id, shared as i64],
            )?;
            tx.execute(
                "UPDATE device_recording_blocks SET valid_to_revision = NULL WHERE recording_id = ?1 AND valid_to_revision > ?2",
                params![record_id, shared as i64],
            )?;
        }
        tx.execute("DELETE FROM record_revisions WHERE record_id = ?1 AND revision > ?2", params![
            record_id,
            shared as i64
        ])?;
        encode::write_current_state(tx, layout, record_id, &kept.data, &kept.data.to_json())?;
        tx.execute("UPDATE database_state SET current_revision = current_revision + 1 WHERE singleton_id = 1", [])?;
        Ok(())
    })
}

/// Merge a partial package from the same database into `store` (D313).
pub fn merge_changes(store: &mut Store, package: &Path, on_conflict: &OnConflict) -> Result<SyncMerge> {
    let loaded: LoadedPackage = load_package(package)?;
    let database_id: String = store.connection().query_row(
        "SELECT database_id FROM database_metadata WHERE singleton_id = 1",
        [],
        |row| row.get(0),
    )?;
    if loaded.database_id != database_id {
        return Err(Error::refused(format!(
            "This package comes from database {}, not this record's database {database_id}",
            loaded.database_id
        )));
    }
    let mut outcome = SyncMerge::default();

    // Plan every record first, so a host refuses before it changes anything.
    let mut incoming: HashMap<&str, Vec<&RecordRevision>> = HashMap::new();
    for revision in &loaded.revisions {
        incoming.entry(revision.record_id.as_str()).or_default().push(revision);
    }
    let deletions: HashMap<&str, &RecordDeletion> =
        loaded.deletions.iter().map(|deletion| (deletion.record_id.as_str(), deletion)).collect();
    let erased: BTreeSet<&str> = loaded.erasure_markers.iter().map(|marker| marker.record_id.as_str()).collect();
    let mut plans = Vec::new();
    for record in loaded.records.iter().filter(|record| !erased.contains(record.record_id.as_str())) {
        let id = record.record_id.as_str();
        let revisions = incoming.get(id).map(Vec::as_slice).unwrap_or_default();
        plans.push((id.to_string(), plan_for(store.connection(), id, revisions, deletions.get(id).copied())?));
    }
    let conflicting: Vec<&str> =
        plans.iter().filter(|(_, plan)| matches!(plan, Plan::Conflict { .. })).map(|(id, _)| id.as_str()).collect();
    if matches!(on_conflict, OnConflict::Refuse) && !conflicting.is_empty() {
        return Err(Error::stale(format!(
            "These records changed on both copies: {}. Get the other copy's changes first, then send yours again",
            conflicting.join(", ")
        )));
    }

    // Erasures first, as the other copy made them.
    for marker in &loaded.erasure_markers {
        let here: Option<(String, String)> = store
            .connection()
            .query_row(
                "SELECT erased_at, reason_code FROM record_erasure_markers WHERE record_id = ?1",
                [&marker.record_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if here.is_some() {
            continue;
        }
        if let Some(record) = store.get_record(&marker.record_id)? {
            let preview = preview_erasure(store, &marker.record_id, record.current_revision)?;
            erase_record(store, &preview, marker.reason_code, Some(&marker.erased_at))?;
            outcome.erased.push(marker.record_id.clone());
        }
    }

    // Then deletions, conflicts, and records further on here.
    let mut resolutions = Vec::new();
    for (record_id, plan) in plans {
        match plan {
            Plan::Take => {}
            Plan::KeepHere => {
                resolutions
                    .push(PackageImportResolution { record_id: record_id.clone(), choice: ConflictChoice::Local });
                outcome.kept_here.push(record_id);
            }
            Plan::Delete(deletion) => {
                let current = store
                    .get_record(&record_id)?
                    .ok_or_else(|| Error::other(format!("record {record_id} disappeared during a sync")))?;
                store.apply(Changes {
                    deletions: vec![Deletion {
                        record_id: record_id.clone(),
                        expected_revision: current.current_revision,
                        deleted_by: deletion.deleted_by.clone(),
                        deleted_at: Some(deletion.deleted_at.clone()),
                    }],
                    ..Changes::default()
                })?;
                outcome.deleted.push(record_id);
            }
            Plan::Conflict { .. } => {
                resolutions
                    .push(PackageImportResolution { record_id: record_id.clone(), choice: ConflictChoice::Local });
                outcome.conflicts.push(record_id);
            }
        }
    }

    let preview = preview_package_import(store, package)?;
    let kept: BTreeSet<&str> = outcome.kept_here.iter().chain(&outcome.conflicts).map(String::as_str).collect();
    if let Some(conflict) =
        preview.conflicts.iter().find(|conflict| conflict.record_id.as_deref().is_none_or(|id| !kept.contains(id)))
    {
        return Err(Error::refused(format!(
            "{}{}",
            conflict.record_id.as_deref().map(|id| format!("record {id}: ")).unwrap_or_default(),
            conflict.message
        )));
    }
    outcome.added = preview.new_record_count;
    outcome.changed = preview.changed_record_count;
    if preview.new_record_count + preview.changed_record_count > 0 {
        apply_package_import(store, &preview, &resolutions)?;
    }
    Ok(outcome)
}

/// Settle a record that [`merge_changes`] held, with the package it came in.
///
/// Both choices first make this copy's history the start of the other copy's,
/// and merge the package. With [`Keep::Mine`], this copy's version is then
/// written as a new revision, or its deletion made again, and goes to the
/// other copy at the next sync. This copy's version is saved beside the package
/// as `mine-<record_id>.json` until the choice is complete.
pub fn resolve_held(store: &mut Store, package: &Path, record_id: &str, keep: Keep) -> Result<SyncMerge> {
    let loaded = load_package(package)?;
    let revisions: Vec<&RecordRevision> =
        loaded.revisions.iter().filter(|revision| revision.record_id == record_id).collect();
    let deletion = loaded.deletions.iter().find(|deletion| deletion.record_id == record_id);
    let Plan::Conflict { shared } = plan_for(store.connection(), record_id, &revisions, deletion)? else {
        return Err(Error::refused(format!("record {record_id} is not held: it changed on only one copy")));
    };
    let mine = store.get_record(record_id)?.ok_or_else(|| Error::other(format!("record {record_id} is missing")))?;
    let saved = package.with_file_name(format!("mine-{record_id}.json"));
    crate::files::durable::write_owner_only_durable(
        &saved,
        json::to_deterministic_pretty(&own_version(store.connection(), record_id, shared)?).as_bytes(),
    )?;
    keep_shared_history(store, record_id, shared)?;
    let merged = merge_changes(store, package, &OnConflict::Hold)?;
    if keep == Keep::Mine {
        let theirs =
            store.get_record(record_id)?.ok_or_else(|| Error::other(format!("record {record_id} is missing")))?;
        match (mine.is_deleted, theirs.is_deleted) {
            (true, false) => {
                store.apply(Changes {
                    deletions: vec![Deletion {
                        record_id: record_id.into(),
                        expected_revision: theirs.current_revision,
                        deleted_by: RecordActor::Athlete,
                        deleted_at: None,
                    }],
                    ..Changes::default()
                })?;
            }
            (false, true) => {
                return Err(Error::refused(format!(
                    "The other copy deleted record {record_id}, and a deleted record cannot be restored. Your version is saved in {}; log it again as a new record",
                    saved.display()
                )));
            }
            _ if !json::semantic_eq(&mine.data.to_value(), &theirs.data.to_value()) => {
                store.apply(Changes {
                    corrections: vec![crate::store::Correction {
                        record_id: record_id.into(),
                        expected_revision: theirs.current_revision,
                        data: mine.data.clone(),
                        extensions: crate::store::ExtensionsUpdate::Keep,
                        changed_by: RecordActor::Athlete,
                        became_known_at: None,
                        became_known_at_basis: BecameKnownAtBasis::LocalWrite,
                        stale_style: crate::store::write::StaleStyle::Revision,
                    }],
                    ..Changes::default()
                })?;
            }
            _ => {}
        }
    }
    let _ = std::fs::remove_file(&saved);
    Ok(merged)
}
