//! Device recordings (3.0.0 spec section 4.7, D305).
//!
//! A `device_recording` is one device's recording of one quantity, such as one
//! power meter's power for one ride. It is a measured record with its own ID,
//! source, and revisions. A route is its own recording, so it can be erased
//! without touching power.
//!
//! The readings are not in the record's data. They are stored in blocks, each
//! covering a fixed clock window counted from the recording's `start_at`. The
//! window length is chosen once per recording so a normal window holds about
//! 300 readings. A window with more than `MAX_READINGS_PER_BLOCK` readings, or
//! more than `MAX_BLOCK_BYTES` of encoded readings, is split into parts; its
//! neighbours do not change. An empty window has no block. The record's data
//! lists the blocks of its revision with their fingerprints, so every revision
//! names exactly the blocks it used. A correction writes new versions of the
//! changed blocks only.
//!
//! A reading keeps its meaning (`reading_kind`): an instant, a total over an
//! interval, a value held over an interval, or a counter since the recording
//! began. A measured zero is a reading with the value 0. A gap is the absence
//! of readings. A timer stop is a `pause`. The three stay distinct.

use std::sync::LazyLock;

use super::common::{record_id, sha256, utc_timestamp, InputTimestampReceipt};
use super::schema::{custom, max, min, nonnegative_int, positive_int, Issue, Schema, SchemaRef};
use crate::json::Value;
use crate::{model_enum, model_object};

/// The longest window a block covers. A reader finds the blocks that hold an
/// instant by looking this far back (spec section 14, release gate 1).
pub const MAX_WINDOW_MS: u64 = 3_600_000;

/// The readings a normal window holds (D305).
pub const TARGET_READINGS_PER_WINDOW: u64 = 300;

/// The most readings one block part holds before its window splits.
pub const MAX_READINGS_PER_BLOCK: usize = 2_000;

/// The most bytes of encoded readings one block part holds before its window
/// splits. A self-run libSQL server refuses a value of more than about 5 MB, so
/// this stays far below it.
pub const MAX_BLOCK_BYTES: usize = 262_144;

/// The largest offset JavaScript holds exactly.
pub const MAX_OFFSET_MS: u64 = 9_007_199_254_740_991;

model_enum! {
    /// What a recording records. Each has one unit, except cadence, whose
    /// unit follows the sport (D304).
    pub enum RecordingQuantity {
        /// Heart rate, in beats per minute (`bpm`).
        /// Stored as `heart_rate`.
        HeartRate = "heart_rate",
        /// Power, in watts (`W`).
        /// Stored as `power`.
        Power = "power",
        /// Cadence, in `rpm` for cycling, `steps/min` for running and walking, and
        /// `strokes/min` for rowing, swimming, and cross-country skiing.
        /// Stored as `cadence`.
        Cadence = "cadence",
        /// Speed, in metres per second (`m/s`).
        /// Stored as `speed`.
        Speed = "speed",
        /// Distance, in metres (`m`).
        /// Stored as `distance`.
        Distance = "distance",
        /// Altitude, in metres (`m`).
        /// Stored as `altitude`.
        Altitude = "altitude",
        /// Temperature, in degrees Celsius (`°C`).
        /// Stored as `temperature`.
        Temperature = "temperature",
        /// Latitude and longitude in degrees, kept together.
        /// Stored as `position`.
        Position = "position",
    }
}

impl RecordingQuantity {
    /// The units a reading of this quantity may be written in.
    pub fn units(self) -> &'static [&'static str] {
        match self {
            RecordingQuantity::HeartRate => &["bpm"],
            RecordingQuantity::Power => &["W"],
            RecordingQuantity::Cadence => &super::training::CADENCE_UNITS,
            RecordingQuantity::Speed => &["m/s"],
            RecordingQuantity::Distance | RecordingQuantity::Altitude => &["m"],
            RecordingQuantity::Temperature => &["°C"],
            RecordingQuantity::Position => &["deg"],
        }
    }
}

model_enum! {
    /// What one reading means (D305).
    pub enum ReadingKind {
        /// The value at one instant.
        /// Stored as `instant`.
        Instant = "instant",
        /// A total over the reading's interval, such as energy over a minute.
        /// Stored as `interval_total`.
        IntervalTotal = "interval_total",
        /// One value held over the reading's interval.
        /// Stored as `interval_held`.
        IntervalHeld = "interval_held",
        /// A running total since the recording began, such as distance.
        /// Stored as `counter`.
        Counter = "counter",
    }
}

