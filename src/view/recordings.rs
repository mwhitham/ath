//! Device recording readings for people and agents (D305).
//!
//! One recording is read by its record ID, at its current revision or an
//! earlier one. A quantity is read across recordings with the documented
//! range query, which reads only the blocks that touch the range. Each
//! reading is shown at its instant: the recording's `start_at` plus its
//! offset.

use serde::Serialize;

use super::calendar::{resolve_calendar_range, CalendarRangeRequest};
use crate::error::{Error, Result};
use crate::model::recording::{Reading, ReadingValue, RecordingQuantity};
use crate::model::{time, DeviceRecordingData, RecordData};
use crate::store::Store;

/// The most readings one read returns unless the caller asks for fewer.
pub const DEFAULT_READING_LIMIT: u32 = 100_000;

/// What to read.
#[derive(Debug, Clone, Default)]
pub struct RecordingsOptions {
    /// One recording. Without it, `quantity`, `from`, and `to` are required.
    pub recording_id: Option<String>,
    pub quantity: Option<RecordingQuantity>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub time_zone: Option<String>,
    /// A recording revision; only with `recording_id`.
    pub revision: Option<u64>,
    pub limit: Option<u32>,
}

/// The readings that matched.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordingsView {
    pub quantity: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// True when the limit stopped the read before the last reading.
    pub truncated: bool,
    pub recordings: Vec<RecordingReadingsView>,
}

impl RecordingsView {
    pub fn reading_count(&self) -> usize {
        self.recordings.iter().map(|recording| recording.readings.len()).sum()
    }
}

/// The readings of one recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordingReadingsView {
    pub recording_id: String,
    pub revision: u64,
    pub unit: String,
    pub reading_kind: &'static str,
    pub start_at: String,
    pub end_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workout_session_id: Option<String>,
    pub readings: Vec<ReadingView>,
}

/// One reading at its instant.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReadingView {
    pub at: String,
    pub offset_ms: u64,
    /// A number, or `[latitude, longitude]` for a position.
    pub value: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

fn reading_view(start_ms: i64, reading: &Reading) -> ReadingView {
    let number = |value: f64| serde_json::Number::from_f64(value).map_or(serde_json::Value::Null, Into::into);
    ReadingView {
        at: time::format_utc_millis(start_ms + reading.offset_ms as i64),
        offset_ms: reading.offset_ms,
        value: match reading.value {
            ReadingValue::Number(value) => number(value),
            ReadingValue::Position(lat, lon) => serde_json::Value::Array(vec![number(lat), number(lon)]),
        },
        duration_ms: reading.duration_ms,
    }
}

fn recording_view(id: &str, revision: u64, data: &DeviceRecordingData) -> RecordingReadingsView {
    RecordingReadingsView {
        recording_id: id.to_string(),
        revision,
        unit: data.unit.clone(),
        reading_kind: data.reading_kind.as_str(),
        start_at: data.start_at.clone(),
        end_at: data.end_at.clone(),
        workout_session_id: data.workout_session_id.clone(),
        readings: Vec::new(),
    }
}

fn recording_data(data: RecordData, id: &str) -> Result<DeviceRecordingData> {
    match data {
        RecordData::DeviceRecording(data) => Ok(data),
        _ => Err(Error::other(format!(
            "{id} is not a device_recording. `ath records list --type device_recording` lists them."
        ))),
    }
}

fn millis(text: &Option<String>) -> Option<i64> {
    text.as_deref().and_then(time::parse_utc_timestamp)
}

