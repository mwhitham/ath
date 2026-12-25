//! Which writes a recipient may make (D343, D344, D347).

use crate::json::Value;
use crate::model::RecordType;

use super::category::Category;
use super::classify::{record_class, Class};
use super::permission::{AccessDescription, AccessOperation, RecipientKind};

/// The record types a coach may author (D255, D347).
pub const COACH_RECORD_TYPES: &[RecordType] = &[
    RecordType::CoachingNote,
    RecordType::TrainingPlan,
    RecordType::PlannedSession,
    RecordType::Approval,
    RecordType::IntensityReference,
    RecordType::Event,
];

/// The record types a service may add: measured data and the sources and
/// devices it came from (D344).
pub const SERVICE_RECORD_TYPES: &[RecordType] = &[
    RecordType::Source,
    RecordType::SourceDevice,
    RecordType::PointMeasurement,
    RecordType::MeasurementSample,
    RecordType::SleepSession,
    RecordType::WorkoutSession,
    RecordType::ProviderSummary,
    RecordType::ProviderScore,
    RecordType::DeviceRecording,
];

fn category(record_type: RecordType, data: &Value) -> Result<Category, String> {
    match record_class(record_type, data) {
        Class::In(category, _) => Ok(category),
        Class::NeverShared => Err(format!("a {record_type} like this one is account identity, which is never shared")),
        Class::Unclassified => Err(format!(
            "this {record_type} holds a name Athletic Standard has not classified, so it cannot be shared yet"
        )),
    }
}

fn author_coach_id(data: &Value) -> Option<&str> {
    data.pointer("/authorship/author/coach_id").and_then(Value::as_str)
}

/// Check one write. `data` is the record's new data; `existing` is the
/// current data of the record a change or deletion names. A service's change
/// or deletion must also name a record it added, which the host checks.
pub fn check_write(
    access: &AccessDescription,
    operation: AccessOperation,
    record_type: RecordType,
    data: &Value,
    existing: Option<&Value>,
    now: &str,
) -> Result<(), String> {
    if access.is_full() {
        return Ok(());
    }
    if operation == AccessOperation::Read {
        return Err("a read is not a write".into());
    }
    match access.recipient_kind {
        RecipientKind::Person => {
            if !COACH_RECORD_TYPES.contains(&record_type) {
                return Err(format!(
                    "a coach writes coaching notes, plans, sessions, approvals, events, and intensity references, not a {record_type}"
                ));
            }
            if operation == AccessOperation::Delete {
                return Err("a coach withdraws a record instead of deleting it".into());
            }
            let mine = access.author_id.as_deref();
            if mine.is_none() || author_coach_id(data) != mine {
                return Err("a coach writes records under their own name only".into());
            }
            if operation == AccessOperation::Change {
                // A coach changes or withdraws only what they wrote (D347).
                if existing.and_then(author_coach_id) != mine {
                    return Err("a coach can change only records they wrote".into());
                }
                return Ok(());
            }
        }
        RecipientKind::Service => {
            if !SERVICE_RECORD_TYPES.contains(&record_type) {
                return Err(format!("a service adds measured data only, not a {record_type}"));
            }
            if matches!(record_type, RecordType::Source | RecordType::SourceDevice) {
                // A service names the sources of what it adds.
                let any = access.permissions.iter().any(|permission| permission.operations.contains(&operation));
                return if any { Ok(()) } else { Err(format!("this service may not {operation} records")) };
            }
        }
        RecipientKind::App => {}
    }
    let category = category(record_type, data)?;
    if !access.allows(category, operation, now) {
        return Err(format!("this permission does not let you {operation} {category} records"));
    }
    if let Some(existing) = existing {
        let before = self::category(record_type, existing)?;
        if before != category && !access.allows(before, operation, now) {
            return Err(format!("this permission does not let you {operation} {before} records"));
        }
    }
    Ok(())
}

/// Apply only the fields a limited app supplied. A filtered record is incomplete,
/// so replacing the stored data with that record would discard private fields.
/// Check both sides: changing a date or category cannot move a record into scope.
pub fn app_correction(
    access: &AccessDescription,
    current: &crate::model::CurrentRecord,
    fields: &Value,
    now: &str,
    lookup: &dyn super::RecordLookup,
) -> Result<Value, String> {
    let denied = "This app cannot make that change";
    let fields = fields.as_object().filter(|fields| !fields.is_empty()).ok_or(denied)?;
    if access.recipient_kind != RecipientKind::App || access.is_full() || current.is_deleted {
        return Err(denied.into());
    }
    let before = current.to_value();
    let mut after = before.clone();
    for (key, value) in fields {
        if value.is_null() {
            after["data"].as_object_mut().ok_or(denied)?.remove(key);
        } else {
            after["data"][key] = value.clone();
        }
    }
    let kind = current.record_type();
    let class = record_class(kind, &before["data"]);
    if class != record_class(kind, &after["data"]) {
        return Err(denied.into());
    }
    for version in [&before, &after] {
        let filter = super::Filter::new(access, now, lookup);
        let shown = filter.record(version).ok_or(denied)?;
        let day = super::record_day(kind, &version["data"], Some(&current.created_at));
        for key in fields.keys() {
            // Collections can contain hidden elements. Until there is a rule
            // for editing individual elements, accept only unchanged collections.
            let changed = before["data"].get(key) != after["data"].get(key);
            if version["data"].get(key) != shown["data"].get(key) {
                return Err(denied.into());
            }
            let required = match super::field_rule(kind, key) {
                Some(super::FieldRule::Record) => class,
                Some(super::FieldRule::In(class)) => class,
                Some(_) if !changed && version["data"].get(key).is_some() => continue,
                _ => return Err(denied.into()),
            };
            let Class::In(category, level) = required else { return Err(denied.into()) };
            if !access.reads(category, level, day.as_deref(), now)
                || !access.allows(category, AccessOperation::Change, now)
                || (changed && (version["data"][key].is_array() || version["data"][key].is_object()))
            {
                return Err(denied.into());
            }
        }
    }
    check_write(access, AccessOperation::Change, kind, &after["data"], Some(&before["data"]), now)?;
    Ok(after["data"].take())
}
