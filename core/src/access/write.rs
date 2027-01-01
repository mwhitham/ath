//! Which writes a recipient may make (D343, D344, D347).

use std::collections::BTreeSet;

use crate::json::{Map, Value};
use crate::model::RecordType;

use super::category::{Category, DetailLevel};
use super::classify::{
    extension_class, field_rule, record_class, record_day, source_summary_class, supplied_field_class, Class, FieldRule,
};
use super::filter::{free_text, is_reference, record_type_of, Filter, RecordLookup};
use super::permission::{AccessDescription, AccessOperation, CategoryPermission, RecipientKind};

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
    let app = access.recipient_kind == RecipientKind::App;
    // An app's add or deletion needs the level the record is at, as each of its
    // parts does (D409). A change is checked against what the app was shown,
    // which needs that level to read.
    if let (true, Class::In(_, level), AccessOperation::Add | AccessOperation::Delete) =
        (app, record_class(record_type, data), operation)
    {
        if !access.allows_at(category, level, operation, now) {
            return Err(format!(
                "this permission does not let you {operation} {category} records at the {level} level"
            ));
        }
    }
    // An app writes a record only on a day its data window holds, so it can
    // read the record back (D415). A new record that names no
    // day of its own, such as an attachment, is about the day it is added. A
    // change on the same day leaves the record where the app already sees it.
    if let (true, Class::In(_, level), AccessOperation::Add | AccessOperation::Change) =
        (app, record_class(record_type, data), operation)
    {
        let adding = operation == AccessOperation::Add;
        // A change needs `change` on the category at any level, as above.
        let level = if adding { level } else { DetailLevel::Status };
        let day = record_day(record_type, data, adding.then_some(now));
        let moved = adding || existing.is_none_or(|existing| record_day(record_type, existing, None) != day);
        let refused =
            if moved { outside_window(access, category, level, operation, day.as_deref(), now) } else { None };
        if let Some(refusal) = refused {
            let day = day.unwrap_or_default();
            return Err(if adding {
                format!("{refusal}, so it cannot add this {record_type} on {day}")
            } else {
                format!("{refusal}, so it cannot move this {record_type} to {day}")
            });
        }
    }
    if let Some(existing) = existing {
        let before = self::category(record_type, existing)?;
        if before != category && !access.allows(before, operation, now) {
            return Err(format!("this permission does not let you {operation} {before} records"));
        }
    }
    if app && matches!(operation, AccessOperation::Add | AccessOperation::Delete) {
        // A deletion takes the record as it is stored.
        let data = if operation == AccessOperation::Delete { existing.unwrap_or(data) } else { data };
        let parts = Parts::new(access, operation, record_type, data, now);
        parts.record()?;
        for (name, value) in data.as_object().into_iter().flatten() {
            parts.field(field_rule(record_type, name), name, value)?;
        }
    }
    Ok(())
}

/// The refusal's first words when an app's write puts a part of `category` on
/// `day`, and the data window of the permission that lets the app `operation`
/// `category` at `level` leaves that day out (D415). The read
/// filter shows a part only on a day its window holds, so the app could not
/// read the part back. A record with no day of its own is in every window, as
/// the read filter has it. `None` when a permission holds the day, or when no
/// permission allows the write at all, which the caller refuses in its own
/// words.
fn outside_window(
    access: &AccessDescription,
    category: Category,
    level: DetailLevel,
    operation: AccessOperation,
    day: Option<&str>,
    now: &str,
) -> Option<String> {
    let day = day?;
    let held: Vec<&CategoryPermission> = access
        .permissions
        .iter()
        .filter(|permission| {
            permission.category == category
                && permission.operations.contains(&operation)
                && permission.detail >= level
                && !permission.ends_at.as_deref().is_some_and(|end| end <= now)
        })
        .collect();
    if held.iter().any(|permission| holds_day(permission, day)) {
        return None;
    }
    let permission = held.first()?;
    let days = match (&permission.window_start, &permission.window_end) {
        (Some(start), Some(end)) => format!("from {start} to {end}"),
        (Some(start), None) => format!("from {start} on"),
        (None, Some(end)) => format!("up to {end}"),
        (None, None) => return None,
    };
    Some(format!("this app may {operation} {category} only for days {days}"))
}

