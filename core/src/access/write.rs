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
    if access.recipient_kind == RecipientKind::App && operation == AccessOperation::Add {
        let added = Added { access, record_type, main: record_class(record_type, data), now };
        for (name, value) in data.as_object().into_iter().flatten() {
            added.field(field_rule(record_type, name), name, value)?;
        }
    }
    Ok(())
}

/// The parts of a record an app adds (D405). Each part the
/// classification table puts in its own category needs add access to that
/// category, as the record's main category does: a field such as a workout's
/// `route`, each supplied field and summary by its name, and a named time zone,
/// which is `location`. A part the table does not classify, or account
/// identity, is refused. Free text is the app's own words for the athlete, so
/// the app may write it, though it cannot read it back. A change is checked
/// part by part in [`keep_unread_parts`] instead.
struct Added<'a> {
    access: &'a AccessDescription,
    record_type: RecordType,
    main: Class,
    now: &'a str,
}

impl Added<'_> {
    fn class(&self, class: Class, path: &str) -> Result<(), String> {
        match class {
            Class::In(category, _) if self.access.allows(category, AccessOperation::Add, self.now) => Ok(()),
            Class::In(category, _) => Err(format!("this app may not add {category}, so it cannot add {path}")),
            Class::NeverShared => Err(format!("{path} is account identity, which an app cannot add")),
            Class::Unclassified => {
                Err(format!("{path} is a name Athletic Standard has not classified, so an app cannot add it"))
            }
        }
    }

    fn zones(&self, value: &Value, path: &str) -> Result<(), String> {
        let mut zones = Vec::new();
        time_zones(value, String::new(), &mut zones);
        if zones.is_empty() {
            return Ok(());
        }
        self.class(ZONE, &format!("the time zone name in {path}"))
    }

    fn summaries(&self, value: &Value, path: &str) -> Result<(), String> {
        for summary in value.as_array().into_iter().flatten() {
            let name = summary.get("summary_type").and_then(Value::as_str).unwrap_or("unnamed");
            let class = source_summary_class(self.record_type, name, self.main);
            self.class(class, &format!("the {name} summary in {path}"))?;
        }
        Ok(())
    }

    fn field(&self, rule: Option<FieldRule>, path: &str, value: &Value) -> Result<(), String> {
        let Some(rule) = rule else { return self.class(Class::Unclassified, path) };
        match rule {
            FieldRule::Record | FieldRule::SourceId => self.zones(value, path),
            FieldRule::In(class) => {
                self.class(class, path)?;
                self.zones(value, path)
            }
            FieldRule::Supplied => {
                for (key, item) in value.as_object().into_iter().flatten() {
                    let part = format!("{path}.{key}");
                    self.class(supplied_field_class(self.record_type, key, self.main), &part)?;
                    self.zones(item, &part)?;
                }
                Ok(())
            }
            FieldRule::Summaries => self.summaries(value, path),
            FieldRule::Segments => {
                for (index, lap) in value.as_array().into_iter().flatten().enumerate() {
                    if let Some(summaries) = lap.get("source_reported_summaries") {
                        self.summaries(summaries, &format!("{path}[{index}].source_reported_summaries"))?;
                    }
                }
                Ok(())
            }
            FieldRule::Parts(parts) => {
                for (key, item) in value.as_object().into_iter().flatten() {
                    let rule = parts.iter().find(|(part, _)| part == key).map(|(_, rule)| *rule);
                    self.field(rule, &format!("{path}.{key}"), item)?;
                }
                Ok(())
            }
            FieldRule::FreeText | FieldRule::Link | FieldRule::Links | FieldRule::Authorship | FieldRule::Actor => {
                Ok(())
            }
        }
    }
}

/// The class of a named time zone: `location`, as the read filter has it (D340).
const ZONE: Class = Class::In(Category::Location, super::category::DetailLevel::Summary);

/// Every named time zone in a value, with where it is, in order.
fn time_zones<'v>(value: &'v Value, at: String, out: &mut Vec<(String, &'v Value)>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                let here = format!("{at}/{key}");
                if matches!(key.as_str(), "source_time_zone" | "source_time_zone_meaning") {
                    out.push((here, item));
                } else {
                    time_zones(item, here, out);
                }
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                time_zones(item, format!("{at}/{index}"), out);
            }
        }
        _ => {}
    }
}