/// Read one recording, or one quantity across recordings in a time range.
pub fn read_recordings(store: &Store, options: &RecordingsOptions) -> Result<RecordingsView> {
    store.read_snapshot(|| {
        let range = if options.from.is_some() || options.to.is_some() {
            resolve_calendar_range(
                store,
                &CalendarRangeRequest {
                    from: options.from.clone(),
                    to: options.to.clone(),
                    time_zone: options.time_zone.clone(),
                    raw: true,
                },
            )?
        } else {
            Default::default()
        };
        let (from_ms, to_ms) = (millis(&range.from), millis(&range.to));
        let inside = |at: i64| from_ms.is_none_or(|from| at >= from) && to_ms.is_none_or(|to| at <= to);
        let limit = options.limit.unwrap_or(DEFAULT_READING_LIMIT) as usize;
        let mut taken = 0usize;
        let mut truncated = false;
        // Adds the readings inside the range; false when the limit stopped it.
        let mut take = |view: &mut RecordingReadingsView, start_ms: i64, readings: &[Reading]| -> bool {
            for reading in readings {
                if !inside(start_ms + reading.offset_ms as i64) {
                    continue;
                }
                if taken == limit {
                    return false;
                }
                view.readings.push(reading_view(start_ms, reading));
                taken += 1;
            }
            true
        };
        let mut recordings = Vec::new();
        let quantity = if let Some(id) = &options.recording_id {
            let (revision, data) = match options.revision {
                Some(number) => {
                    let revision = store
                        .revision(id, number)?
                        .ok_or_else(|| Error::not_found(format!("{id} has no revision {number}")))?;
                    (number, recording_data(revision.data, id)?)
                }
                None => {
                    let record =
                        store.get_record(id)?.ok_or_else(|| Error::not_found(format!("record not found: {id}")))?;
                    if record.is_deleted {
                        return Err(Error::other(format!(
                            "{id} was deleted. Pass --revision to read an earlier revision."
                        )));
                    }
                    (record.current_revision, recording_data(record.data, id)?)
                }
            };
            if let Some(quantity) = options.quantity {
                if quantity != data.quantity {
                    return Err(Error::other(format!(
                        "{id} records {}, not {}",
                        data.quantity.as_str(),
                        quantity.as_str()
                    )));
                }
            }
            let start_ms = time::parse_utc_timestamp(&data.start_at).unwrap_or_default();
            let readings = store.recording_readings(id, options.revision)?;
            let mut view = recording_view(id, revision, &data);
            truncated = !take(&mut view, start_ms, &readings);
            recordings.push(view);
            data.quantity
        } else {
            let quantity = options
                .quantity
                .ok_or_else(|| Error::other("name a recording ID, or pass --quantity with --from and --to"))?;
            let (Some(from), Some(to)) = (from_ms, to_ms) else {
                return Err(Error::other("reading a quantity across recordings needs --from and --to"));
            };
            for block in store.readings_in_range(quantity, from, to)? {
                if recordings.last().is_none_or(|view: &RecordingReadingsView| view.recording_id != block.recording_id)
                {
                    let record = store.get_record(&block.recording_id)?.ok_or_else(|| {
                        Error::other(format!("a block names a missing recording: {}", block.recording_id))
                    })?;
                    let data = recording_data(record.data, &block.recording_id)?;
                    recordings.push(recording_view(&block.recording_id, record.current_revision, &data));
                }
                let view = recordings.last_mut().expect("a recording view was pushed");
                if !take(view, block.start_ms, &block.readings) {
                    truncated = true;
                    break;
                }
            }
            quantity
        };
        Ok(RecordingsView {
            quantity: quantity.as_str(),
            from: range.from,
            to: range.to,
            time_zone: range.time_zone,
            truncated,
            recordings,
        })
    })
}

/// The text a person reads: one line per recording, then its readings.
pub fn render_recordings(view: &RecordingsView) -> String {
    let mut lines = Vec::new();
    for recording in &view.recordings {
        lines.push(format!(
            "{} — {} in {}, {} to {}, revision {}: {} readings",
            recording.recording_id,
            view.quantity,
            recording.unit,
            recording.start_at,
            recording.end_at,
            recording.revision,
            recording.readings.len()
        ));
        for reading in &recording.readings {
            let number = |value: &serde_json::Value| value.as_f64().map_or("null".into(), crate::json::format_number);
            let value = match &reading.value {
                serde_json::Value::Array(pair) => format!("{}, {}", number(&pair[0]), number(&pair[1])),
                value => number(value),
            };
            match reading.duration_ms {
                Some(duration) => lines.push(format!("  {}  {value}  for {duration} ms", reading.at)),
                None => lines.push(format!("  {}  {value}", reading.at)),
            }
        }
    }
    if view.truncated {
        lines.push(format!("Stopped at {} readings. Pass a larger --limit or a shorter range.", view.reading_count()));
    }
    lines.join("\n")
}
