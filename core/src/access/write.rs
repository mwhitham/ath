//! Which writes a recipient may make (D343, D344, D347).

use crate::json::{Map, Value};
use crate::model::RecordType;

use super::category::Category;
use super::classify::{field_rules, record_class, record_day, Class, FieldRule};
use super::filter::free_text;
use super::permission::{AccessDescription, AccessOperation, RecipientKind};

/// The record types a coach may author (D255, D347).
pub const COACH_RECORD_TYPES: &[RecordType] = &[
    RecordType::CoachingNote,
    RecordType::TrainingPlan,
    RecordType::PlannedSession,
    RecordType::Approval,
    RecordType::IntensityReference,
    RecordType::Event,
    RecordType::NutritionTarget,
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
                    "a coach writes coaching notes, plans, sessions, approvals, events, intensity references, and nutrition targets, not a {record_type}"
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

/// The data an app's change saves (D374). Each field, and each part of an
/// object field, that the classification table puts in a category the app
/// may not read keeps its value in `existing`, or stays absent. A different
/// value sent for such a part is refused, because the app cannot see what it
/// would replace. Any other recipient's data is returned unchanged: a coach
/// writes only its own record types, and a service changes only what it
/// added.
pub fn keep_unread_parts(
    access: &AccessDescription,
    record_type: RecordType,
    data: &Value,
    existing: &Value,
    now: &str,
) -> Result<Value, String> {
    if access.is_full() || access.recipient_kind != RecipientKind::App {
        return Ok(data.clone());
    }
    let day = record_day(record_type, existing, None);
    let mut out = data.as_object().cloned().unwrap_or_default();
    keep_parts(access, field_rules(record_type), &mut out, existing.as_object(), day.as_deref(), now, "")?;
    Ok(Value::Object(out))
}

fn keep_parts(
    access: &AccessDescription,
    rules: &[(&str, FieldRule)],
    sent: &mut Map<String, Value>,
    current: Option<&Map<String, Value>>,
    day: Option<&str>,
    now: &str,
    prefix: &str,
) -> Result<(), String> {
    for (field, rule) in rules {
        let class = match rule {
            FieldRule::In(class) => *class,
            FieldRule::FreeText => free_text(),
            FieldRule::Parts(parts) => {
                let mut inner = sent.get(*field).and_then(Value::as_object).cloned().unwrap_or_default();
                let before = current.and_then(|current| current.get(*field)).and_then(Value::as_object);
                keep_parts(access, parts, &mut inner, before, day, now, &format!("{prefix}{field}."))?;
                if inner.is_empty() {
                    sent.remove(*field);
                } else {
                    sent.insert((*field).to_string(), Value::Object(inner));
                }
                continue;
            }
            _ => continue,
        };
        let readable = match class {
            Class::In(category, detail) => access.reads(category, detail, day, now),
            Class::NeverShared | Class::Unclassified => false,
        };
        if readable {
            continue;
        }
        let before = current.and_then(|current| current.get(*field));
        if sent.get(*field).is_some_and(|value| Some(value) != before) {
            return Err(format!("this app cannot read {prefix}{field}, so it cannot change it"));
        }
        match before {
            Some(value) => sent.insert((*field).to_string(), value.clone()),
            None => sent.remove(*field),
        };
    }
    Ok(())
}
