//! Calculations read device recordings (3.0.0 spec section 6; D302, D305, D306).
//!
//! A calculation reads every recording it needs and lists each recording and
//! revision it read. Readings are placed on a one-second grid counted from
//! the recording's start, under the gap rule below, so every method that
//! reads them treats a gap, a zero, and a timer stop the same way.
//!
//! **The gap rule.** A reading holds its value from its time until the next
//! reading, for at most `max_gap_s` seconds (default 5). An interval reading
//! holds its value for its own duration. A timer stop ends every hold until
//! the timer starts again. A second that no reading holds is uncovered. A
//! stored zero is a value, not a gap. An effort over a duration counts only
//! when every second of it is held.

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::error::Result;
use crate::json::Value;
use crate::model::{
    time, DeviceRecordingData, EvidenceReference, Reading, ReadingValue, RecordData, RecordType, RecordingQuantity,
};

/// The default longest hold of one reading, in seconds.
pub const DEFAULT_MAX_GAP_S: u64 = 5;

/// One recording read for a calculation.
#[derive(Debug, Clone)]
pub struct ReadRecording {
    pub reference: EvidenceReference,
    pub data: DeviceRecordingData,
    pub start_ms: i64,
    pub readings: Vec<Reading>,
}

impl ReadRecording {
    /// The value held in each second from the recording's start, or none when
    /// the second is uncovered (the gap rule above).
    pub fn grid(&self, max_gap_s: u64) -> Grid {
        let max_gap_ms = max_gap_s.max(1) * 1000;
        let last_end =
            self.readings.iter().map(|reading| reading.offset_ms + reading.duration_ms.unwrap_or(0)).max().unwrap_or(0);
        let seconds = (last_end / 1000 + 1) as usize;
        let mut values: Vec<Option<f64>> = vec![None; seconds];
        let pauses: Vec<(u64, u64)> =
            self.data.pauses.iter().flatten().map(|pause| (pause.start_offset_ms, pause.end_offset_ms)).collect();
        for (index, reading) in self.readings.iter().enumerate() {
            let ReadingValue::Number(value) = reading.value else { continue };
            let start = reading.offset_ms;
            let end = match reading.duration_ms {
                Some(duration) if duration > 0 => start + duration,
                _ => {
                    let next = self.readings[index + 1..]
                        .iter()
                        .map(|next| next.offset_ms)
                        .find(|offset| *offset > start)
                        .unwrap_or(start + 1000);
                    next.min(start + max_gap_ms)
                }
            };
            // A timer stop ends the hold.
            let end = pauses
                .iter()
                .filter(|(pause_start, _)| *pause_start >= start && *pause_start < end)
                .map(|(pause_start, _)| *pause_start)
                .min()
                .unwrap_or(end);
            let first_second = start.div_ceil(1000);
            let mut second = first_second;
            while second * 1000 < end && (second as usize) < seconds {
                values[second as usize] = Some(value);
                second += 1;
            }
        }
        for (pause_start, pause_end) in &pauses {
            let from = pause_start.div_ceil(1000) as usize;
            let to = (pause_end.div_ceil(1000) as usize).min(seconds);
            for slot in values.iter_mut().take(to).skip(from) {
                *slot = None;
            }
        }
        Grid { start_ms: self.start_ms, values }
    }
}

/// The value held in each second of a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub start_ms: i64,
    pub values: Vec<Option<f64>>,
}

/// The best mean over one duration.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Effort {
    pub duration_s: u64,
    pub mean: f64,
    pub start_at: String,
    pub end_at: String,
}

impl Grid {
    pub fn covered_seconds(&self) -> usize {
        self.values.iter().filter(|value| value.is_some()).count()
    }

    /// The highest mean over `duration_s` fully held seconds, with the
    /// earliest window when two are equal.
    pub fn best_mean(&self, duration_s: u64) -> Option<Effort> {
        let duration = duration_s as usize;
        if duration == 0 || duration > self.values.len() {
            return None;
        }
        let mut sum = 0.0;
        let mut held = 0usize;
        let mut best: Option<(f64, usize)> = None;
        for end in 0..self.values.len() {
            if let Some(value) = self.values[end] {
                sum += value;
                held += 1;
            }
            if end >= duration {
                if let Some(value) = self.values[end - duration] {
                    sum -= value;
                    held -= 1;
                }
            }
            if end + 1 >= duration && held == duration {
                let start = end + 1 - duration;
                let mean = sum / duration as f64;
                if best.is_none_or(|(known, _)| mean > known + 1e-9) {
                    best = Some((mean, start));
                }
            }
        }
        let (_, start) = best?;
        // Recompute the winning window's sum exactly, so rounding drift in the
        // running sum does not reach the reported mean.
        let exact: f64 = self.values[start..start + duration].iter().map(|value| value.unwrap_or(0.0)).sum();
        Some(Effort {
            duration_s,
            mean: exact / duration as f64,
            start_at: time::format_utc_millis(self.start_ms + start as i64 * 1000),
            end_at: time::format_utc_millis(self.start_ms + (start + duration) as i64 * 1000),
        })
    }
}