/// Whether a permission's data window holds `day`, as the read filter has it.
fn holds_day(permission: &CategoryPermission, day: &str) -> bool {
    permission.window_start.as_deref().is_none_or(|start| day >= start)
        && permission.window_end.as_deref().is_none_or(|end| day <= end)
}

/// Check an app's deletion of a stored record, in its JSON form with its
/// extensions. [`check_write`] checks its data. Each extension goes with the
/// record too, so it must be one the app can read and delete, as each part of
/// the data must be (D409). Any other recipient is checked by [`check_write`]
/// alone.
pub fn check_deletion(access: &AccessDescription, record: &Value, now: &str) -> Result<(), String> {
    let record_type = record_type_of(record).ok_or("the record names no record type")?;
    let data = record.get("data").cloned().unwrap_or(Value::Null);
    check_write(access, AccessOperation::Delete, record_type, &data, Some(&data), now)?;
    if access.is_full() || access.recipient_kind != RecipientKind::App {
        return Ok(());
    }
    let parts = Parts::new(access, AccessOperation::Delete, record_type, &data, now);
    for (name, _) in record.get("extensions").and_then(Value::as_object).into_iter().flatten() {
        parts.class(extension_class(name, parts.main), &format!("the extension {name}"))?;
    }
    Ok(())
}

/// Refuse an app's add that links to a record the app cannot see (D409): each
/// record ID in a link field, and each `{record_id, revision}` reference
/// anywhere in the data, must name a record the read filter shows the same app.
/// Otherwise an app could tie its data to a record it may not read, or learn
/// from the answer that the record exists. `lookup` reads the records as they
/// are now, with any record the same write adds, such as a photo a log entry
/// names. Free text is the app's own words, so it is not read. Any other
/// recipient is not checked here.
///
/// A derived record, such as a saved calculation, is also refused on a day
/// the window of an input's category leaves out (D415): the
/// read filter checks each input's category on the derived record's own day,
/// so the app could not read the record back.
pub fn check_added_links(
    access: &AccessDescription,
    record_type: RecordType,
    data: &Value,
    now: &str,
    lookup: &dyn RecordLookup,
) -> Result<(), String> {
    if access.is_full() || access.recipient_kind != RecipientKind::App {
        return Ok(());
    }
    let filter = Filter::new(access, now, lookup);
    for (name, value) in data.as_object().into_iter().flatten() {
        linked(&filter, field_rule(record_type, name), name, value)?;
    }
    let day = record_day(record_type, data, Some(now));
    inputs_on(&filter, record_type, data, day.as_deref(), now)
        .map_err(|refusal| format!("{refusal}, so it cannot add this {record_type} on {}", day.unwrap_or_default()))
}

/// Refuse a derived record on `day` when the app could not read one of its
/// inputs' categories on that day, which the read filter needs to show the
/// record (D341). The refusal's first words name the category and the days
/// its window holds. An input the app cannot see at all is refused by the
/// link checks, so it is not named here.
fn inputs_on(
    filter: &Filter<'_>,
    record_type: RecordType,
    data: &Value,
    day: Option<&str>,
    now: &str,
) -> Result<(), String> {
    let Some(needs) = filter.input_needs(record_type, data) else { return Ok(()) };
    let Some((category, level)) =
        needs.into_iter().find(|(category, level)| !filter.reads(Class::In(*category, *level), day))
    else {
        return Ok(());
    };
    let access = filter.access();
    Err(outside_window(access, category, level, AccessOperation::Read, day, now)
        .unwrap_or_else(|| format!("this app may not read {category} on {}", day.unwrap_or_default())))
}