impl ReadingKind {
    /// Whether a reading of this kind covers an interval and so has a duration:
    /// true for `interval_total` and `interval_held`.
    pub fn has_duration(self) -> bool {
        matches!(self, ReadingKind::IntervalTotal | ReadingKind::IntervalHeld)
    }
}

model_object! {
    /// A timer stop: from `start_offset_ms` the device was paused, until
    /// `end_offset_ms`. A pause is not a gap and not a zero.
    pub struct RecordingPause {
        /// When the timer stopped, in milliseconds after the recording's `start_at`.
        start_offset_ms: u64 = nonnegative_int(),
        /// When the timer started again, in milliseconds after the recording's
        /// `start_at`. Not before `start_offset_ms`.
        end_offset_ms: u64 = nonnegative_int(),
    }
}

model_object! {
    /// One block of a recording revision: which window and part, which
    /// revision wrote it, how many readings it holds, and the fingerprint of
    /// its readings.
    pub struct RecordingBlockRef {
        /// Which window the block covers, counted from 0. Window `n` starts
        /// `n` times `window_ms` milliseconds after the recording's `start_at`.
        window_index: u64 = nonnegative_int(),
        /// Which part of its window the block is, counted from 0. A window with
        /// too many readings is split into parts.
        part: u64 = nonnegative_int(),
        /// The revision that wrote this version of the block.
        version: u64 = positive_int(),
        /// The number of readings in the block. More than 0.
        reading_count: u64 = positive_int(),
        /// The offset of the block's first reading, in milliseconds after the
        /// recording's `start_at`.
        first_offset_ms: u64 = nonnegative_int(),
        /// The offset of the block's last reading, in milliseconds after the
        /// recording's `start_at`. Not before `first_offset_ms`.
        last_offset_ms: u64 = nonnegative_int(),
        /// The SHA-256 of the block's stored readings text, as 64 lowercase
        /// hexadecimal characters.
        sha256: String = sha256(),
    }
}

fn window_ms() -> SchemaRef {
    static SCHEMA: LazyLock<Schema> =
        LazyLock::new(|| super::schema::integer().check(min(1.0)).check(max(MAX_WINDOW_MS as f64)));
    &SCHEMA
}

model_object! {
    /// One device's recording of one quantity (D305).
    pub struct DeviceRecordingData {
        /// The record ID of the `source` record this recording came from.
        source_id: String = record_id(),
        /// The source's own ID for this recording. Absent when the source gives none.
        provider_record_id?: String,
        /// The provider's own reporting periods this recording belongs to, such as
        /// a WHOOP physiological cycle or an Oura day.
        provider_reporting_periods?: Vec<super::common::ProviderReportingPeriod>,
        /// When the data was received, a UTC instant such as
        /// `2026-01-02T03:04:05.678Z`. `received_at_basis` says which time it is.
        received_at: String = utc_timestamp(),
        /// Which time `received_at` holds, such as a time the provider supplied
        /// or the time of the import.
        received_at_basis: super::common::ReceivedAtBasis,
        /// Values the source sent that have no typed field, kept under the names
        /// they arrived with.
        supplied_fields?: super::common::SuppliedFields = super::schema::supplied_fields(),
        /// On what basis the software stored some values. The software writes it;
        /// the source never sends it.
        field_basis?: super::common::FieldBasis,
        /// What the recording measures, such as power or heart rate.
        quantity: RecordingQuantity,
        /// The unit of every reading. It must fit `quantity`: `bpm`, `W`, `rpm`,
        /// `steps/min`, `strokes/min`, `m/s`, `m`, `°C`, or `deg`.
        unit: String,
        /// What each reading means: a value at one instant, a total or a held value
        /// over an interval, or a running total since the recording began.
        reading_kind: ReadingKind,
        /// The instant offset 0 stands for.
        start_at: String = utc_timestamp(),
        /// The last instant a reading covers.
        end_at: String = utc_timestamp(),
        /// The start time as the source wrote it, and how it was read.
        input_start_timestamp: InputTimestampReceipt,
        /// The length of every window of this recording, in milliseconds.
        window_ms: u64 = window_ms(),
        /// The number of readings: the sum of the blocks' reading counts.
        reading_count: u64 = nonnegative_int(),
        /// The workout this recording belongs to, when one is known.
        workout_session_id?: String = record_id(),
        /// The device that recorded it, when the source names one.
        source_device_id?: String = record_id(),
        /// The source worked these values out instead of measuring them, such
        /// as a rowing machine's watts from pace (D323).
        computed_by_source?: bool,
        /// The times the device's timer was stopped. A pause is not a gap and not
        /// a zero.
        pauses?: Vec<RecordingPause>,
        /// The blocks that hold this revision's readings, each once, in window and
        /// part order.
        blocks: Vec<RecordingBlockRef>,
    }
    refine(refine_recording)
}

