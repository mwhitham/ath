//! Device recording blocks (3.0.0 spec section 4.7, D305).
//!
//! A write of a `device_recording` comes with its readings. The writer groups
//! them into blocks by window, compares each block with the current version,
//! and writes only the blocks that changed. A changed or removed block keeps
//! its old version with `valid_to_revision` set, so every earlier revision
//! still names the blocks it used. The record's data lists the blocks of its
//! revision with their fingerprints.

use rusqlite::{params, Connection, Transaction};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::model::*;

/// The readings that go with a recording create or correction in a change.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordingReadings {
    pub record_id: String,
    pub readings: Vec<Reading>,
}

/// A block to write after the revision row exists.
#[derive(Debug, Clone)]
pub(crate) struct PendingBlocks {
    record_id: String,
    revision: u64,
    quantity: RecordingQuantity,
    start_ms: i64,
    inserts: Vec<(u64, u64, BlockReadings, String)>,
    /// Current blocks this revision replaces or removes: (window, part).
    closes: Vec<(u64, u64)>,
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Check readings against the recording's quantity and kind.
fn checked_readings(data: &DeviceRecordingData, readings: &[Reading]) -> Result<()> {
    let refuse = |message: String| Err(Error::refused(message));
    let mut previous = 0;
    for (index, reading) in readings.iter().enumerate() {
        if reading.offset_ms < previous {
            return refuse(format!("reading {index} comes before the reading ahead of it; readings are in time order"));
        }
        previous = reading.offset_ms;
        if reading.offset_ms > MAX_OFFSET_MS {
            return refuse(format!("reading {index} has an offset JavaScript cannot hold exactly"));
        }
        match (data.quantity, reading.value) {
            (RecordingQuantity::Position, ReadingValue::Position(lat, lon)) => {
                if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                    return refuse(format!("reading {index} is a position out of range"));
                }
            }
            (RecordingQuantity::Position, _) => {
                return refuse(format!("reading {index} of a position recording is not a position"))
            }
            (_, ReadingValue::Number(value)) if value.is_finite() => {}
            (_, ReadingValue::Number(_)) => return refuse(format!("reading {index} is not a finite number")),
            (_, ReadingValue::Position(..)) => {
                return refuse(format!(
                    "reading {index} is a position, but the recording is {}",
                    data.quantity.as_str()
                ))
            }
        }
        if data.reading_kind.has_duration() != reading.duration_ms.is_some() {
            return refuse(format!(
                "reading {index}: a {} reading {} a duration",
                data.reading_kind.as_str(),
                if data.reading_kind.has_duration() { "needs" } else { "has no" }
            ));
        }
    }
    Ok(())
}

