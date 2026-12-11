//! Matching rules that need what the database already holds.
//!
//! A reader never opens the athlete database. These rules run while matching,
//! inside its read transaction:
//!
//! - [`Linker`]: a device recording names the workout it belongs to. The
//!   reader knows only the workout's staged ID; matching gives it its stored
//!   or new ID, and the recording is rewritten to match. A recording whose
//!   workout is left out is left out with it.
//! - [`DeviceSettings`]: a device setting is written only when the device's
//!   own value changed (D303), and a device's maximum heart rate setting is
//!   not written over a maximum from a test, the recordings, or a person
//!   (D321).
//! - [`workout_with_same_file`]: a workout whose file fingerprint is already
//!   stored is the same file under another name (D307).
//! - [`fill_machine_default`]: a workout whose label gives a sport but no
//!   machine takes the athlete's saved default for that sport (D297).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};

use crate::error::Result;
use crate::json::Value;
use crate::model::{IntensityBasis, IntensityQuantity, IntensityReferenceData, Machine, RecordData, RecordType, Sport};
use crate::store::intensity::{in_effect, InEffectQuery};

/// The stored or new ID of each staged workout, or none when it was left out.
#[derive(Debug, Default)]
pub(crate) struct Linker {
    workouts: HashMap<String, Option<String>>,
}

/// What linking did to a staged row.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Linked {
    Kept,
    /// The row names a workout that matching left out.
    WorkoutLeftOut,
}

impl Linker {
    /// Note a workout row's decision: its staged ID and the ID it now has.
    pub fn note(&mut self, record_type: &str, staged_id: &str, decided: Option<&str>) {
        if record_type == RecordType::WorkoutSession.as_str() {
            self.workouts.insert(staged_id.to_string(), decided.map(str::to_string));
        }
    }

    /// Point a device recording at its workout's decided ID.
    pub fn link(&self, record_type: &str, data: &mut Value) -> Linked {
        if record_type != RecordType::DeviceRecording.as_str() {
            return Linked::Kept;
        }
        let Some(staged) = data.get("workout_session_id").and_then(Value::as_str).map(str::to_string) else {
            return Linked::Kept;
        };
        match self.workouts.get(&staged) {
            Some(Some(decided)) => {
                data["workout_session_id"] = Value::String(decided.clone());
                Linked::Kept
            }
            Some(None) => Linked::WorkoutLeftOut,
            // A workout stored before this import.
            None => Linked::Kept,
        }
    }
}

/// What the device setting rule decided.
#[derive(Debug, PartialEq)]
pub(crate) enum Setting {
    Write,
    /// The device's own value has not changed; nothing is written.
    Unchanged,
    /// A stronger maximum is in effect; the line says so.
    Weaker(String),
}

/// A device setting this import writes: its quantity, sport, machine,
/// effective date, and value.
type Written = (IntensityQuantity, Option<Sport>, Option<Machine>, String, f64);

/// The device settings this import writes, so a setting repeated in several
/// files is written once.
#[derive(Debug, Default)]
pub(crate) struct DeviceSettings {
    written: Vec<Written>,
}

/// Date a device setting: the workout's date in the athlete's time zone, or
/// its UTC date when the profile names no time zone.
pub(crate) fn date_device_setting(connection: &Connection, data: &mut Value, at: &str) -> Result<()> {
    let date = match crate::follow_up::default_time_zone(connection)? {
        Some(zone) => crate::view::calendar::calendar_date_in_zone(at, &zone)?,
        None => at.get(..10).unwrap_or(at).to_string(),
    };
    data["effective_date"] = Value::String(date);
    Ok(())
}