fn refine_recording(value: &Value, issues: &mut Vec<Issue>) {
    let quantity = value.get("quantity").and_then(Value::as_str).and_then(RecordingQuantity::parse);
    if let (Some(quantity), Some(unit)) = (quantity, value.get("unit").and_then(Value::as_str)) {
        if !quantity.units().contains(&unit) {
            custom(issues, &["unit"], format!("{} is written in {}", quantity.as_str(), quantity.units().join(" or ")));
        }
    }
    if value.get("start_at").and_then(Value::as_str) > value.get("end_at").and_then(Value::as_str) {
        custom(issues, &["end_at"], "A recording cannot end before it starts");
    }
    let blocks = value.get("blocks").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut total = 0u64;
    let mut previous: Option<(u64, u64)> = None;
    let window = value.get("window_ms").and_then(Value::as_u64).unwrap_or(1);
    for (index, block) in blocks.iter().enumerate() {
        let index = index.to_string();
        let number = |key: &str| block.get(key).and_then(Value::as_u64).unwrap_or_default();
        let key = (number("window_index"), number("part"));
        if previous.is_some_and(|previous| previous >= key) {
            custom(issues, &["blocks", &index], "blocks are listed once each, in window and part order");
        }
        previous = Some(key);
        total += number("reading_count");
        let (first, last) = (number("first_offset_ms"), number("last_offset_ms"));
        if first > last {
            custom(
                issues,
                &["blocks", &index, "last_offset_ms"],
                "A block's last reading cannot come before its first",
            );
        }
        let window_start = key.0.saturating_mul(window);
        if first < window_start || last >= window_start.saturating_add(window) {
            custom(issues, &["blocks", &index], "A block's readings lie inside its window");
        }
        if last > MAX_OFFSET_MS {
            custom(
                issues,
                &["blocks", &index, "last_offset_ms"],
                "An offset must be a whole number JavaScript holds exactly",
            );
        }
    }
    if value.get("reading_count").and_then(Value::as_u64).is_some_and(|count| count != total) {
        custom(issues, &["reading_count"], "reading_count is the sum of the blocks' reading counts");
    }
    for (index, pause) in value.get("pauses").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let start = pause.get("start_offset_ms").and_then(Value::as_u64);
        let end = pause.get("end_offset_ms").and_then(Value::as_u64);
        if start > end {
            custom(issues, &["pauses", &index.to_string(), "end_offset_ms"], "A pause cannot end before it starts");
        }
    }
}

/// One reading of a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// Milliseconds after the recording's `start_at`.
    pub offset_ms: u64,
    /// The reading's value: a number, or a position for a `position` recording.
    pub value: ReadingValue,
    /// For an interval reading: how long the interval lasts.
    pub duration_ms: Option<u64>,
}

/// The value of one reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReadingValue {
    /// A number in the recording's unit.
    Number(f64),
    /// Latitude and longitude in degrees.
    Position(f64, f64),
}

impl ReadingValue {
    /// The number, or none for a position.
    pub fn number(self) -> Option<f64> {
        match self {
            ReadingValue::Number(value) => Some(value),
            ReadingValue::Position(..) => None,
        }
    }
}

/// The readings of one block as stored: offsets, values, and, for interval
/// readings, durations, each in reading order. Equal offsets keep their order.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BlockReadings {
    /// Each reading's offset, in milliseconds after the recording's `start_at`.
    pub offsets_ms: Vec<u64>,
    /// Each reading's value: a number, or `[latitude, longitude]` in degrees for a
    /// position.
    pub values: Vec<serde_json::Value>,
    /// Each reading's duration, in milliseconds. Absent when no reading in the
    /// block has a duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durations_ms: Option<Vec<u64>>,
}

