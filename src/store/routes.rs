//! Moving routes stored inside workouts into recordings (D350).
//!
//! `workout_session.route` stays in the format, so every older file, package,
//! and database stays valid. `ath` never leaves a current workout holding it.
//! [`move_routes`] moves the route of each current, not deleted workout in
//! scope into a `position` recording linked to it, with `altitude`, `speed`,
//! and `distance` recordings when the points carry them, as the readers write
//! them (D349). It then saves a new workout revision without `route`. Earlier
//! revisions keep their points as history, and a deleted workout keeps its
//! route. Three places call it, so a route moves the same way from each:
//!
//! - migration step 10, for every stored workout;
//! - a package import, after the restore or merge, for every workout;
//! - every write, for the workouts it saved with `route`, in the same
//!   transaction. The protocol's `records.write` and the host's record routes
//!   write through it too.
//!
//! The recordings get the import keys the readers write, one for each of the
//! workout's import keys, so importing the same file again finds them. The new
//! records and revision are written by the `ath` tool as a local write.

use rusqlite::{params, OptionalExtension, Transaction};

use athleticstandard_core::route::{plan_recordings, recording_import_key, RoutePoint, RouteRecordingBase};

use super::encode::Layout;
use super::recording::RecordingReadings;
use super::write::{self, Changes, Correction, ExtensionsUpdate, NewRecord, StaleStyle};
use crate::error::Result;
use crate::model::*;

/// The SQL schema step from which routes live in recordings.
pub const ROUTES_AS_RECORDINGS_STEP: u32 = 10;

/// Which workouts a move looks at.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Scope<'a> {
    /// Every current, not deleted workout.
    All,
    /// These workouts, when they are current and not deleted.
    Only(&'a [String]),
}

/// The actor of a move: the `ath` tool.
fn actor() -> RecordActor {
    RecordActor::Tool { tool: "ath".into(), tool_version: ATHLETIC_STANDARD_VERSION.into() }
}

/// The current, not deleted workouts in scope whose current revision has
/// `route`, in the order they were created.
fn workouts_with_routes(tx: &Transaction<'_>, scope: Scope<'_>) -> Result<Vec<String>> {
    const SQL: &str = "SELECT records.record_id FROM records
          JOIN record_revisions
            ON record_revisions.record_id = records.record_id
           AND record_revisions.revision = records.current_revision
         WHERE records.record_type = 'workout_session'
           AND records.is_deleted = 0
           AND json_type(record_revisions.record_json, '$.route') IS NOT NULL";
    match scope {
        Scope::All => {
            let mut statement = tx.prepare(&format!("{SQL} ORDER BY records.created_at, records.record_id"))?;
            let ids = statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
            Ok(ids)
        }
        Scope::Only(ids) => {
            let mut statement = tx.prepare_cached(&format!("{SQL} AND records.record_id = ?1"))?;
            let mut out = Vec::new();
            for id in ids {
                if statement.exists([id])? && !out.contains(id) {
                    out.push(id.clone());
                }
            }
            Ok(out)
        }
    }
}

/// Move the routes of the workouts in scope into recordings. Returns the
/// records written: each workout's new revision, then its recordings. A
/// database before step 10 keeps routes where they are.
pub(crate) fn move_routes(tx: &Transaction<'_>, layout: Layout, scope: Scope<'_>) -> Result<Vec<CurrentRecord>> {
    if layout.sql_schema_version < ROUTES_AS_RECORDINGS_STEP {
        return Ok(Vec::new());
    }
    let mut written = Vec::new();
    for workout_id in workouts_with_routes(tx, scope)? {
        written.extend(move_one(tx, layout, &workout_id)?);
    }
    Ok(written)
}

fn move_one(tx: &Transaction<'_>, layout: Layout, workout_id: &str) -> Result<Vec<CurrentRecord>> {
    let Some(current) = super::read::get_record(tx, workout_id)? else { return Ok(Vec::new()) };
    let RecordData::WorkoutSession(mut workout) = current.data else { return Ok(Vec::new()) };
    let Some(route) = workout.route.take() else { return Ok(Vec::new()) };
    // The new revision cannot be known before the one it follows.
    let known: String = tx.query_row(
        "SELECT became_known_at FROM record_revisions WHERE record_id = ?1 AND revision = ?2",
        params![workout_id, current.current_revision as i64],
        |row| row.get(0),
    )?;
    let now = time::now_utc();
    let at = if time::parse_utc_timestamp(&known) > time::parse_utc_timestamp(&now) { known } else { now };
    let base = RouteRecordingBase {
        source_id: workout.source_id.clone(),
        received_at: workout.received_at.clone(),
        received_at_basis: workout.received_at_basis,
        value_basis: workout.field_basis.as_ref().and_then(|basis| basis.value),
        workout_session_id: workout_id.to_string(),
    };
    let points: Vec<RoutePoint> = route.iter().filter_map(RoutePoint::from_stored).collect();
    let workout_keys: Vec<(String, String, String)> = tx
        .prepare_cached(
            "SELECT match_key_method, match_key, imported_at FROM record_import_keys
              WHERE record_id = ?1 ORDER BY match_key_method, match_key",
        )?
        .query_map([workout_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changes = Changes {
        corrections: vec![Correction {
            record_id: workout_id.to_string(),
            expected_revision: current.current_revision,
            data: RecordData::WorkoutSession(workout),
            extensions: ExtensionsUpdate::Keep,
            changed_by: actor(),
            became_known_at: Some(at.clone()),
            became_known_at_basis: BecameKnownAtBasis::LocalWrite,
            stale_style: StaleStyle::Revision,
        }],
        ..Changes::default()
    };
    for recording in plan_recordings(&points, &base) {
        let record_id = crate::ids::new_record_id();
        for (method, workout_key, imported_at) in &workout_keys {
            let Some(match_key) = recording_import_key(workout_key, &recording.key_name()) else { continue };
            let taken: Option<String> = tx
                .query_row(
                    "SELECT record_id FROM record_import_keys WHERE match_key_method = ?1 AND match_key = ?2",
                    params![method, match_key],
                    |row| row.get(0),
                )
                .optional()?;
            if taken.is_none() {
                changes.import_keys.push(RecordImportKey {
                    record_id: record_id.clone(),
                    match_key_method: method.clone(),
                    match_key,
                    imported_at: imported_at.clone(),
                });
            }
        }
        let mut create = NewRecord::new(RecordData::DeviceRecording(recording.data), actor());
        create.record_id = Some(record_id.clone());
        create.created_at = Some(at.clone());
        create.became_known_at = Some(at.clone());
        changes.recording_readings.push(RecordingReadings { record_id, readings: recording.readings });
        changes.creates.push(create);
    }
    write::write_in(tx, layout, changes)
}

impl super::Store {
    /// Move the route of every current, not deleted workout into recordings,
    /// as one write with its own database revision (D350). It writes nothing
    /// when no workout holds a route, and before step 10. The host runs it
    /// after a remote migration, so the move reaches the server as an ordinary
    /// replicated write.
    pub fn move_stored_routes(&mut self) -> Result<Vec<CurrentRecord>> {
        let layout = self.layout();
        self.transaction(|tx| {
            let moved = move_routes(tx, layout, Scope::All)?;
            if !moved.is_empty() {
                super::write::advance_database_revision(tx)?;
            }
            Ok(moved)
        })
    }
}
