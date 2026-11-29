//! Read what the 3.0.0 workout operations need, then run them (D302).
//!
//! The intensity reference in effect is the one for the workout's sport and
//! machine on the workout's day in the athlete's time zone (D294). A maximum
//! heart rate with no sport is used when the sport has none of its own, and
//! the result says which was used (D320). A machine of `unknown` matches no
//! reference (D295). The resting heart rate for a load is the latest measured
//! resting heart rate on or before the workout's day. Nothing is estimated.

use rusqlite::{params, Connection, OptionalExtension};

use super::definition::OneRecordCalculation;
use super::methods::Profile;
use super::record::{stored_record, Context, MethodInputs, OneRecordResult, RecordedInputs, StoredRecord};
use super::recorded::{workout_recordings, ReadRecording};
use super::workout_ops::{self, ReferenceUsed, RestingUsed};
use crate::error::Result;
use crate::json::Value;
use crate::model::{EvidenceReference, IntensityQuantity, Machine, RecordData, RecordType, RecordingQuantity, Sport};

/// The workout's day in the athlete's time zone, else its UTC day.
fn local_date(start_at: &str, profile: &Profile) -> String {
    profile
        .time_zone
        .as_deref()
        .and_then(|zone| crate::view::calendar::calendar_date_in_zone(start_at, zone).ok())
        .unwrap_or_else(|| start_at.get(..10).unwrap_or(start_at).to_string())
}

fn sport_machine(data: &Value) -> (Option<Sport>, Option<Machine>) {
    super::recorded::sport_and_machine(data)
}

fn reference_used(found: crate::store::intensity::InEffect) -> ReferenceUsed {
    ReferenceUsed::new(
        EvidenceReference { record_id: found.record.record_id.clone(), revision: found.record.current_revision },
        &found.data,
    )
}

/// The reference in effect for a sport and machine, or the reason there is none.
fn reference(
    connection: &Connection,
    quantity: IntensityQuantity,
    sport: Option<Sport>,
    machine: Option<Machine>,
    date: &str,
    known_at: Option<&str>,
) -> Result<std::result::Result<ReferenceUsed, String>> {
    let name = quantity.as_str();
    if quantity.needs_sport() {
        if sport.is_none() {
            return Ok(Err(format!("{name}: the workout names no sport, so no {name} applies")));
        }
        if machine.is_none() || machine == Some(Machine::Unknown) {
            return Ok(Err(format!(
                "{name}: the workout's machine is unknown, and a {name} applies only to a known machine (D295)"
            )));
        }
    }
    let query = |sport: Option<Sport>, machine: Option<Machine>| crate::store::intensity::InEffectQuery {
        quantity,
        sport,
        machine,
        movement: None,
        on_date: date.to_string(),
        known_at: known_at.map(str::to_string),
    };
    let found = match crate::store::intensity::in_effect(connection, &query(sport, machine)) {
        Ok(found) => found,
        Err(error) => return Ok(Err(format!("{name}: {error}"))),
    };
    if let Some(found) = found {
        return Ok(Ok(reference_used(found)));
    }
    if quantity == IntensityQuantity::MaximumHeartRate && sport.is_some() {
        match crate::store::intensity::in_effect(connection, &query(None, None)) {
            Ok(Some(found)) => return Ok(Ok(reference_used(found))),
            Ok(None) => {}
            Err(error) => return Ok(Err(format!("{name}: {error}"))),
        }
    }
    let place = match (sport, machine) {
        (Some(sport), Some(machine)) => format!(" for {} on {}", sport.as_str(), machine.as_str()),
        _ => String::new(),
    };
    Ok(Err(format!("{name}: no {name} is in effect{place} on {date}; the athlete or a coach can set one")))
}