impl BlockReadings {
    /// The stored form of `readings`. When any reading has a duration, every
    /// reading gets one, and a reading without one gets 0.
    pub fn from_readings(readings: &[Reading]) -> BlockReadings {
        let has_durations = readings.iter().any(|reading| reading.duration_ms.is_some());
        BlockReadings {
            offsets_ms: readings.iter().map(|reading| reading.offset_ms).collect(),
            values: readings.iter().map(|reading| value_json(reading.value)).collect(),
            durations_ms: has_durations
                .then(|| readings.iter().map(|reading| reading.duration_ms.unwrap_or(0)).collect()),
        }
    }

    /// The readings, checked: equal-length lists, offsets in order, numbers
    /// finite, and positions as `[latitude, longitude]` in range.
    pub fn readings(&self, quantity: RecordingQuantity) -> Result<Vec<Reading>, String> {
        if self.values.len() != self.offsets_ms.len()
            || self.durations_ms.as_ref().is_some_and(|durations| durations.len() != self.offsets_ms.len())
        {
            return Err("a block's lists have different lengths".into());
        }
        if self.offsets_ms.windows(2).any(|pair| pair[1] < pair[0]) {
            return Err("a block's offsets go back in time".into());
        }
        let mut out = Vec::with_capacity(self.offsets_ms.len());
        for (index, (offset, value)) in self.offsets_ms.iter().zip(&self.values).enumerate() {
            let value = match (quantity, value) {
                (RecordingQuantity::Position, serde_json::Value::Array(pair)) if pair.len() == 2 => {
                    let lat = pair[0].as_f64().ok_or("a latitude is not a number")?;
                    let lon = pair[1].as_f64().ok_or("a longitude is not a number")?;
                    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                        return Err("a position is out of range".into());
                    }
                    ReadingValue::Position(lat, lon)
                }
                (RecordingQuantity::Position, _) => return Err("a position is [latitude, longitude]".into()),
                (_, serde_json::Value::Number(number)) => ReadingValue::Number(
                    number.as_f64().filter(|value| value.is_finite()).ok_or("a reading is not a finite number")?,
                ),
                _ => return Err("a reading is not a number".into()),
            };
            out.push(Reading {
                offset_ms: *offset,
                value,
                duration_ms: self.durations_ms.as_ref().map(|durations| durations[index]),
            });
        }
        Ok(out)
    }

    /// The stored text: compact JSON with keys in this order.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("block readings serialize")
    }
}

fn value_json(value: ReadingValue) -> serde_json::Value {
    let number =
        |value: f64| serde_json::Number::from_f64(value).map_or(serde_json::Value::Null, serde_json::Value::Number);
    match value {
        ReadingValue::Number(value) => number(value),
        ReadingValue::Position(lat, lon) => serde_json::Value::Array(vec![number(lat), number(lon)]),
    }
}

/// The window length for a recording: about `TARGET_READINGS_PER_WINDOW`
/// readings at its usual spacing, in whole seconds, from 1 second to
/// `MAX_WINDOW_MS`. The usual spacing is the median time between readings, so
/// a gap or a pause does not change it.
pub fn choose_window_ms(readings: &[Reading]) -> u64 {
    let mut steps: Vec<u64> = readings
        .windows(2)
        .map(|pair| pair[1].offset_ms.saturating_sub(pair[0].offset_ms))
        .filter(|step| *step > 0)
        .collect();
    if steps.is_empty() {
        return 300_000;
    }
    steps.sort_unstable();
    let median = steps[steps.len() / 2];
    let window = (median.saturating_mul(TARGET_READINGS_PER_WINDOW)).div_ceil(1000).saturating_mul(1000);
    window.clamp(1000, MAX_WINDOW_MS)
}

/// The blocks of a recording: readings grouped by window, each window split
/// into parts of at most `MAX_READINGS_PER_BLOCK` readings and
/// `MAX_BLOCK_BYTES` bytes. Returns `(window_index, part, readings)` in order.
pub fn split_into_blocks(readings: &[Reading], window_ms: u64) -> Vec<(u64, u64, Vec<Reading>)> {
    let mut blocks: Vec<(u64, u64, Vec<Reading>)> = Vec::new();
    let mut start = 0;
    while start < readings.len() {
        let window = readings[start].offset_ms / window_ms;
        let mut end = start;
        while end < readings.len() && readings[end].offset_ms / window_ms == window {
            end += 1;
        }
        let mut part = 0;
        let mut chunk: Vec<Reading> = Vec::new();
        let mut bytes = 0usize;
        for reading in &readings[start..end] {
            let size = value_json(reading.value).to_string().len() + 22;
            if !chunk.is_empty() && (chunk.len() >= MAX_READINGS_PER_BLOCK || bytes + size > MAX_BLOCK_BYTES) {
                blocks.push((window, part, std::mem::take(&mut chunk)));
                part += 1;
                bytes = 0;
            }
            bytes += size;
            chunk.push(reading.clone());
        }
        blocks.push((window, part, chunk));
        start = end;
    }
    blocks
}

