//! Which writes a recipient may make (D343, D344, D347).

use std::collections::BTreeSet;

use crate::json::{Map, Value};
use crate::model::RecordType;

use super::category::Category;
use super::classify::{
    field_rule, record_class, record_day, source_summary_class, supplied_field_class, Class, FieldRule,
};
use super::filter::{free_text, Filter, RecordLookup};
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

/// The data an app's change saves (D374). The app sends a complete record as
/// it sees it. For each field, and each part of an object field:
///
/// - When the app sent back exactly what it was shown, the stored value is
///   kept, with every part the app cannot read.
/// - When the app changed a value it could see in full, the new value is
///   saved. A new link must name a record the app can see, and a new supplied
///   field or summary must be one the app can read.
/// - When the app changed a value with hidden parts, the hidden parts are put
///   back item by item: links to records it cannot see, supplied fields and
///   summaries it cannot read, and the hidden summaries of each lap when the
///   laps stay in place. Any other change to such a value is refused, because
///   the app cannot see what it would replace.
///
/// `lookup` answers which linked records the app can see. Any other
/// recipient's data is returned unchanged: a coach writes only its own record
/// types, and a service changes only what it added.
pub fn keep_unread_parts(
    access: &AccessDescription,
    record_type: RecordType,
    data: &Value,
    existing: &Value,
    now: &str,
    lookup: &dyn RecordLookup,
) -> Result<Value, String> {
    if access.is_full() || access.recipient_kind != RecipientKind::App {
        return Ok(data.clone());
    }
    let merge = Merge {
        filter: Filter::new(access, now, lookup),
        record_type,
        main: record_class(record_type, existing),
        day: record_day(record_type, existing, None),
    };
    let own = merge.filter.is_own(existing);
    let sent = data.as_object().cloned().unwrap_or_default();
    let stored = existing.as_object().cloned().unwrap_or_default();
    let mut out = Map::new();
    for name in sent.keys().chain(stored.keys()).collect::<BTreeSet<_>>() {
        let rule = field_rule(record_type, name);
        if let Some(value) = merge.field(rule, name, sent.get(name), stored.get(name), own)? {
            out.insert(name.clone(), value);
        }
    }
    Ok(Value::Object(out))
}

struct Merge<'a> {
    filter: Filter<'a>,
    record_type: RecordType,
    main: Class,
    day: Option<String>,
}