impl DeviceSettings {
    /// Decide one new device setting, already dated.
    pub fn decide(&mut self, connection: &Connection, data: &Value, label: &str) -> Result<Setting> {
        let RecordData::IntensityReference(setting) = RecordData::decode(RecordType::IntensityReference, data)? else {
            return Ok(Setting::Write);
        };
        let date = setting.effective_date.clone();
        let same = |quantity: IntensityQuantity, sport: Option<Sport>, machine: Option<Machine>| {
            quantity == setting.quantity && sport == setting.sport && machine == setting.machine
        };
        // The device's own latest value on or before this date.
        let mut latest: Option<(String, f64)> = None;
        let mut consider = |effective: &str, value: f64| {
            if effective <= date.as_str() && latest.as_ref().is_none_or(|(best, _)| effective >= best.as_str()) {
                latest = Some((effective.to_string(), value));
            }
        };
        for stored in stored_device_values(connection, setting.quantity)? {
            if same(stored.quantity, stored.sport, stored.machine) {
                consider(&stored.effective_date, stored.value);
            }
        }
        for (quantity, sport, machine, effective, value) in &self.written {
            if same(*quantity, *sport, *machine) {
                consider(effective, *value);
            }
        }
        if latest.is_some_and(|(_, value)| value == setting.value) {
            return Ok(Setting::Unchanged);
        }
        if setting.quantity == IntensityQuantity::MaximumHeartRate {
            let query = InEffectQuery {
                quantity: setting.quantity,
                sport: setting.sport,
                machine: setting.machine,
                movement: None,
                on_date: date.clone(),
                known_at: None,
            };
            let stronger =
                match in_effect(connection, &query) {
                    Ok(Some(found)) => matches!(
                        found.data.basis,
                        IntensityBasis::Test | IntensityBasis::Recorded | IntensityBasis::Set
                    )
                    .then(|| {
                        format!("{} bpm ({})", crate::json::format_number(found.data.value), found.data.basis.as_str())
                    }),
                    Ok(None) => None,
                    // Two maximums on one date: the record cannot say which is
                    // meant, so the device does not add a third.
                    Err(_) => Some("two maximums with the same date".to_string()),
                };
            if let Some(stronger) = stronger {
                return Ok(Setting::Weaker(format!(
                    "{label}: the device's maximum heart rate setting is {} bpm; the maximum in effect is {stronger}, so the setting was not saved",
                    crate::json::format_number(setting.value)
                )));
            }
        }
        self.written.push((setting.quantity, setting.sport, setting.machine, date, setting.value));
        Ok(Setting::Write)
    }
}

/// Every current device-basis intensity reference of a quantity.
fn stored_device_values(connection: &Connection, quantity: IntensityQuantity) -> Result<Vec<IntensityReferenceData>> {
    let mut statement = connection.prepare_cached(
        "SELECT record_revisions.record_json FROM records
         JOIN record_revisions ON record_revisions.record_id = records.record_id
          AND record_revisions.revision = records.current_revision
         WHERE records.record_type = 'intensity_reference' AND records.is_deleted = 0
           AND json_extract(record_revisions.record_json, '$.quantity') = ?1
           AND json_extract(record_revisions.record_json, '$.basis') = 'device'",
    )?;
    let texts = statement
        .query_map([quantity.as_str()], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = Vec::new();
    for text in texts {
        if let RecordData::IntensityReference(data) =
            RecordData::decode(RecordType::IntensityReference, &crate::json::parse(&text)?)?
        {
            out.push(data);
        }
    }
    Ok(out)
}

/// Fill an unknown machine from the athlete's saved default for the workout's
/// sport, with `field_basis.machine: preference_default` (D297). A source's
/// own machine is never replaced.
pub(crate) fn fill_machine_default(preferences: Option<&crate::model::AthletePreferences>, data: &mut Value) {
    if data.get("machine").and_then(Value::as_str) != Some(Machine::Unknown.as_str()) {
        return;
    }
    let Some(sport) = data.get("sport").and_then(Value::as_str).and_then(Sport::parse) else { return };
    let Some(default) = crate::follow_up::default_machine(preferences, sport) else { return };
    if default.machine == Machine::Unknown {
        return;
    }
    data["machine"] = Value::String(default.machine.as_str().into());
    if let Some(details) = &default.machine_details {
        data["machine_details"] = crate::json::to_value(details);
    }
    if !data.get("field_basis").is_some_and(Value::is_object) {
        data["field_basis"] = Value::Object(Default::default());
    }
    data["field_basis"]["machine"] = Value::String("preference_default".into());
}

/// A current workout an import by the same route stored from a file with this
/// fingerprint: its ID and file name. Another route's workout from the same
/// file is a different source's record of it, so it does not count.
pub(crate) fn workout_with_same_file(
    connection: &Connection,
    sha256: &str,
    match_key_method: &str,
) -> Result<Option<(String, String)>> {
    let found: Option<(String, String)> = connection
        .query_row(
            "SELECT workout_sessions.record_id, record_revisions.record_json FROM workout_sessions
             JOIN records ON records.record_id = workout_sessions.record_id
             JOIN record_revisions ON record_revisions.record_id = records.record_id
              AND record_revisions.revision = records.current_revision
             WHERE workout_sessions.original_file_sha256 = ?1 AND records.is_deleted = 0
               AND EXISTS (SELECT 1 FROM record_import_keys AS keys
                           WHERE keys.record_id = records.record_id AND keys.match_key_method = ?2)
             ORDER BY records.created_at, records.record_id LIMIT 1",
            [sha256, match_key_method],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((record_id, text)) = found else { return Ok(None) };
    let stored = crate::json::parse(&text)?;
    let name = stored
        .pointer("/original_file/file_name")
        .and_then(Value::as_str)
        .or_else(|| stored.get("name").and_then(Value::as_str))
        .unwrap_or_default()
        .to_string();
    Ok(Some((record_id, name)))
}