/// The SHA-256 of a block's stored readings text, in lowercase hex.
pub fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// One block as written: its reference in the record and its stored readings.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedBlock {
    /// The block's entry in the record's `blocks` list.
    pub block: RecordingBlockRef,
    /// The block's readings as stored.
    pub readings: BlockReadings,
}

/// The blocks of `readings` at `window_ms`. `version` gives each block's
/// version from its window, part, and fingerprint: 1 for a new recording, or
/// the stored version when a correction leaves the block unchanged.
pub fn plan_blocks(
    readings: &[Reading],
    window_ms: u64,
    mut version: impl FnMut(u64, u64, &str) -> u64,
) -> Vec<PlannedBlock> {
    split_into_blocks(readings, window_ms)
        .into_iter()
        .map(|(window, part, block)| {
            let stored = BlockReadings::from_readings(&block);
            let sha = sha256_hex(&stored.to_json());
            PlannedBlock {
                block: RecordingBlockRef {
                    window_index: window,
                    part,
                    version: version(window, part, &sha),
                    reading_count: block.len() as u64,
                    first_offset_ms: block.first().map_or(0, |reading| reading.offset_ms),
                    last_offset_ms: block.last().map_or(0, |reading| reading.offset_ms),
                    sha256: sha,
                },
                readings: stored,
            }
        })
        .collect()
}

/// The instant the last reading ends, in milliseconds after `start_at`.
pub fn last_offset_ms(readings: &[Reading]) -> u64 {
    readings.iter().map(|reading| reading.offset_ms + reading.duration_ms.unwrap_or(0)).max().unwrap_or(0)
}

impl DeviceRecordingData {
    /// Fill the window, blocks, count, and end of a new recording from its
    /// readings, exactly as the writer stores them at revision 1. An importer
    /// uses this so a repeated import of the same readings matches.
    pub fn fill_from_readings(&mut self, readings: &[Reading]) {
        self.window_ms = choose_window_ms(readings);
        let blocks = plan_blocks(readings, self.window_ms, |_, _, _| 1);
        self.reading_count = blocks.iter().map(|planned| planned.block.reading_count).sum();
        self.blocks = blocks.into_iter().map(|planned| planned.block).collect();
        if let Some(start) = super::time::parse_utc_timestamp(&self.start_at) {
            self.end_at = super::time::format_utc_millis(start + last_offset_ms(readings) as i64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_second(count: u64) -> Vec<Reading> {
        (0..count)
            .map(|second| Reading { offset_ms: second * 1000, value: ReadingValue::Number(200.0), duration_ms: None })
            .collect()
    }

    #[test]
    fn a_one_hertz_recording_has_five_minute_windows_of_300_readings() {
        let readings = every_second(10_800);
        let window = choose_window_ms(&readings);
        assert_eq!(window, 300_000);
        let blocks = split_into_blocks(&readings, window);
        assert_eq!(blocks.len(), 36);
        assert!(blocks.iter().all(|(_, part, readings)| *part == 0 && readings.len() == 300));
    }

    #[test]
    fn a_crowded_window_splits_and_its_neighbours_stay() {
        let mut readings = every_second(900);
        // 2,500 equal-time readings in the second window, at 450 s.
        let crowded: Vec<Reading> = (0..2_500)
            .map(|_| Reading { offset_ms: 450_000, value: ReadingValue::Number(1.0), duration_ms: None })
            .collect();
        let at = readings.iter().position(|reading| reading.offset_ms == 450_000).unwrap();
        readings.splice(at..at, crowded);
        let blocks = split_into_blocks(&readings, 300_000);
        let windows: Vec<(u64, u64, usize)> =
            blocks.iter().map(|(window, part, readings)| (*window, *part, readings.len())).collect();
        assert_eq!(windows, [(0, 0, 300), (1, 0, 2_000), (1, 1, 800), (2, 0, 300)]);
    }
}