fn recording_from_row(connection: &Connection, record_id: &str) -> Result<Option<ReadRecording>> {
    let record = super::record::stored_record(connection, record_id)?;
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

/// A workout read for a calculation over a window.
#[derive(Debug, Clone)]
pub struct WindowWorkout {
    pub reference: EvidenceReference,
    pub start_at: String,
    pub recordings: Vec<ReadRecording>,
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

/// The best mean over each duration across recordings, with the recording
/// and workout each came from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindowEffort {
    #[serde(flatten)]
    pub effort: Effort,
    pub recording_id: String,
    pub recording_revision: u64,
    pub workout_id: String,
    pub source_id: String,
}

/// The best fully held effort over each duration in a set of workouts.
pub fn best_efforts_in(workouts: &[WindowWorkout], durations_s: &[u64], max_gap_s: u64) -> Vec<Option<WindowEffort>> {
    let mut best: Vec<Option<WindowEffort>> = vec![None; durations_s.len()];
    for workout in workouts {
        for recording in &workout.recordings {
            let grid = recording.grid(max_gap_s);
            for (index, duration) in durations_s.iter().enumerate() {
                let Some(effort) = grid.best_mean(*duration) else { continue };
                if best[index].as_ref().is_none_or(|known| effort.mean > known.effort.mean + 1e-9) {
                    best[index] = Some(WindowEffort {
                        effort,
                        recording_id: recording.reference.record_id.clone(),
                        recording_revision: recording.reference.revision,
                        workout_id: workout.reference.record_id.clone(),
                        source_id: recording.data.source_id.clone(),
                    });
                }
            }
        }
    }
    best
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

/// A workout's sport and machine from its stored data.
pub fn sport_and_machine(data: &Value) -> (Option<crate::model::Sport>, Option<crate::model::Machine>) {
    (
        data.get("sport").and_then(Value::as_str).and_then(crate::model::Sport::parse),
        data.get("machine").and_then(Value::as_str).and_then(crate::model::Machine::parse),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::RecordingPause;

    fn recording(readings: Vec<(u64, f64)>, pauses: Vec<(u64, u64)>) -> ReadRecording {
        let mut data: DeviceRecordingData = RecordData::decode(
            RecordType::DeviceRecording,
            &crate::json::parse(
                r#"{"source_id":"01890f3e-e7d3-7cc0-88c8-000000000001","received_at":"2026-01-01T00:00:00.000Z",
                    "received_at_basis":"import_time","quantity":"power","unit":"W","reading_kind":"instant",
                    "start_at":"2026-01-01T00:00:00.000Z","end_at":"2026-01-01T00:00:00.000Z",
                    "input_start_timestamp":{"timestamp_text":"2026-01-01T00:00:00.000Z","utc_offset_text":"Z","utc_offset_meaning":"documented_recording_offset","timestamp_basis":"source_instant"},"window_ms":1000,"reading_count":0,"blocks":[]}"#,
            )
            .unwrap(),
        )
        .map(|data| match data {
            RecordData::DeviceRecording(data) => data,
            _ => unreachable!(),
        })
        .unwrap();
        data.pauses = Some(
            pauses
                .into_iter()
                .map(|(start, end)| RecordingPause { start_offset_ms: start, end_offset_ms: end })
                .collect(),
        );
        ReadRecording {
            reference: EvidenceReference { record_id: "r".into(), revision: 1 },
            data,
            start_ms: 0,
            readings: readings
                .into_iter()
                .map(|(offset, value)| Reading {
                    offset_ms: offset,
                    value: ReadingValue::Number(value),
                    duration_ms: None,
                })
                .collect(),
        }
    }

    #[test]
    fn a_reading_holds_until_the_next_for_at_most_the_gap() {
        let grid = recording(vec![(0, 100.0), (1000, 200.0), (10_000, 300.0)], Vec::new()).grid(5);
        let held: Vec<Option<f64>> = grid.values.clone();
        assert_eq!(&held[..3], &[Some(100.0), Some(200.0), Some(200.0)]);
        assert_eq!(held[6], None, "a hold stops 5 s after its reading");
        assert_eq!(held[10], Some(300.0));
        assert_eq!(
            grid.best_mean(3),
            Some(Effort {
                duration_s: 3,
                mean: 200.0,
                start_at: "1970-01-01T00:00:01.000Z".into(),
                end_at: "1970-01-01T00:00:04.000Z".into(),
            })
        );
        assert!(grid.best_mean(8).is_none(), "an effort with an uncovered second does not count");
    }

    #[test]
    fn a_timer_stop_ends_the_hold_and_a_zero_is_a_value() {
        let readings: Vec<(u64, f64)> =
            (0..10).map(|second| (second * 1000, if second == 2 { 0.0 } else { 100.0 })).collect();
        let grid = recording(readings, vec![(5000, 7000)]).grid(5);
        assert_eq!(grid.values[2], Some(0.0));
        assert_eq!((grid.values[5], grid.values[6], grid.values[7]), (None, None, Some(100.0)));
        assert_eq!(grid.best_mean(5).unwrap().mean, 80.0);
        assert!(grid.best_mean(6).is_none());
    }
}