fn linked(filter: &Filter<'_>, rule: Option<FieldRule>, path: &str, value: &Value) -> Result<(), String> {
    let seen = |id: &Value| id.as_str().is_some_and(|id| filter.sees(id));
    let fine = match rule {
        _ if value.is_null() => true,
        Some(FieldRule::Link) => seen(value),
        Some(FieldRule::Links) => value.as_array().into_iter().flatten().all(seen),
        Some(FieldRule::Parts(parts)) => {
            for (key, item) in value.as_object().into_iter().flatten() {
                let rule = parts.iter().find(|(part, _)| part == key).map(|(_, rule)| *rule);
                linked(filter, rule, &format!("{path}.{key}"), item)?;
            }
            true
        }
        Some(FieldRule::FreeText) | None => true,
        Some(_) => references_seen(filter, value),
    };
    if fine {
        Ok(())
    } else {
        Err(cannot_link(path))
    }
}

/// Whether every `{record_id, revision}` reference in a value names a record
/// the filter shows.
fn references_seen(filter: &Filter<'_>, value: &Value) -> bool {
    match value {
        Value::Object(map) if is_reference(value) => {
            map.get("record_id").and_then(Value::as_str).is_some_and(|id| filter.sees(id))
        }
        Value::Object(map) => map.values().all(|item| references_seen(filter, item)),
        Value::Array(items) => items.iter().all(|item| references_seen(filter, item)),
        _ => true,
    }
}

/// The parts of a record an app adds or deletes (D405, D409). Each part the
/// classification table puts in its own category needs the operation on that
/// category at the part's level, as the record's main category does: a field
/// such as a workout's `route`, which is `location` at the detail level, each
/// supplied field and summary by its name, and a named time zone, which is
/// `location` at the summary level. A deletion also needs the app to read each
/// such part, because it takes the part with the record. A part the table does
/// not classify, or account identity, is refused. Free text and links go with
/// the record: free text is what the athlete asked the app to save, and a
/// deletion leaves a linked record in place. A change is checked part by part
/// in [`keep_unread_parts`] instead.
struct Parts<'a> {
    access: &'a AccessDescription,
    operation: AccessOperation,
    record_type: RecordType,
    main: Class,
    day: Option<String>,
    now: &'a str,
}