/// Two values are the same when their JSON text is, after JavaScript number
/// formatting and key sorting. An app's JSON writes a stored `2.0` as `2`.
fn same(left: Option<&Value>, right: Option<&Value>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => left == right || crate::json::semantic_eq(left, right),
        _ => false,
    }
}

/// Refuse data for an app's change that is not a record of its type: a name the
/// record type does not have, or a value of the wrong kind where
/// [`keep_unread_parts`] needs an object, a list, or a record ID. The words are
/// the decoder's. The data cannot be decoded before the merge, because an app
/// cannot send a required part it cannot read, such as a meal's description. A
/// null is no value, as in the merge. Any other recipient's data is decoded
/// whole, so it is not checked here.
pub fn check_sent_shape(access: &AccessDescription, record_type: RecordType, data: &Value) -> Result<(), String> {
    if access.is_full() || access.recipient_kind != RecipientKind::App {
        return Ok(());
    }
    let Some(map) = data.as_object() else { return Err(wrong_kind("", "object", data)) };
    object_shape(&|name| field_rule(record_type, name), map, "")
}

/// The names of an object, then the kind of each value the merge reads.
fn object_shape(
    rule_of: &dyn Fn(&str) -> Option<FieldRule>,
    map: &Map<String, Value>,
    path: &str,
) -> Result<(), String> {
    let unknown: Vec<String> =
        map.keys().filter(|name| rule_of(name).is_none()).map(|name| format!("\"{name}\"")).collect();
    match unknown.as_slice() {
        [] => {}
        [one] => return Err(format!("{}: Unrecognized key: {one}", path_text(path))),
        _ => return Err(format!("{}: Unrecognized keys: {}", path_text(path), unknown.join(", "))),
    }
    for (name, value) in map {
        if let Some(rule) = rule_of(name) {
            value_shape(rule, value, &child(path, name))?;
        }
    }
    Ok(())
}