/// The latest measured resting heart rate on or before the end of `date`.
fn resting(connection: &Connection, date: &str, profile: &Profile) -> Result<Option<RestingUsed>> {
    let end = match profile.time_zone.as_deref() {
        Some(zone) => {
            let next = crate::view::calendar::next_calendar_date(date)?;
            crate::view::calendar::start_of_date_in_zone(&next, zone)?
        }
        None => format!("{}T23:59:59.999Z", date),
    };
    let row: Option<(String, i64, f64, String)> = connection
        .query_row(
            "SELECT records.record_id, records.current_revision, point_measurements.standard_value,
                    point_measurements.recorded_at
             FROM point_measurements JOIN records ON records.record_id = point_measurements.record_id
             WHERE point_measurements.quantity = 'resting_heart_rate' AND records.is_deleted = 0
               AND point_measurements.recorded_at <= ?1
             ORDER BY point_measurements.recorded_at DESC, records.record_id LIMIT 1",
            params![end],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    Ok(row.map(|(record_id, revision, bpm, recorded_at)| RestingUsed {
        record_id,
        revision: revision as u64,
        bpm,
        recorded_at,
    }))
}

/// Read what an operation needs besides its record.
pub(super) fn read(
    connection: &Connection,
    calculation: &OneRecordCalculation,
    record: &StoredRecord,
    profile: &Profile,
) -> Result<RecordedInputs> {
    use OneRecordCalculation::*;
    let mut inputs = RecordedInputs::default();
    if matches!(calculation, PlannedBlocksAgainstLaps) {
        return read_plan(connection, record, profile, inputs);
    }
    if record.record_type != RecordType::WorkoutSession.as_str() {
        inputs.problems.push(format!("this calculation runs on a workout_session, not a {}", record.record_type));
        return Ok(inputs);
    }
    let start_at = record.data.get("start_at").and_then(Value::as_str).unwrap_or_default().to_string();
    let date = local_date(&start_at, profile);
    let (sport, machine) = sport_machine(&record.data);
    let mut take = |found: std::result::Result<ReferenceUsed, String>, slot: &mut Option<ReferenceUsed>| match found {
        Ok(found) => *slot = Some(found),
        Err(problem) => inputs.problems.push(problem),
    };
    let mut maximum = None;
    let mut threshold = None;
    let mut capacity = None;
    match calculation {
        BestMeanEfforts { .. } => {}
        TimeInPowerZones { .. } => {
            take(reference(connection, IntensityQuantity::ThresholdPower, sport, machine, &date, None)?, &mut threshold)
        }
        TimeInZonesFromMaximumReference { .. } | BanisterTrimpFromReferences { .. } => {
            take(reference(connection, IntensityQuantity::MaximumHeartRate, sport, machine, &date, None)?, &mut maximum)
        }
        WorkCapacityBalance { .. } => {
            take(
                reference(connection, IntensityQuantity::ThresholdPower, sport, machine, &date, None)?,
                &mut threshold,
            );
            take(
                reference(connection, IntensityQuantity::WorkCapacityAboveThreshold, sport, machine, &date, None)?,
                &mut capacity,
            );
        }
        _ => {}
    }
    inputs.maximum = maximum;
    inputs.threshold = threshold;
    inputs.capacity = capacity;
    if matches!(calculation, BanisterTrimpFromReferences { .. }) {
        inputs.resting = resting(connection, &date, profile)?;
        if inputs.resting.is_none() {
            inputs.problems.push(format!(
                "resting_heart_rate: no measured resting heart rate on or before {date}; it is not estimated"
            ));
        }
    }
    let id = &record.record_id;
    match calculation {
        BestMeanEfforts { .. } => {
            inputs.power = workout_recordings(connection, id, RecordingQuantity::Power)?;
            inputs.speed = workout_recordings(connection, id, RecordingQuantity::Speed)?;
            if inputs.power.is_empty() && inputs.speed.is_empty() {
                inputs.problems.push("the workout has no power or speed recording".into());
            }
        }
        TimeInPowerZones { .. } | WorkCapacityBalance { .. } => {
            inputs.power = workout_recordings(connection, id, RecordingQuantity::Power)?;
            if inputs.power.is_empty() {
                inputs.problems.push("the workout has no power recording".into());
            }
        }
        TimeInZonesFromMaximumReference { .. } | BanisterTrimpFromReferences { .. } => {
            inputs.heart_rate = workout_recordings(connection, id, RecordingQuantity::HeartRate)?;
            if inputs.heart_rate.is_empty() && record.data.get("heart_rate_samples").is_none() {
                inputs.problems.push("the workout has no heart-rate recording or heart_rate_samples".into());
            }
        }
        _ => {}
    }
    Ok(inputs)
}

/// A planned session: the workout that carried it out, and each percent
/// target worked out from the reference in effect when the workout started,
/// or the revision the target pins (D300).
fn read_plan(
    connection: &Connection,
    record: &StoredRecord,
    profile: &Profile,
    mut inputs: RecordedInputs,
) -> Result<RecordedInputs> {
    if record.record_type != RecordType::PlannedSession.as_str() {
        inputs.problems.push(format!("this calculation runs on a planned_session, not a {}", record.record_type));
        return Ok(inputs);
    }
    let Some(workout_id) = record.data.get("completed_workout_session_id").and_then(Value::as_str) else {
        inputs.problems.push("completed_workout_session_id: the planned session names no completed workout".into());
        return Ok(inputs);
    };
    let workout = match stored_record(connection, workout_id) {
        Ok(workout) => workout,
        Err(_) => {
            inputs.problems.push(format!("the completed workout {workout_id} is not a current record"));
            return Ok(inputs);
        }
    };
    let start_at = workout.data.get("start_at").and_then(Value::as_str).unwrap_or_default().to_string();
    let date = local_date(&start_at, profile);
    let session = sport_machine(&record.data);
    let steps =
        workout_ops::planned_steps(record.data.get("blocks").and_then(Value::as_array).map_or(&[], Vec::as_slice));
    for step in &steps {
        let own = sport_machine(step);
        let (sport, machine) = if own.0.is_some() { own } else { session };
        for target in step.get("targets").and_then(Value::as_array).into_iter().flatten() {
            if target.get("unit").and_then(Value::as_str) != Some("%") {
                continue;
            }
            let Some(quantity) = target.get("relative_to").and_then(Value::as_str).and_then(IntensityQuantity::parse)
            else {
                inputs.resolved_targets.push(None);
                continue;
            };
            let found = match target.get("relative_to_record") {
                Some(pinned) => pinned_reference(connection, pinned)?,
                None => reference(connection, quantity, sport, machine, &date, Some(&start_at))?,
            };
            match found {
                Ok(reference) => {
                    let low = target.get("low").and_then(Value::as_f64).unwrap_or_default() / 100.0 * reference.value;
                    let high = target.get("high").and_then(Value::as_f64).unwrap_or_default() / 100.0 * reference.value;
                    inputs.resolved_targets.push(Some((low, high, reference.unit.clone(), reference)));
                }
                Err(problem) => {
                    // A missing reference leaves its target unmeasured; the
                    // rest still compare.
                    inputs.notes.push(problem);
                    inputs.resolved_targets.push(None);
                }
            }
        }
    }
    inputs.workout = Some(workout);
    Ok(inputs)
}

/// The exact revision a target pins.
fn pinned_reference(connection: &Connection, pinned: &Value) -> Result<std::result::Result<ReferenceUsed, String>> {
    let (Some(record_id), Some(revision)) =
        (pinned.get("record_id").and_then(Value::as_str), pinned.get("revision").and_then(Value::as_u64))
    else {
        return Ok(Err("a target pins an intensity reference without a record and revision".into()));
    };
    let text: Option<String> = connection
        .query_row(
            "SELECT record_json FROM record_revisions WHERE record_id = ?1 AND revision = ?2",
            params![record_id, revision as i64],
            |row| row.get(0),
        )
        .optional()?;
    let Some(text) = text else {
        return Ok(Err(format!("the pinned intensity reference {record_id} revision {revision} was not found")));
    };
    let RecordData::IntensityReference(data) =
        RecordData::decode(RecordType::IntensityReference, &crate::json::parse(&text)?)?
    else {
        return Ok(Err(format!("{record_id} is not an intensity reference")));
    };
    Ok(Ok(ReferenceUsed::new(EvidenceReference { record_id: record_id.to_string(), revision }, &data)))
}

fn note_recordings(context: &mut Context<'_>, recordings: &[ReadRecording]) {
    context.inputs.extend(recordings.iter().map(|recording| recording.reference.clone()));
}

fn note_reference(context: &mut Context<'_>, reference: &Option<ReferenceUsed>) {
    if let Some(reference) = reference {
        context.inputs.push(EvidenceReference { record_id: reference.record_id.clone(), revision: reference.revision });
    }
}

/// The recording with the most covered seconds, when a workout has two.
fn main_recording(recordings: &[ReadRecording], max_gap_s: u64) -> Option<&ReadRecording> {
    recordings.iter().max_by_key(|recording| recording.grid(max_gap_s).covered_seconds())
}

/// Run an operation on inputs already read.
pub(super) fn run(
    context: &mut Context<'_>,
    calculation: &OneRecordCalculation,
    record: &StoredRecord,
    extra: &MethodInputs,
) -> Option<OneRecordResult> {
    use OneRecordCalculation::*;
    let inputs = &extra.recorded;
    context.missing.extend(inputs.problems.iter().cloned());
    context.exclusions.extend(inputs.notes.iter().cloned());
    note_reference(context, &inputs.maximum);
    note_reference(context, &inputs.threshold);
    note_reference(context, &inputs.capacity);
    if let Some(resting) = &inputs.resting {
        context.inputs.push(EvidenceReference { record_id: resting.record_id.clone(), revision: resting.revision });
    }
    if !inputs.problems.is_empty() {
        return None;
    }
    // What each operation cannot run without, named when it was not read.
    let needed: &[(&str, bool)] = match calculation {
        TimeInPowerZones { .. } => &[("threshold_power", inputs.threshold.is_none())],
        TimeInZonesFromMaximumReference { .. } => &[("maximum_heart_rate", inputs.maximum.is_none())],
        BanisterTrimpFromReferences { .. } => {
            &[("maximum_heart_rate", inputs.maximum.is_none()), ("resting_heart_rate", inputs.resting.is_none())]
        }
        WorkCapacityBalance { .. } => &[
            ("threshold_power", inputs.threshold.is_none()),
            ("work_capacity_above_threshold", inputs.capacity.is_none()),
        ],
        PlannedBlocksAgainstLaps => &[("completed_workout_session_id", inputs.workout.is_none())],
        _ => &[],
    };
    let absent: Vec<String> = needed.iter().filter(|(_, absent)| *absent).map(|(name, _)| name.to_string()).collect();
    if !absent.is_empty() {
        context.missing.extend(absent);
        return None;
    }
    match calculation {
        BestMeanEfforts { durations_s, max_gap_s } => {
            note_recordings(context, &inputs.power);
            note_recordings(context, &inputs.speed);
            let result = workout_ops::best_mean_efforts(
                &[("power", "W", &inputs.power), ("speed", "m/s", &inputs.speed)],
                durations_s,
                *max_gap_s,
            );
            Some(OneRecordResult::BestEfforts(result))
        }
        TimeInPowerZones { cuts, max_gap_s } => {
            note_recordings(context, &inputs.power);
            let recording = main_recording(&inputs.power, *max_gap_s)?;
            let threshold = inputs.threshold.clone()?;
            Some(OneRecordResult::PowerZones(workout_ops::time_in_power_zones(
                &recording.grid(*max_gap_s),
                threshold,
                cuts,
                *max_gap_s,
            )))
        }
        TimeInZonesFromMaximumReference { cuts, max_gap_ms } => {
            note_recordings(context, &inputs.heart_rate);
            let (samples, from) = workout_ops::heart_rate_samples(&record.data, &inputs.heart_rate);
            let maximum = inputs.maximum.clone()?;
            Some(OneRecordResult::ReferenceZones(workout_ops::time_in_zones_from_reference(
                &record.data,
                &samples,
                from,
                maximum,
                cuts,
                *max_gap_ms,
            )))
        }
        BanisterTrimpFromReferences { max_gap_ms, male, female } => {
            note_recordings(context, &inputs.heart_rate);
            let weighting = match extra.profile.sex.as_deref() {
                Some("male") => ("male", male.0, male.1),
                Some("female") => ("female", female.0, female.1),
                _ => {
                    context
                        .missing
                        .push("athlete_profile.sex, which chooses Banister's weighting; it is not guessed".into());
                    return None;
                }
            };
            let (samples, from) = workout_ops::heart_rate_samples(&record.data, &inputs.heart_rate);
            match workout_ops::banister_trimp(
                &record.data,
                &samples,
                from,
                inputs.maximum.clone()?,
                inputs.resting.clone()?,
                weighting,
                *max_gap_ms,
            ) {
                Ok(result) => Some(OneRecordResult::ReferenceTrimp(result)),
                Err(problem) => {
                    context.missing.push(problem);
                    None
                }
            }
        }
        WorkCapacityBalance { max_gap_s } => {
            note_recordings(context, &inputs.power);
            let recording = main_recording(&inputs.power, *max_gap_s)?;
            Some(OneRecordResult::Balance(workout_ops::work_capacity_balance(
                &recording.grid(*max_gap_s),
                inputs.threshold.clone()?,
                inputs.capacity.clone()?,
                *max_gap_s,
            )))
        }
        PlannedBlocksAgainstLaps => {
            let workout = inputs.workout.as_ref()?;
            context.inputs.push(EvidenceReference { record_id: workout.record_id.clone(), revision: workout.revision });
            let steps = workout_ops::planned_steps(
                record.data.get("blocks").and_then(Value::as_array).map_or(&[], Vec::as_slice),
            );
            let laps = workout.data.get("segments").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut resolved = inputs.resolved_targets.iter().cloned();
            for reference in inputs.resolved_targets.iter().flatten() {
                context.inputs.push(EvidenceReference {
                    record_id: reference.3.record_id.clone(),
                    revision: reference.3.revision,
                });
            }
            let result = workout_ops::plan_against_laps(&workout.record_id, &steps, &laps, &mut |_, _| {
                resolved.next().flatten()
            });
            Some(OneRecordResult::Plan(result))
        }
        _ => None,
    }
}