impl<'a> Parts<'a> {
    fn new(
        access: &'a AccessDescription,
        operation: AccessOperation,
        record_type: RecordType,
        data: &Value,
        now: &'a str,
    ) -> Parts<'a> {
        Parts {
            access,
            operation,
            record_type,
            main: record_class(record_type, data),
            // A new record that names no day of its own is about the day it
            // is added, as in [`check_write`].
            day: record_day(record_type, data, (operation == AccessOperation::Add).then_some(now)),
            now,
        }
    }

    /// A deletion takes a record the app can read.
    fn record(&self) -> Result<(), String> {
        match self.main {
            Class::In(category, level)
                if self.operation == AccessOperation::Delete
                    && !self.access.reads(category, level, self.day.as_deref(), self.now) =>
            {
                Err(format!("this app cannot read this {}, so it cannot delete it", self.record_type))
            }
            _ => Ok(()),
        }
    }

    fn class(&self, class: Class, path: &str) -> Result<(), String> {
        let operation = self.operation;
        if operation == AccessOperation::Delete {
            let reads = match class {
                Class::In(category, level) => self.access.reads(category, level, self.day.as_deref(), self.now),
                Class::NeverShared | Class::Unclassified => false,
            };
            if !reads {
                return Err(format!("this app cannot read {path}, so it cannot delete this record"));
            }
        }
        let then = match operation {
            AccessOperation::Delete => format!("so it cannot delete a record that holds {path}"),
            _ => format!("so it cannot {operation} {path}"),
        };
        match class {
            Class::In(category, level) if self.access.allows_at(category, level, operation, self.now) => {
                let window = match operation {
                    AccessOperation::Add => {
                        outside_window(self.access, category, level, operation, self.day.as_deref(), self.now)
                    }
                    _ => None,
                };
                match window {
                    Some(refusal) => Err(format!(
                        "{refusal}, so it cannot add {path} on {}",
                        self.day.as_deref().unwrap_or_default()
                    )),
                    None => Ok(()),
                }
            }
            Class::In(category, _) => match self.access.permission(category, operation, self.now) {
                Some(held) => {
                    Err(format!("this app may {operation} {category} only at the {} level, {then}", held.detail))
                }
                None => Err(format!("this app may not {operation} {category}, {then}")),
            },
            Class::NeverShared => Err(format!("{path} is account identity, which an app cannot {operation}")),
            Class::Unclassified => {
                Err(format!("{path} is a name Athletic Standard has not classified, so an app cannot {operation} it"))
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
        // A null holds nothing, as in the merge.
        if value.is_null() {
            return Ok(());
        }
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
/// - When the change moves the record to another day, each part it changes
///   needs that day in the window of `change` on the part's category, and each
///   stored part must read the same on the new day as on the old one
///   (D415). A new value must come back whole on the new day.
/// - A derived record must be one the app could read back after the change:
///   the app must read each input's category on the record's day (D341).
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
    let day = record_day(record_type, existing, None);
    // The day the change moves the record to, when it is another day.
    let moved_to = record_day(record_type, data, None).filter(|new| day.as_ref() != Some(new));
    let merge = Merge {
        filter: Filter::new(access, now, lookup),
        record_type,
        main: record_class(record_type, existing),
        day,
        moved_to,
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
    merge.check_move(&stored, own)?;
    let out = Value::Object(out);
    let day = merge.saved_day();
    inputs_on(&merge.filter, record_type, &out, day, now).map_err(|refusal| match &merge.moved_to {
        Some(to) => format!("{refusal}, so it cannot move this {record_type} to {to}"),
        None => format!("{refusal}, so it cannot save this {record_type} on {}", day.unwrap_or_default()),
    })?;
    Ok(out)
}

struct Merge<'a> {
    filter: Filter<'a>,
    record_type: RecordType,
    main: Class,
    /// The day the stored record is about.
    day: Option<String>,
    /// The day the change moves the record to, when it is another day.
    moved_to: Option<String>,
    now: &'a str,
}

impl Merge<'_> {
    fn reads(&self, class: Class) -> bool {
        self.filter.reads(class, self.day.as_deref())
    }

    /// The day the record is about after the change.
    fn saved_day(&self) -> Option<&str> {
        self.moved_to.as_deref().or(self.day.as_deref())
    }

    /// When the change moves the record to another day, each stored part must
    /// read the same there as on the old day (D415). A part the
    /// app reads must stay readable, or the app could not read it back. A part
    /// hidden from the app must stay hidden, or the move would show it. A part
    /// the app reads on neither day stays as it is. A part it does not read
    /// is not named.
    fn check_move(&self, stored: &Map<String, Value>, own: bool) -> Result<(), String> {
        let Some(to) = self.moved_to.as_deref() else { return Ok(()) };
        for (name, value) in stored {
            let Some(rule) = field_rule(self.record_type, name) else { continue };
            let before = self.filter.kept(self.record_type, self.main, rule, value, self.day.as_deref(), own);
            let after = self.filter.kept(self.record_type, self.main, rule, value, Some(to), own);
            if before == after {
                continue;
            }
            let mut classes = Vec::new();
            if let Some(shown) = &before {
                self.day_classes(rule, shown, &mut classes);
            }
            let lost = classes.into_iter().find(|class| !self.filter.reads(*class, Some(to)));
            let access = self.filter.access();
            return Err(match lost {
                Some(Class::In(category, level)) => {
                    let refusal = outside_window(access, category, level, AccessOperation::Read, Some(to), self.now)
                        .unwrap_or_else(|| format!("this app may not read {category} on {to}"));
                    format!("{refusal}, so it cannot move {name} to {to}")
                }
                _ => format!("this app cannot see all of this {}, so it cannot move it to {to}", self.record_type),
            });
        }
        Ok(())
    }

    /// The classes of the parts of a value whose reading depends on the
    /// record's day: a part in a category of its own, free text, each
    /// supplied field and summary, and a named time zone.
    fn day_classes(&self, rule: FieldRule, value: &Value, out: &mut Vec<Class>) {
        match rule {
            FieldRule::In(class) => out.push(class),
            FieldRule::FreeText => out.push(free_text()),
            FieldRule::Supplied => {
                for key in value.as_object().into_iter().flat_map(|map| map.keys()) {
                    out.push(supplied_field_class(self.record_type, key, self.main));
                }
            }
            FieldRule::Summaries => out.extend(value.as_array().into_iter().flatten().map(|s| self.summary_class(s))),
            FieldRule::Segments => {
                for segment in value.as_array().into_iter().flatten() {
                    let summaries = segment.get("source_reported_summaries").and_then(Value::as_array);
                    out.extend(summaries.into_iter().flatten().map(|summary| self.summary_class(summary)));
                }
            }
            FieldRule::Parts(rules) => {
                for (key, item) in value.as_object().into_iter().flatten() {
                    if let Some((_, rule)) = rules.iter().find(|(name, _)| name == key) {
                        self.day_classes(*rule, item, out);
                    }
                }
            }
            _ => {}
        }
        let mut zones = Vec::new();
        time_zones(value, String::new(), &mut zones);
        if !zones.is_empty() {
            out.push(ZONE);
        }
    }

    /// Whether the app may change a part of `class`: it must read it and hold
    /// `change` on its category. When the change moves the record to another
    /// day, the data window of that `change` must hold the new day too
    /// (D415).
    fn may_change(&self, class: Class, path: &str) -> Result<(), String> {
        if !self.reads(class) {
            return Err(cannot_read(path));
        }
        let access = self.filter.access();
        match class {
            Class::In(category, _) if access.allows(category, AccessOperation::Change, self.now) => {
                let moved_to = self.moved_to.as_deref();
                let change = AccessOperation::Change;
                match outside_window(access, category, DetailLevel::Status, change, moved_to, self.now) {
                    Some(refusal) => {
                        Err(format!("{refusal}, so it cannot change {path} on {}", moved_to.unwrap_or_default()))
                    }
                    None => Ok(()),
                }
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
    /// the same app, on the day the record is about after the change, and a
    /// named time zone it adds, changes, or removes is one it may change.
    fn accept(
        &self,
        rule: FieldRule,
        path: &str,
        sent: Option<&Value>,
        shown: Option<&Value>,
        own: bool,
    ) -> Result<Option<Value>, String> {
        let Some(value) = sent.filter(|value| !value.is_null()) else { return Ok(sent.cloned()) };
        let kept = self.filter.kept(self.record_type, self.main, rule, value, self.saved_day(), own);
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

    /// Which stored lap each sent lap is, while any stored lap holds a hidden
    /// summary (D405, D409). A stored lap is known, in this order, by:
    ///
    /// 1. its start and end times, when no other stored lap has both;
    /// 2. its label, when no other stored lap has it;
    /// 3. its start time alone, or its end time alone, when no other stored lap
    ///    has the same one, so a lap whose other end moved is still known.
    ///
    /// The first of these that any sent lap has decides. One sent lap with it
    /// is that lap, wherever the app put it, and two sent laps with it cannot
    /// be told apart.
    ///
    /// - A stored lap known by none of them, such as one of two laps called
    ///   "Lap" with no times, must come back as it was shown, where it was.
    /// - A stored lap whose times and label all changed is the one sent lap
    ///   left over, when it is the only such lap and that sent lap is where it
    ///   was. A lap renamed or re-timed in place keeps its summaries.
    ///
    /// A lap with a hidden summary that cannot be matched to exactly one sent
    /// lap this way is refused with the reason, never placed by position, and
    /// so are two stored laps that would go to one sent lap.
    fn lap_places(&self, path: &str, sent: &[Value], stored: &[&Value]) -> Result<Vec<Option<usize>>, String> {
        let hides = |lap: &Value| {
            lap.get("source_reported_summaries")
                .and_then(Value::as_array)
                .is_some_and(|summaries| summaries.iter().any(|summary| !self.summary_readable(summary)))
        };
        let refused = |index: usize, why: &str| {
            format!("this app cannot read every summary in {path}, and {path}[{index}] {why}")
        };
        let alike = |index: usize| {
            refused(index, "has the same times or label as another lap, so it cannot be moved or changed")
        };
        // For each sent lap, the stored lap it is.
        let mut places: Vec<Option<usize>> = vec![None; sent.len()];
        let place = |places: &mut Vec<Option<usize>>, from: usize, to: usize| {
            match places[to] {
                None => places[to] = Some(from),
                Some(other) if hides(stored[from]) || hides(stored[other]) => {
                    return Err(refused(to, "matches two laps, so their hidden summaries cannot be placed"))
                }
                // Neither lap holds a hidden summary, so neither is moved.
                Some(_) => {}
            }
            Ok(())
        };
        let mut lost = Vec::new();
        let mut unknown = Vec::new();
        for (index, lap) in stored.iter().enumerate() {
            let mut known = false;
            let mut found = Vec::new();
            for keys in [&[LapKey::Times][..], &[LapKey::Label], &[LapKey::Start, LapKey::End]] {
                for key in keys {
                    let Some(value) = key.of(lap) else { continue };
                    if stored
                        .iter()
                        .filter(|other| key.of(other).is_some_and(|other| same(Some(&other), Some(&value))))
                        .count()
                        != 1
                    {
                        continue;
                    }
                    known = true;
                    for (at, other) in sent.iter().enumerate() {
                        if key.of(other).is_some_and(|other| same(Some(&other), Some(&value))) && !found.contains(&at) {
                            found.push(at);
                        }
                    }
                }
                if !found.is_empty() {
                    break;
                }
            }
            match found.as_slice() {
                [one] => place(&mut places, index, *one)?,
                [first, ..] if hides(lap) => return Err(alike(*first)),
                [_, ..] => {}
                [] if known => lost.push(index),
                [] => unknown.push(index),
            }
        }
        // A lap known by nothing comes back as it was shown, where it was.
        for index in unknown {
            let in_place = places[index].is_none() && same(Some(&sent[index]), Some(&self.shown_lap(stored[index])));
            if in_place {
                place(&mut places, index, index)?;
            } else if hides(stored[index]) {
                return Err(alike(index));
            }
        }
        // A lap whose times and label all changed is the one lap left over.
        let left: Vec<usize> = (0..sent.len()).filter(|at| places[*at].is_none()).collect();
        for index in lost.into_iter().filter(|index| hides(stored[*index])) {
            if left == [index] {
                place(&mut places, index, index)?;
            } else if places[index].is_some() {
                return Err(refused(
                    index,
                    "now has the times or label of another lap, so its hidden summaries cannot be placed",
                ));
            } else {
                return Err(format!(
                    "this app cannot read every summary in {path}, and more than one lap has neither the times nor the label it was known by, so the hidden summaries of {path}[{index}] cannot be placed. Change the times or the label of one lap at a time"
                ));
            }
        }
        Ok(places)
    }
}

/// What a lap is known by.
#[derive(Clone, Copy)]
enum LapKey {
    /// Its start and end times together.
    Times,
    /// Its label.
    Label,
    /// Its start time alone.
    Start,
    /// Its end time alone.
    End,
}

impl LapKey {
    /// This key of a lap, when the lap has it.
    fn of(self, lap: &Value) -> Option<Value> {
        let part = |name: &str| lap.get(name).filter(|value| !value.is_null()).cloned();
        match self {
            LapKey::Times => Some(Value::Array(vec![part("start_offset_ms")?, part("end_offset_ms")?])),
            LapKey::Label => part("label"),
            LapKey::Start => part("start_offset_ms"),
            LapKey::End => part("end_offset_ms"),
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