fn value_shape(rule: FieldRule, value: &Value, path: &str) -> Result<(), String> {
    if value.is_null() {
        return Ok(());
    }
    let items = |path: &str, value: &Value, expected: &str| {
        let items = value.as_array().ok_or_else(|| wrong_kind(path, "array", value))?;
        for (index, item) in items.iter().enumerate() {
            let fits = if expected == "string" { item.is_string() } else { item.is_object() };
            if !fits {
                return Err(wrong_kind(&child(path, &index.to_string()), expected, item));
            }
        }
        Ok(())
    };
    match rule {
        FieldRule::Parts(parts) => {
            let map = value.as_object().ok_or_else(|| wrong_kind(path, "object", value))?;
            object_shape(&|name| parts.iter().find(|(part, _)| *part == name).map(|(_, rule)| *rule), map, path)
        }
        // The decoder calls an object with any names a record.
        FieldRule::Supplied if !value.is_object() => Err(wrong_kind(path, "record", value)),
        FieldRule::Link if !value.is_string() => Err(wrong_kind(path, "string", value)),
        FieldRule::Links => items(path, value, "string"),
        FieldRule::Summaries => items(path, value, "object"),
        FieldRule::Segments => {
            let laps = value.as_array().ok_or_else(|| wrong_kind(path, "array", value))?;
            for (index, lap) in laps.iter().enumerate() {
                let place = child(path, &index.to_string());
                let lap = lap.as_object().ok_or_else(|| wrong_kind(&place, "object", lap))?;
                if let Some(summaries) = lap.get("source_reported_summaries").filter(|summaries| !summaries.is_null()) {
                    items(&child(&place, "source_reported_summaries"), summaries, "object")?;
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// A place in the data as the decoder writes it: `nutrition.diets`, or
/// `record` for the top level.
fn path_text(path: &str) -> &str {
    if path.is_empty() {
        "record"
    } else {
        path
    }
}

fn child(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path}.{name}")
    }
}

/// The decoder's words for a value of the wrong kind.
fn wrong_kind(path: &str, expected: &str, value: &Value) -> String {
    let received = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    format!("{}: Invalid input: expected {expected}, received {received}", path_text(path))
}

/// The data an app's change saves (D374, D405). The app
/// sends a complete record as it sees it. For each field, and each part of an
/// object field:
///
/// - When the app sent back exactly what it was shown, the stored value is
///   kept, with every part the app cannot read. Numbers are compared by value,
///   so `2` and `2.0` are the same.
/// - When the app added, changed, or removed a value, it must be able to read
///   that value's category and change it. This holds for a field or part with
///   its own category, each supplied field and summary by its name, and a named
///   time zone, which is `location`. The record's main category is checked by
///   [`check_write`].
/// - A new value must come back whole through the read filter: a part the
///   filter would leave out, such as a named time zone without `location` or a
///   link to a record the app cannot see, is refused.
/// - When the app changed a value with hidden parts, the hidden parts are put
///   back item by item: links to records it cannot see, supplied fields and
///   summaries it cannot read, and the hidden summaries of each lap on the lap
///   they belong to. Any other change to such a value is refused, because the
///   app cannot see what it would replace.
///
/// Data that is not a record of its type is refused first, by
/// [`check_sent_shape`]. `lookup` answers which linked records the app can
/// see. Any other recipient's data is returned unchanged: a coach writes only
/// its own record types, and a service changes only what it added.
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
    check_sent_shape(access, record_type, data)?;
    let merge = Merge {
        filter: Filter::new(access, now, lookup),
        record_type,
        main: record_class(record_type, existing),
        day: record_day(record_type, existing, None),
        now,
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
    now: &'a str,
}

impl Merge<'_> {
    fn reads(&self, class: Class) -> bool {
        self.filter.reads(class, self.day.as_deref())
    }

    /// Whether the app may change a part of `class`: it must read it and hold
    /// `change` on its category.
    fn may_change(&self, class: Class, path: &str) -> Result<(), String> {
        if !self.reads(class) {
            return Err(cannot_read(path));
        }
        match class {
            Class::In(category, _) if self.filter.access().allows(category, AccessOperation::Change, self.now) => {
                Ok(())
            }
            Class::In(category, _) => Err(format!("this app may not change {category}, so it cannot change {path}")),
            Class::NeverShared | Class::Unclassified => Err(cannot_read(path)),
        }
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
            return if sent.is_none() || same(sent, stored) { Ok(stored.cloned()) } else { Err(cannot_read(path)) };
        };
        let shown = stored
            .and_then(|stored| self.filter.kept(self.record_type, self.main, rule, stored, self.day.as_deref(), own));
        if same(sent, shown.as_ref()) {
            return Ok(stored.cloned());
        }
        let whole = shown.as_ref() == stored;
        match rule {
            FieldRule::Parts(parts) => self.parts(parts, path, sent, stored, own),
            FieldRule::Links => self.links(path, sent, stored),
            FieldRule::Supplied => self.supplied(path, sent, stored, own),
            FieldRule::Summaries => self.summaries(path, sent, stored).map(Some),
            FieldRule::Segments => self.segments(path, sent, stored),
            FieldRule::In(class) => {
                self.may_change(class, path)?;
                self.whole(rule, path, sent, shown.as_ref(), whole, own)
            }
            FieldRule::FreeText => {
                self.may_change(free_text(), path)?;
                self.whole(rule, path, sent, shown.as_ref(), whole, own)
            }
            FieldRule::Link if whole => match sent {
                Some(Value::String(id)) if !self.filter.sees(id) => Err(cannot_link(path)),
                _ => self.accept(rule, path, sent, shown.as_ref(), own),
            },
            _ => self.whole(rule, path, sent, shown.as_ref(), whole, own),
        }
    }

    /// A new value for a field the app saw in full. A field with a hidden
    /// part cannot be replaced.
    fn whole(
        &self,
        rule: FieldRule,
        path: &str,
        sent: Option<&Value>,
        shown: Option<&Value>,
        whole: bool,
        own: bool,
    ) -> Result<Option<Value>, String> {
        if !whole {
            return Err(format!("this app cannot see all of {path}, so it cannot change it"));
        }
        self.accept(rule, path, sent, shown, own)
    }

    /// Accept a new value only when the read filter would show all of it to
    /// the same app, and a named time zone it adds, changes, or removes is one
    /// it may change.
    fn accept(
        &self,
        rule: FieldRule,
        path: &str,
        sent: Option<&Value>,
        shown: Option<&Value>,
        own: bool,
    ) -> Result<Option<Value>, String> {
        let Some(value) = sent.filter(|value| !value.is_null()) else { return Ok(sent.cloned()) };
        let kept = self.filter.kept(self.record_type, self.main, rule, value, self.day.as_deref(), own);
        if kept.as_ref() != Some(value) {
            return Err(format!("this app cannot read every part of the new {path}, so it cannot save it"));
        }
        let (mut before, mut after) = (Vec::new(), Vec::new());
        if let Some(shown) = shown {
            time_zones(shown, String::new(), &mut before);
        }
        time_zones(value, String::new(), &mut after);
        before.sort_by(|left, right| left.0.cmp(&right.0));
        after.sort_by(|left, right| left.0.cmp(&right.0));
        if before != after {
            self.may_change(ZONE, &format!("the time zone name in {path}"))?;
        }
        Ok(sent.cloned())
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

    /// Each supplied field is a part in the class its key names: one the app
    /// cannot read stays as stored, and one it sent is checked as any other
    /// part.
    fn supplied(
        &self,
        path: &str,
        sent: Option<&Value>,
        stored: Option<&Value>,
        own: bool,
    ) -> Result<Option<Value>, String> {
        let sent = object(path, sent)?;
        let stored = stored.and_then(Value::as_object);
        let keys: BTreeSet<&String> =
            sent.iter().flat_map(|map| map.keys()).chain(stored.into_iter().flat_map(|map| map.keys())).collect();
        let mut out = Map::new();
        for key in keys {
            let class = supplied_field_class(self.record_type, key, self.main);
            let part = format!("{path}.{key}");
            let (after, before) = (sent.and_then(|map| map.get(key)), stored.and_then(|map| map.get(key)));
            if let Some(value) = self.field(Some(FieldRule::In(class)), &part, after, before, own)? {
                out.insert(key.clone(), value);
            }
        }
        Ok((!out.is_empty()).then_some(Value::Object(out)))
    }

    fn summary_class(&self, summary: &Value) -> Class {
        let name = summary.get("summary_type").and_then(Value::as_str).unwrap_or_default();
        source_summary_class(self.record_type, name, self.main)
    }

    fn summary_readable(&self, summary: &Value) -> bool {
        self.reads(self.summary_class(summary))
    }

    /// The summaries of a record or a lap. Each summary the app sent must be one
    /// it can read. For each category, the summaries the app was shown and the
    /// ones it sent are compared, and a difference needs change access to that
    /// category. The summaries the app cannot read stay.
    fn summaries(&self, path: &str, sent: Option<&Value>, stored: Option<&Value>) -> Result<Value, String> {
        let sent = array(path, sent)?;
        let stored: Vec<&Value> = stored.and_then(Value::as_array).into_iter().flatten().collect();
        for summary in sent {
            if !self.summary_readable(summary) {
                let name = summary.get("summary_type").and_then(Value::as_str).unwrap_or("unnamed");
                return Err(format!("this app cannot read the {name} summary, so it cannot add it to {path}"));
            }
        }
        let shown: Vec<&Value> = stored.iter().copied().filter(|summary| self.summary_readable(summary)).collect();
        let mut classes: Vec<Class> = Vec::new();
        for summary in sent.iter().chain(shown.iter().copied()) {
            let class = self.summary_class(summary);
            if !classes.contains(&class) {
                classes.push(class);
            }
        }
        for class in classes {
            let before: Vec<&Value> =
                shown.iter().copied().filter(|summary| self.summary_class(summary) == class).collect();
            let after: Vec<&Value> = sent.iter().filter(|summary| self.summary_class(summary) == class).collect();
            let unchanged = before.len() == after.len()
                && before.iter().zip(&after).all(|(left, right)| same(Some(left), Some(right)));
            if !unchanged {
                let changed = after
                    .iter()
                    .find(|summary| !before.iter().any(|item| same(Some(item), Some(summary))))
                    .or_else(|| before.iter().find(|summary| !after.iter().any(|item| same(Some(item), Some(summary)))))
                    .copied();
                let name = changed
                    .and_then(|summary| summary.get("summary_type"))
                    .and_then(Value::as_str)
                    .unwrap_or("unnamed");
                self.may_change(class, &format!("the {name} summary in {path}"))?;
            }
        }
        let mut out: Vec<Value> = sent.to_vec();
        out.extend(stored.into_iter().filter(|summary| !self.summary_readable(summary)).cloned());
        Ok(Value::Array(out))
    }

    /// A lap as the app is shown it: its summaries are filtered.
    fn shown_lap(&self, lap: &Value) -> Value {
        let mut lap = lap.as_object().cloned().unwrap_or_default();
        if let Some(Value::Array(summaries)) = lap.get("source_reported_summaries").cloned() {
            let kept = summaries.into_iter().filter(|summary| self.summary_readable(summary)).collect();
            lap.insert("source_reported_summaries".into(), Value::Array(kept));
        }
        Value::Object(lap)
    }

    /// Laps are kept with the record; only their summaries are filtered. While
    /// any lap holds a summary the app cannot read, the app may edit and move
    /// laps but not add or remove them, and the hidden summaries go back to the
    /// lap they belong to, wherever the app put it (see [`Merge::lap_places`]).
    fn segments(&self, path: &str, sent: Option<&Value>, stored: Option<&Value>) -> Result<Option<Value>, String> {
        let sent_laps = array(path, sent)?;
        let stored_laps: Vec<&Value> = stored.and_then(Value::as_array).into_iter().flatten().collect();
        let hides = |lap: &&Value| {
            lap.get("source_reported_summaries")
                .and_then(Value::as_array)
                .is_some_and(|summaries| summaries.iter().any(|summary| !self.summary_readable(summary)))
        };
        let places: Vec<Option<usize>> = if stored_laps.iter().any(hides) {
            if sent_laps.len() != stored_laps.len() {
                return Err(format!("this app cannot read every summary in {path}, so it cannot add or remove laps"));
            }
            self.lap_places(path, sent_laps, &stored_laps)?
        } else {
            (0..sent_laps.len()).map(|index| (index < stored_laps.len()).then_some(index)).collect()
        };
        let mut out = Vec::new();
        for (index, lap) in sent_laps.iter().enumerate() {
            let place = format!("{path}[{index}]");
            let mut lap = object(&place, Some(lap))?.cloned().unwrap_or_default();
            let before = places[index]
                .and_then(|stored| stored_laps.get(stored))
                .and_then(|lap| lap.get("source_reported_summaries"));
            let summaries = format!("{place}.source_reported_summaries");
            let merged = self.summaries(&summaries, lap.get("source_reported_summaries"), before)?;
            if lap.contains_key("source_reported_summaries") || merged.as_array().is_some_and(|list| !list.is_empty()) {
                lap.insert("source_reported_summaries".into(), merged);
            }
            out.push(Value::Object(lap));
        }
        Ok(sent.map(|_| Value::Array(out)))
    }

    /// Which stored lap each sent lap is, for the stored laps with a hidden
    /// summary (D405). A lap is known by its start and end
    /// times when the stored lap has both, otherwise by its label.
    ///
    /// - A lap whose times or label appear once among the stored laps and once
    ///   among the sent laps is that sent lap, wherever it is.
    /// - A lap known by its times whose times appear nowhere is known by its
    ///   label instead, when no other stored lap has that label. One sent lap
    ///   with that label is that lap, so a lap moved with new times, or none,
    ///   keeps its summaries. Two sent laps with that label cannot be told
    ///   apart.
    /// - Otherwise a lap whose times or label appear nowhere was renamed or
    ///   re-timed in place, so it stays where it was.
    /// - A lap whose times or label are shared cannot be told apart, so it must
    ///   come back as it was shown, where it was.
    ///
    /// A lap is refused when the sent lap it would go to has the times or label
    /// another stored lap is known by, or a label only another stored lap has.
    /// Two stored laps that would go to one sent lap are refused too.
    fn lap_places(&self, path: &str, sent: &[Value], stored: &[&Value]) -> Result<Vec<Option<usize>>, String> {
        let mut places: Vec<Option<usize>> = vec![None; sent.len()];
        // The label of a stored lap, when no other stored lap has it.
        let own_label = |lap: &Value| {
            lap.get("label")
                .filter(|label| !label.is_null())
                .filter(|label| stored.iter().filter(|other| same(other.get("label"), Some(label))).count() == 1)
                .cloned()
        };
        // Whether `lap` has the times or label that a stored lap other than
        // `index` is known by, or a label only that stored lap has.
        let names_other = |index: usize, lap: &Value| {
            stored.iter().enumerate().filter(|(other, _)| *other != index).any(|(_, other)| {
                LapIdentity::of(other).names(lap)
                    || own_label(other).is_some_and(|label| same(lap.get("label"), Some(&label)))
            })
        };
        let lost = |index: usize| {
            format!(
                "this app cannot read every summary in {path}, and {path}[{index}] now has the times or label of another lap, so its hidden summaries cannot be placed"
            )
        };
        let alike = |index: usize| {
            format!(
                "this app cannot read every summary in {path}, and {path}[{index}] has the same times or label as another lap, so it cannot be moved or changed"
            )
        };
        for (index, lap) in stored.iter().enumerate() {
            let hidden = lap
                .get("source_reported_summaries")
                .and_then(Value::as_array)
                .is_some_and(|summaries| summaries.iter().any(|summary| !self.summary_readable(summary)));
            if !hidden {
                continue;
            }
            let identity = LapIdentity::of(lap);
            let found: Vec<usize> = (0..sent.len()).filter(|other| identity.names(&sent[*other])).collect();
            let unique = stored.iter().filter(|other| identity.names(other)).count() == 1;
            let place = match (unique, found.as_slice()) {
                (true, [found]) => *found,
                (true, []) => {
                    let labelled: Vec<usize> = match (&identity, own_label(lap)) {
                        (LapIdentity::Times(..), Some(label)) => {
                            (0..sent.len()).filter(|other| same(sent[*other].get("label"), Some(&label))).collect()
                        }
                        _ => Vec::new(),
                    };
                    let place = match labelled.as_slice() {
                        [] => index,
                        [labelled] => *labelled,
                        [first, ..] => return Err(alike(*first)),
                    };
                    if names_other(index, &sent[place]) {
                        return Err(lost(place));
                    }
                    place
                }
                _ => {
                    if !same(Some(&sent[index]), Some(&self.shown_lap(lap))) {
                        return Err(alike(index));
                    }
                    index
                }
            };
            if places[place].is_some() {
                return Err(format!(
                    "this app cannot read every summary in {path}, and two laps match {path}[{place}], so their hidden summaries cannot be placed"
                ));
            }
            places[place] = Some(index);
        }
        Ok(places)
    }
}

/// How a lap is known: its start and end times when it has both, otherwise its
/// label.
enum LapIdentity<'v> {
    Times(&'v Value, &'v Value),
    Label(Option<&'v Value>),
}

impl<'v> LapIdentity<'v> {
    fn of(lap: &'v Value) -> LapIdentity<'v> {
        match (lap.get("start_offset_ms"), lap.get("end_offset_ms")) {
            (Some(start), Some(end)) => LapIdentity::Times(start, end),
            _ => LapIdentity::Label(lap.get("label")),
        }
    }

    /// Whether `lap` has these times, or this label.
    fn names(&self, lap: &Value) -> bool {
        match self {
            LapIdentity::Times(start, end) => {
                same(lap.get("start_offset_ms"), Some(start)) && same(lap.get("end_offset_ms"), Some(end))
            }
            LapIdentity::Label(label) => same(lap.get("label"), *label),
        }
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