/// The current blocks of a recording: (window, part) → (version, sha256).
fn current_blocks(connection: &Connection, record_id: &str) -> Result<Vec<(u64, u64, u64, String)>> {
    let mut statement = connection.prepare_cached(
        "SELECT window_index, part, valid_from_revision, sha256 FROM device_recording_blocks
         WHERE recording_id = ?1 AND valid_to_revision IS NULL ORDER BY window_index, part",
    )?;
    let rows = statement.query_map([record_id], |row| {
        Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64, row.get::<_, i64>(2)? as u64, row.get(3)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Fill a recording's block list, window, count, and end from its readings,
/// and plan the block rows. `readings` is none for a correction that keeps the
/// current readings, such as one that only links a workout.
pub(crate) fn prepare(
    tx: &Transaction<'_>,
    record_id: &str,
    revision: u64,
    data: &mut DeviceRecordingData,
    readings: Option<&[Reading]>,
) -> Result<PendingBlocks> {
    let current = if revision > 1 { current_blocks(tx, record_id)? } else { Vec::new() };
    let owned;
    let readings = match readings {
        Some(readings) => readings,
        None if revision > 1 => {
            owned = recording_readings(tx, record_id, None)?;
            &owned[..]
        }
        None => return Err(Error::refused(format!("The device recording {record_id} needs its readings"))),
    };
    checked_readings(data, readings)?;
    if revision > 1 {
        // The window length is fixed once per recording (D305).
        let window: Option<i64> = tx
            .query_row("SELECT window_ms FROM device_recordings WHERE record_id = ?1", [record_id], |row| row.get(0))
            .ok();
        if let Some(window) = window {
            data.window_ms = window as u64;
        }
    } else {
        data.window_ms = choose_window_ms(readings);
    }
    let start_ms = time::parse_utc_timestamp(&data.start_at)
        .ok_or_else(|| Error::refused("start_at is not a normalized UTC timestamp"))?;
    let mut refs = Vec::new();
    let mut inserts = Vec::new();
    let mut kept = std::collections::HashSet::new();
    for (window, part, block) in split_into_blocks(readings, data.window_ms) {
        let stored = BlockReadings::from_readings(&block);
        let text = stored.to_json();
        let sha = sha256_hex(&text);
        let existing = current.iter().find(|(w, p, _, _)| *w == window && *p == part);
        let version = match existing {
            Some((_, _, version, existing_sha)) if *existing_sha == sha => *version,
            _ => {
                inserts.push((window, part, stored, sha.clone()));
                revision
            }
        };
        kept.insert((window, part, version));
        refs.push(RecordingBlockRef {
            window_index: window,
            part,
            version,
            reading_count: block.len() as u64,
            first_offset_ms: block.first().map_or(0, |reading| reading.offset_ms),
            last_offset_ms: block.last().map_or(0, |reading| reading.offset_ms),
            sha256: sha,
        });
    }
    let closes = current
        .iter()
        .filter(|(window, part, version, _)| !kept.contains(&(*window, *part, *version)))
        .map(|(window, part, _, _)| (*window, *part))
        .collect();
    data.reading_count = refs.iter().map(|block| block.reading_count).sum();
    data.blocks = refs;
    let last = readings.iter().map(|reading| reading.offset_ms + reading.duration_ms.unwrap_or(0)).max().unwrap_or(0);
    data.end_at = time::format_utc_millis(start_ms + last as i64);
    Ok(PendingBlocks { record_id: record_id.to_string(), revision, quantity: data.quantity, start_ms, inserts, closes })
}

/// Write the planned block rows. The revision row must exist.
pub(crate) fn write(tx: &Transaction<'_>, pending: &PendingBlocks) -> Result<()> {
    for (window, part) in &pending.closes {
        tx.prepare_cached(
            "UPDATE device_recording_blocks SET valid_to_revision = ?1
             WHERE recording_id = ?2 AND window_index = ?3 AND part = ?4 AND valid_to_revision IS NULL",
        )?
        .execute(params![pending.revision as i64, pending.record_id, *window as i64, *part as i64])?;
    }
    for (window, part, readings, sha) in &pending.inserts {
        let first = pending.start_ms + *readings.offsets_ms.first().unwrap_or(&0) as i64;
        let last = pending.start_ms + *readings.offsets_ms.last().unwrap_or(&0) as i64;
        tx.prepare_cached(
            "INSERT INTO device_recording_blocks (recording_id, window_index, part, valid_from_revision,
               valid_to_revision, quantity, first_ms, last_ms, reading_count, sha256, readings_json)
             VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?
        .execute(params![
            pending.record_id,
            *window as i64,
            *part as i64,
            pending.revision as i64,
            pending.quantity.as_str(),
            first,
            last,
            readings.offsets_ms.len() as i64,
            sha,
            readings.to_json(),
        ])?;
    }
    Ok(())
}

/// The readings of a recording revision, or of the current revision, in order.
pub fn recording_readings(connection: &Connection, record_id: &str, revision: Option<u64>) -> Result<Vec<Reading>> {
    let quantity: String = connection
        .query_row("SELECT quantity FROM device_recordings WHERE record_id = ?1", [record_id], |row| row.get(0))
        .map_err(|_| Error::not_found(format!("device recording not found: {record_id}")))?;
    let quantity = RecordingQuantity::parse(&quantity).ok_or_else(|| Error::other("unknown recording quantity"))?;
    let sql = match revision {
        None => "SELECT readings_json FROM device_recording_blocks WHERE recording_id = ?1 AND valid_to_revision IS NULL ORDER BY window_index, part",
        Some(_) => "SELECT readings_json FROM device_recording_blocks WHERE recording_id = ?1 AND valid_from_revision <= ?2
                    AND (valid_to_revision IS NULL OR valid_to_revision > ?2) ORDER BY window_index, part",
    };
    let mut statement = connection.prepare_cached(sql)?;
    let mut rows = match revision {
        None => statement.query(params![record_id])?,
        Some(revision) => statement.query(params![record_id, revision as i64])?,
    };
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let text: String = row.get(0)?;
        let block: BlockReadings = serde_json::from_str(&text).map_err(|error| Error::other(error.to_string()))?;
        out.extend(block.readings(quantity).map_err(Error::other)?);
    }
    Ok(out)
}

/// One current block in a time range.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeBlock {
    pub recording_id: String,
    pub start_ms: i64,
    pub readings: Vec<Reading>,
}

/// The documented range query (spec section 14, release gate 1): the current
/// blocks of a quantity that hold a reading in `[from_ms, to_ms]`. It seeks the
/// partial index on `(quantity, first_ms)` within one maximum window of the
/// range, so it reads only those blocks.
pub const RANGE_BLOCKS_SQL: &str = "SELECT blocks.recording_id, recordings.start_ms, blocks.readings_json
     FROM device_recording_blocks AS blocks
     JOIN device_recordings AS recordings ON recordings.record_id = blocks.recording_id
     WHERE blocks.quantity = ?1 AND blocks.valid_to_revision IS NULL
       AND blocks.first_ms BETWEEN ?2 - 3600000 AND ?3 AND blocks.last_ms >= ?2
     ORDER BY blocks.recording_id, blocks.window_index, blocks.part";

/// The readings of a quantity between two instants, by recording, with only
/// the readings inside the range.
pub fn readings_in_range(
    connection: &Connection,
    quantity: RecordingQuantity,
    from_ms: i64,
    to_ms: i64,
) -> Result<Vec<RangeBlock>> {
    let mut statement = connection.prepare_cached(RANGE_BLOCKS_SQL)?;
    let mut rows = statement.query(params![quantity.as_str(), from_ms, to_ms])?;
    let mut out: Vec<RangeBlock> = Vec::new();
    while let Some(row) = rows.next()? {
        let recording_id: String = row.get(0)?;
        let start_ms: i64 = row.get(1)?;
        let text: String = row.get(2)?;
        let block: BlockReadings = serde_json::from_str(&text).map_err(|error| Error::other(error.to_string()))?;
        let readings: Vec<Reading> = block
            .readings(quantity)
            .map_err(Error::other)?
            .into_iter()
            .filter(|reading| {
                let at = start_ms + reading.offset_ms as i64;
                at >= from_ms && at <= to_ms
            })
            .collect();
        match out.last_mut() {
            Some(last) if last.recording_id == recording_id => last.readings.extend(readings),
            _ => out.push(RangeBlock { recording_id, start_ms, readings }),
        }
    }
    out.retain(|block| !block.readings.is_empty());
    Ok(out)
}

/// Check the current blocks of a recording against its record: the same
/// blocks, counts, and fingerprints, and readings that hash to the fingerprint.
pub(crate) fn check_blocks(
    connection: &Connection,
    record_id: &str,
    data: &DeviceRecordingData,
) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let mut statement = connection.prepare_cached(
        "SELECT window_index, part, valid_from_revision, reading_count, sha256, readings_json FROM device_recording_blocks
         WHERE recording_id = ?1 AND valid_to_revision IS NULL ORDER BY window_index, part",
    )?;
    let rows: Vec<(u64, u64, u64, u64, String, String)> = statement
        .query_map([record_id], |row| {
            Ok((
                row.get::<_, i64>(0)? as u64,
                row.get::<_, i64>(1)? as u64,
                row.get::<_, i64>(2)? as u64,
                row.get::<_, i64>(3)? as u64,
                row.get(4)?,
                row.get(5)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    if rows.len() != data.blocks.len() {
        problems.push(format!("has {} current blocks, but its record lists {}", rows.len(), data.blocks.len()));
        return Ok(problems);
    }
    for (row, listed) in rows.iter().zip(&data.blocks) {
        let (window, part, version, count, sha, text) = row;
        if (*window, *part, *version, *count)
            != (listed.window_index, listed.part, listed.version, listed.reading_count)
            || *sha != listed.sha256
        {
            problems.push(format!("block {window}.{part} does not match its record"));
        }
        if sha256_hex(text) != *sha {
            problems.push(format!("block {window}.{part} does not match its fingerprint"));
        }
    }
    Ok(problems)
}

/// Every block version of a recording, for export.
pub(crate) struct StoredBlock {
    pub window_index: u64,
    pub part: u64,
    pub valid_from_revision: u64,
    pub valid_to_revision: Option<u64>,
    pub reading_count: u64,
    pub sha256: String,
    pub readings_json: String,
}

pub(crate) fn all_blocks(connection: &Connection, record_id: &str) -> Result<Vec<StoredBlock>> {
    let mut statement = connection.prepare_cached(
        "SELECT window_index, part, valid_from_revision, valid_to_revision, reading_count, sha256, readings_json
         FROM device_recording_blocks WHERE recording_id = ?1 ORDER BY window_index, part, valid_from_revision",
    )?;
    let rows = statement.query_map([record_id], |row| {
        Ok(StoredBlock {
            window_index: row.get::<_, i64>(0)? as u64,
            part: row.get::<_, i64>(1)? as u64,
            valid_from_revision: row.get::<_, i64>(2)? as u64,
            valid_to_revision: row.get::<_, Option<i64>>(3)?.map(|value| value as u64),
            reading_count: row.get::<_, i64>(4)? as u64,
            sha256: row.get(5)?,
            readings_json: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Restore one stored block version, as an export wrote it.
pub(crate) fn insert_stored(
    tx: &Transaction<'_>,
    record_id: &str,
    quantity: RecordingQuantity,
    start_ms: i64,
    block: &StoredBlock,
) -> Result<()> {
    let readings: BlockReadings =
        serde_json::from_str(&block.readings_json).map_err(|error| Error::refused(error.to_string()))?;
    readings.readings(quantity).map_err(Error::refused)?;
    if sha256_hex(&block.readings_json) != block.sha256 || readings.offsets_ms.len() as u64 != block.reading_count {
        return Err(Error::refused(format!(
            "recording {record_id} block {}.{} does not match its fingerprint",
            block.window_index, block.part
        )));
    }
    let first = start_ms + *readings.offsets_ms.first().unwrap_or(&0) as i64;
    let last = start_ms + *readings.offsets_ms.last().unwrap_or(&0) as i64;
    tx.prepare_cached(
        "INSERT INTO device_recording_blocks (recording_id, window_index, part, valid_from_revision,
           valid_to_revision, quantity, first_ms, last_ms, reading_count, sha256, readings_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?
    .execute(params![
        record_id,
        block.window_index as i64,
        block.part as i64,
        block.valid_from_revision as i64,
        block.valid_to_revision.map(|value| value as i64),
        quantity.as_str(),
        first,
        last,
        block.reading_count as i64,
        block.sha256,
        block.readings_json,
    ])?;
    Ok(())
}

impl super::Store {
    /// The readings of a recording at a revision, or at its current revision.
    pub fn recording_readings(&self, record_id: &str, revision: Option<u64>) -> Result<Vec<Reading>> {
        recording_readings(self.connection(), record_id, revision)
    }

    /// The readings of a quantity between two instants, by recording.
    pub fn readings_in_range(&self, quantity: RecordingQuantity, from_ms: i64, to_ms: i64) -> Result<Vec<RangeBlock>> {
        readings_in_range(self.connection(), quantity, from_ms, to_ms)
    }
}
