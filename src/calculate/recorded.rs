//! Read device recordings and the intensity reference in effect from SQLite
//! for a calculation (3.0.0 spec section 6; D302, D305, D306).
//!
//! The types and the gap rule live in the core
//! (`athleticstandard_core::calculate::recorded`), which this module
//! re-exports. A calculation reads every recording it needs and lists each
//! recording and revision it read.

use rusqlite::{params, Connection};

pub use athleticstandard_core::calculate::recorded::*;

use crate::error::Result;
use crate::model::{time, EvidenceReference, RecordData, RecordType, RecordingQuantity};

fn recording_from_row(connection: &Connection, record_id: &str) -> Result<Option<ReadRecording>> {
    let record = super::sqlite::stored_record(connection, record_id)?;
    let RecordData::DeviceRecording(data) = RecordData::decode(RecordType::DeviceRecording, &record.data)? else {
        return Ok(None);
    };
    let start_ms = time::parse_utc_timestamp(&data.start_at).unwrap_or_default();
    let readings = crate::store::recording::recording_readings(connection, record_id, None)?;
    Ok(Some(ReadRecording {
        reference: EvidenceReference { record_id: record.record_id, revision: record.revision },
        data,
        start_ms,
        readings,
    }))
}

/// The current recordings of one quantity linked to a workout.
pub fn workout_recordings(
    connection: &Connection,
    workout_id: &str,
    quantity: RecordingQuantity,
) -> Result<Vec<ReadRecording>> {
    let ids: Vec<String> = connection
        .prepare_cached(
            "SELECT device_recordings.record_id FROM device_recordings
             JOIN records ON records.record_id = device_recordings.record_id
             WHERE device_recordings.workout_session_id = ?1 AND device_recordings.quantity = ?2
               AND records.is_deleted = 0
             ORDER BY device_recordings.start_ms, device_recordings.record_id",
        )?
        .query_map(params![workout_id, quantity.as_str()], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for id in ids {
        out.extend(recording_from_row(connection, &id)?);
    }
    Ok(out)
}

/// The current workouts with this sport and machine that start inside
/// `[from_ms, to_ms]`, each with its recordings of one quantity. `machine:
/// unknown` never matches (D295), so it is refused before this is called.
pub fn window_workouts(
    connection: &Connection,
    sport: &str,
    machine: &str,
    quantity: RecordingQuantity,
    from_ms: i64,
    to_ms: i64,
) -> Result<Vec<WindowWorkout>> {
    let rows: Vec<(String, i64, String)> = connection
        .prepare_cached(
            "SELECT records.record_id, records.current_revision, workout_sessions.start_at FROM workout_sessions
             JOIN records ON records.record_id = workout_sessions.record_id
             WHERE workout_sessions.sport = ?1 AND workout_sessions.machine = ?2 AND records.is_deleted = 0
               AND workout_sessions.start_at >= ?3 AND workout_sessions.start_at <= ?4
             ORDER BY workout_sessions.start_at, records.record_id",
        )?
        .query_map(params![sport, machine, time::format_utc_millis(from_ms), time::format_utc_millis(to_ms)], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for (record_id, revision, start_at) in rows {
        let recordings = workout_recordings(connection, &record_id, quantity)?;
        out.push(WindowWorkout {
            reference: EvidenceReference { record_id, revision: revision as u64 },
            start_at,
            recordings,
        });
    }
    Ok(out)
}

/// The value in effect for a quantity on a date, read for a calculation.
pub fn reference_in_effect(
    connection: &Connection,
    quantity: crate::model::IntensityQuantity,
    sport: Option<crate::model::Sport>,
    machine: Option<crate::model::Machine>,
    on_date: &str,
) -> Result<Option<crate::store::intensity::InEffect>> {
    crate::store::intensity::in_effect(
        connection,
        &crate::store::intensity::InEffectQuery {
            quantity,
            sport,
            machine,
            movement: None,
            on_date: on_date.to_string(),
            known_at: None,
        },
    )
}