impl Merge<'_> {
    fn reads(&self, class: Class) -> bool {
        self.filter.reads(class, self.day.as_deref())
    }

    /// The saved value of one field or part. `rule` is `None` for a name the
    /// classification table does not list, which the app never sees.
    fn field(
        &self,
        rule: Option<FieldRule>,
        path: &str,
        sent: Option<&Value>,
        stored: Option<&Value>,
        own: bool,
    ) -> Result<Option<Value>, String> {
        let Some(rule) = rule else {
            return if sent.is_none() || sent == stored { Ok(stored.cloned()) } else { Err(cannot_read(path)) };
        };
        let shown = stored
            .and_then(|stored| self.filter.kept(self.record_type, self.main, rule, stored, self.day.as_deref(), own));
        if sent == shown.as_ref() {
            return Ok(stored.cloned());
        }
        let whole = shown.as_ref() == stored;
        match rule {
            FieldRule::Parts(parts) => self.parts(parts, path, sent, stored, own),
            FieldRule::Links => self.links(path, sent, stored),
            FieldRule::Supplied => self.supplied(path, sent, stored),
            FieldRule::Summaries => self.summaries(path, sent, stored).map(Some),
            FieldRule::Segments => self.segments(path, sent, stored, whole),
            FieldRule::In(class) if !self.reads(class) => Err(cannot_read(path)),
            FieldRule::FreeText if !self.reads(free_text()) => Err(cannot_read(path)),
            FieldRule::Link if whole => match sent {
                Some(Value::String(id)) if !self.filter.sees(id) => Err(cannot_link(path)),
                _ => Ok(sent.cloned()),
            },
            _ if whole => Ok(sent.cloned()),
            _ => Err(format!("this app cannot see all of {path}, so it cannot change it")),
        }
    }

    fn parts(
        &self,
        parts: &[(&str, FieldRule)],
        path: &str,
        sent: Option<&Value>,
        stored: Option<&Value>,
        own: bool,
    ) -> Result<Option<Value>, String> {
        let sent = object(path, sent)?;
        let stored = stored.and_then(Value::as_object);
        let mut out = Map::new();
        let names: BTreeSet<&String> =
            sent.iter().flat_map(|map| map.keys()).chain(stored.into_iter().flat_map(|map| map.keys())).collect();
        for name in names {
            let rule = parts.iter().find(|(part, _)| part == name).map(|(_, rule)| *rule);
            let part = format!("{path}.{name}");
            let value =
                self.field(rule, &part, sent.and_then(|map| map.get(name)), stored.and_then(|map| map.get(name)), own)?;
            if let Some(value) = value {
                out.insert(name.clone(), value);
            }
        }
        Ok((!out.is_empty()).then_some(Value::Object(out)))
    }

    fn links(&self, path: &str, sent: Option<&Value>, stored: Option<&Value>) -> Result<Option<Value>, String> {
        let mut out = Vec::new();
        for id in array(path, sent)? {
            if !id.as_str().is_some_and(|id| self.filter.sees(id)) {
                return Err(cannot_link(path));
            }
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
        for id in stored.and_then(Value::as_array).into_iter().flatten() {
            let hidden = !id.as_str().is_some_and(|id| self.filter.sees(id));
            if hidden && !out.contains(id) {
                out.push(id.clone());
            }
        }
        Ok((!out.is_empty()).then_some(Value::Array(out)))
    }

    fn supplied(&self, path: &str, sent: Option<&Value>, stored: Option<&Value>) -> Result<Option<Value>, String> {
        let class = |key: &str| supplied_field_class(self.record_type, key, self.main);
        let mut out = Map::new();
        for (key, value) in object(path, sent)?.into_iter().flatten() {
            if !self.reads(class(key)) {
                return Err(cannot_read(&format!("{path}.{key}")));
            }
            out.insert(key.clone(), value.clone());
        }
        for (key, value) in stored.and_then(Value::as_object).into_iter().flatten() {
            if !self.reads(class(key)) {
                out.insert(key.clone(), value.clone());
            }
        }
        Ok((!out.is_empty()).then_some(Value::Object(out)))
    }

    fn summary_readable(&self, summary: &Value) -> bool {
        let name = summary.get("summary_type").and_then(Value::as_str).unwrap_or_default();
        self.reads(source_summary_class(self.record_type, name, self.main))
    }

    fn summaries(&self, path: &str, sent: Option<&Value>, stored: Option<&Value>) -> Result<Value, String> {
        let mut out = Vec::new();
        for summary in array(path, sent)? {
            if !self.summary_readable(summary) {
                let name = summary.get("summary_type").and_then(Value::as_str).unwrap_or("unnamed");
                return Err(format!("this app cannot read the {name} summary, so it cannot add it to {path}"));
            }
            out.push(summary.clone());
        }
        let hidden =
            stored.and_then(Value::as_array).into_iter().flatten().filter(|summary| !self.summary_readable(summary));
        out.extend(hidden.cloned());
        Ok(Value::Array(out))
    }

    /// Laps are kept with the record; only their summaries are filtered. The
    /// hidden summaries of each lap go back to the lap at the same place, so
    /// the app may edit laps but not add or remove them while any lap holds a
    /// summary it cannot read.
    fn segments(
        &self,
        path: &str,
        sent: Option<&Value>,
        stored: Option<&Value>,
        whole: bool,
    ) -> Result<Option<Value>, String> {
        let sent_laps = array(path, sent)?;
        let stored_laps: Vec<&Value> = stored.and_then(Value::as_array).into_iter().flatten().collect();
        if !whole && sent_laps.len() != stored_laps.len() {
            return Err(format!("this app cannot read every summary in {path}, so it cannot add or remove laps"));
        }
        let mut out = Vec::new();
        for (index, lap) in sent_laps.iter().enumerate() {
            let place = format!("{path}[{index}]");
            let mut lap = object(&place, Some(lap))?.cloned().unwrap_or_default();
            let before = stored_laps.get(index).and_then(|lap| lap.get("source_reported_summaries"));
            let summaries = format!("{place}.source_reported_summaries");
            let merged =
                self.summaries(&summaries, lap.get("source_reported_summaries"), if whole { None } else { before })?;
            if lap.contains_key("source_reported_summaries") || merged.as_array().is_some_and(|list| !list.is_empty()) {
                lap.insert("source_reported_summaries".into(), merged);
            }
            out.push(Value::Object(lap));
        }
        Ok(sent.map(|_| Value::Array(out)))
    }
}

fn object<'v>(path: &str, value: Option<&'v Value>) -> Result<Option<&'v Map<String, Value>>, String> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => Err(format!("{path} must be an object")),
    }
}

fn array<'v>(path: &str, value: Option<&'v Value>) -> Result<&'v [Value], String> {
    match value {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(format!("{path} must be a list")),
    }
}

fn cannot_read(path: &str) -> String {
    format!("this app cannot read {path}, so it cannot change it")
}

fn cannot_link(path: &str) -> String {
    format!("this app cannot see the record named in {path}, so it cannot link to it")
}
