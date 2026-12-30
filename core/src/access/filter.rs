//! The one filter every place data leaves the record calls (D340).
//!
//! A recipient sees a record when they may read its main class, and, for a
//! derived record, every input's class (D341). A record they see is copied
//! with each part they may not read left out, so no trace of it remains: free
//! text, supplied fields and extensions by key, summaries by name, links to
//! records they cannot see, other people's names, and named time zones.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use crate::json::{Map, Value};
use crate::model::RecordType;

use super::category::{Category, DetailLevel};
use super::classify::{
    class_is_only_inputs, derived_inputs, extension_class, field_rule, record_class, record_day, source_summary_class,
    supplied_field_class, Class, FieldRule,
};
use super::permission::AccessDescription;

/// Reads current records by ID for the filter.
pub trait RecordLookup {
    /// The current record with this ID, in its JSON form (`record_id`,
    /// `record_type`, `data`, and the rest), or `None` when there is none.
    fn current(&self, record_id: &str) -> Option<Value>;
}

/// Current records held in memory, for a list the caller already read.
#[derive(Debug, Clone, Default)]
pub struct MemoryLookup {
    records: HashMap<String, Value>,
}

impl MemoryLookup {
    /// An index of these current records by ID.
    pub fn new(records: impl IntoIterator<Item = Value>) -> MemoryLookup {
        let records = records
            .into_iter()
            .filter_map(|record| Some((record.get("record_id")?.as_str()?.to_string(), record)))
            .collect();
        MemoryLookup { records }
    }
}

impl RecordLookup for MemoryLookup {
    fn current(&self, record_id: &str) -> Option<Value> {
        self.records.get(record_id).cloned()
    }
}

/// The record type of a record in its JSON form.
pub fn record_type_of(record: &Value) -> Option<RecordType> {
    record.get("record_type").and_then(Value::as_str).and_then(RecordType::parse)
}

/// What the filter knows about one record.
#[derive(Debug, Clone)]
struct Known {
    /// Every class the recipient must read to see the record: its own class
    /// and, for a derived record, its inputs' classes. `None` when the record
    /// or an input is unclassified, never shared, or missing.
    needs: Option<Vec<(Category, DetailLevel)>>,
    day: Option<String>,
    deleted: bool,
    own: bool,
}

/// The filter for one recipient at one instant.
pub struct Filter<'a> {
    access: &'a AccessDescription,
    now: String,
    lookup: &'a dyn RecordLookup,
    known: RefCell<HashMap<String, Known>>,
    working: RefCell<BTreeSet<String>>,
}

impl<'a> Filter<'a> {
    /// The filter for `access` at `now`, a UTC instant. `lookup` answers the
    /// links and inputs a record names.
    pub fn new(access: &'a AccessDescription, now: &str, lookup: &'a dyn RecordLookup) -> Filter<'a> {
        Filter {
            access,
            now: now.to_string(),
            lookup,
            known: RefCell::new(HashMap::new()),
            working: RefCell::new(BTreeSet::new()),
        }
    }

    /// The recipient's permission.
    pub fn access(&self) -> &AccessDescription {
        self.access
    }

    fn author_id(data: &Value) -> Option<&str> {
        data.pointer("/authorship/author/coach_id").and_then(Value::as_str)
    }

    pub(super) fn is_own(&self, data: &Value) -> bool {
        match (&self.access.author_id, Self::author_id(data)) {
            (Some(mine), Some(author)) => mine == author,
            _ => false,
        }
    }

    /// The classes a record needs, following derived inputs (D341). A cycle
    /// or a missing input makes the record unreadable.
    fn needs(&self, record_type: RecordType, data: &Value) -> Option<Vec<(Category, DetailLevel)>> {
        let mut needs = Vec::new();
        if !class_is_only_inputs(record_type) {
            match record_class(record_type, data) {
                Class::In(category, level) => needs.push((category, level)),
                _ => return None,
            }
        } else if let Class::Unclassified | Class::NeverShared = record_class(record_type, data) {
            return None;
        }
        needs.extend(self.input_needs(record_type, data)?);
        needs.sort();
        needs.dedup();
        Some(needs)
    }

    /// The classes a derived record needs for its inputs alone, following
    /// their own inputs (D341). The recipient must read each of them on the
    /// derived record's own day. `None` when an input is missing, or one the
    /// recipient could never read.
    pub(super) fn input_needs(&self, record_type: RecordType, data: &Value) -> Option<Vec<(Category, DetailLevel)>> {
        let mut needs = Vec::new();
        for input in derived_inputs(record_type, data) {
            let known = self.know(&input)?;
            needs.extend(known.needs?);
        }
        Some(needs)
    }

    fn know(&self, record_id: &str) -> Option<Known> {
        if let Some(known) = self.known.borrow().get(record_id) {
            return Some(known.clone());
        }
        if !self.working.borrow_mut().insert(record_id.to_string()) {
            return None;
        }
        let known = self.lookup.current(record_id).and_then(|record| self.describe(&record));
        self.working.borrow_mut().remove(record_id);
        if let Some(known) = &known {
            self.known.borrow_mut().insert(record_id.to_string(), known.clone());
        }
        known
    }

    fn describe(&self, record: &Value) -> Option<Known> {
        let record_type = record_type_of(record)?;
        let data = record.get("data")?;
        Some(Known {
            needs: self.needs(record_type, data),
            day: record_day(record_type, data, record.get("created_at").and_then(Value::as_str)),
            deleted: record.get("is_deleted").and_then(Value::as_bool).unwrap_or(false),
            own: self.is_own(data),
        })
    }

    fn shows(&self, known: &Known) -> bool {
        if self.access.is_full() {
            return true;
        }
        if known.deleted || self.access.has_ended(&self.now) {
            return false;
        }
        if known.own {
            return true;
        }
        let Some(needs) = &known.needs else { return false };
        !needs.is_empty()
            && needs
                .iter()
                .all(|(category, level)| self.access.reads(*category, *level, known.day.as_deref(), &self.now))
    }

    /// Whether the recipient may see the current record with this ID.
    pub fn sees(&self, record_id: &str) -> bool {
        self.know(record_id).is_some_and(|known| self.shows(&known))
    }

    /// Whether the recipient may see this record, current or a revision.
    pub fn shows_record(&self, record: &Value) -> bool {
        self.describe(record).is_some_and(|known| self.shows(&known))
    }

    /// Whether the recipient may read a part of `class` on a record about
    /// `day`.
    pub fn reads(&self, class: Class, day: Option<&str>) -> bool {
        match class {
            Class::In(category, level) => self.access.reads(category, level, day, &self.now),
            Class::NeverShared | Class::Unclassified => self.access.is_full(),
        }
    }

    /// The categories of a record the recipient sees: its main class and its
    /// inputs' classes. Empty for a record the recipient does not see. The
    /// host's access log counts these.
    pub fn categories_of(&self, record: &Value) -> Vec<Category> {
        let Some(known) = self.describe(record) else { return Vec::new() };
        if !self.shows(&known) {
            return Vec::new();
        }
        let mut categories: Vec<Category> =
            known.needs.unwrap_or_default().into_iter().map(|(category, _)| category).collect();
        categories.dedup();
        categories
    }

    /// The record as the recipient may see it, or `None` when they may not see
    /// it at all. Works on a current record and on a revision.
    pub fn record(&self, record: &Value) -> Option<Value> {
        let known = self.describe(record)?;
        if !self.shows(&known) {
            return None;
        }
        if self.access.is_full() {
            return Some(record.clone());
        }
        let record_type = record_type_of(record)?;
        let data = record.get("data")?;
        let main = record_class(record_type, data);
        let day = known.day.as_deref();
        let mut out = Map::new();
        for (key, value) in record.as_object()? {
            match key.as_str() {
                "data" => {
                    out.insert(key.clone(), Value::Object(self.data(record_type, main, data, day)));
                }
                "extensions" => {
                    let kept: Map<String, Value> = value
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter(|(name, _)| self.reads(extension_class(name, main), day))
                        .map(|(name, value)| (name.clone(), self.walk(value, day)))
                        .collect();
                    if !kept.is_empty() {
                        out.insert(key.clone(), Value::Object(kept));
                    }
                }
                "changed_by" => {
                    out.insert(key.clone(), self.actor(value));
                }
                _ => {
                    out.insert(key.clone(), value.clone());
                }
            }
        }
        Some(Value::Object(out))
    }

    fn data(&self, record_type: RecordType, main: Class, data: &Value, day: Option<&str>) -> Map<String, Value> {
        let mut out = Map::new();
        let own = self.is_own(data);
        for (field, value) in data.as_object().into_iter().flatten() {
            let Some(rule) = field_rule(record_type, field) else { continue };
            if let Some(kept) = self.kept(record_type, main, rule, value, day, own) {
                out.insert(field.clone(), kept);
            }
        }
        out
    }

    /// What the recipient sees of one field under its rule, or `None` when the
    /// field is left out. An app's change is compared with it (D374).
    pub(super) fn kept(
        &self,
        record_type: RecordType,
        main: Class,
        rule: FieldRule,
        value: &Value,
        day: Option<&str>,
        own: bool,
    ) -> Option<Value> {
        match rule {
            FieldRule::Record | FieldRule::SourceId => Some(self.walk(value, day)),
            FieldRule::In(class) => self.reads(class, day).then(|| self.walk(value, day)),
            FieldRule::FreeText => self.reads(free_text(), day).then(|| value.clone()),
            FieldRule::Supplied => {
                let kept: Map<String, Value> = value
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(key, _)| self.reads(supplied_field_class(record_type, key, main), day))
                    .map(|(key, value)| (key.clone(), self.walk(value, day)))
                    .collect();
                (!kept.is_empty()).then_some(Value::Object(kept))
            }
            FieldRule::Summaries => Some(self.summaries(record_type, main, value, day)),
            FieldRule::Segments => Some(Value::Array(
                value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|segment| {
                        let mut segment = segment.as_object().cloned().unwrap_or_default();
                        if let Some(summaries) = segment.get("source_reported_summaries").cloned() {
                            segment.insert(
                                "source_reported_summaries".into(),
                                self.summaries(record_type, main, &summaries, day),
                            );
                        }
                        Value::Object(segment)
                    })
                    .collect(),
            )),
            FieldRule::Link => value.as_str().filter(|id| self.sees(id)).map(|_| value.clone()),
            FieldRule::Links => {
                let kept: Vec<Value> = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|id| id.as_str().is_some_and(|id| self.sees(id)))
                    .cloned()
                    .collect();
                (!kept.is_empty()).then_some(Value::Array(kept))
            }
            FieldRule::Authorship => {
                let mut authorship = value.as_object().cloned().unwrap_or_default();
                if let Some(author) = authorship.get("author").cloned() {
                    authorship.insert("author".into(), if own { author } else { self.actor(&author) });
                }
                Some(self.walk(&Value::Object(authorship), day))
            }
            FieldRule::Actor => Some(self.actor(value)),
            FieldRule::Parts(rules) => {
                let mut parts = Map::new();
                for (key, item) in value.as_object().into_iter().flatten() {
                    let Some((_, rule)) = rules.iter().find(|(name, _)| name == key) else { continue };
                    if let Some(kept) = self.kept(record_type, main, *rule, item, day, own) {
                        parts.insert(key.clone(), kept);
                    }
                }
                (!parts.is_empty()).then_some(Value::Object(parts))
            }
        }
    }

    fn summaries(&self, record_type: RecordType, main: Class, value: &Value, day: Option<&str>) -> Value {
        Value::Array(
            value
                .as_array()
                .into_iter()
                .flatten()
                .filter(|summary| {
                    let name = summary.get("summary_type").and_then(Value::as_str).unwrap_or_default();
                    self.reads(source_summary_class(record_type, name, main), day)
                })
                .cloned()
                .collect(),
        )
    }

    /// A person named as an author or actor: another person's name is account
    /// identity, so it is left out (D347).
    fn actor(&self, value: &Value) -> Value {
        let mut actor = value.as_object().cloned().unwrap_or_default();
        let coach = actor.get("author_type").and_then(Value::as_str) == Some("coach");
        let mine = self
            .access
            .author_id
            .as_deref()
            .is_some_and(|mine| actor.get("coach_id").and_then(Value::as_str) == Some(mine));
        if coach && !mine && !self.access.is_full() {
            actor.remove("coach");
        }
        Value::Object(actor)
    }

    /// Copy a kept value. A reference to a record the recipient cannot see is
    /// left out, and so is a named time zone without `location` (D340).
    fn walk(&self, value: &Value, day: Option<&str>) -> Value {
        match value {
            Value::Object(map) => {
                let mut out = Map::new();
                for (key, item) in map {
                    if matches!(key.as_str(), "source_time_zone" | "source_time_zone_meaning")
                        && !self.reads(Class::In(Category::Location, DetailLevel::Summary), day)
                    {
                        continue;
                    }
                    if is_reference(item) && !self.reference_seen(item) {
                        continue;
                    }
                    out.insert(key.clone(), self.walk(item, day));
                }
                Value::Object(out)
            }
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .filter(|item| !is_reference(item) || self.reference_seen(item))
                    .map(|item| self.walk(item, day))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    fn reference_seen(&self, reference: &Value) -> bool {
        reference.get("record_id").and_then(Value::as_str).is_some_and(|id| self.sees(id))
    }
}

/// Free text: `personal_notes` at the summary level (D342).
pub(super) fn free_text() -> Class {
    Class::In(Category::PersonalNotes, DetailLevel::Summary)
}

/// Whether a value is a reference to an exact record revision:
/// `{record_id, revision}` and nothing else.
pub(super) fn is_reference(value: &Value) -> bool {
    value.as_object().is_some_and(|map| {
        map.len() == 2
            && map.get("record_id").is_some_and(Value::is_string)
            && map.get("revision").is_some_and(Value::is_number)
    })
}

/// Filter a list of current records for a recipient, keeping their order.
/// `lookup` answers links outside the list.
pub fn filter_records(
    access: &AccessDescription,
    now: &str,
    records: &[Value],
    lookup: &dyn RecordLookup,
) -> Vec<Value> {
    let filter = Filter::new(access, now, lookup);
    records.iter().filter_map(|record| filter.record(record)).collect()
}

/// When a record arrived in the record: a measured record's `received_at`,
/// otherwise when it was created. The host's freshness answer uses it.
pub fn record_arrival(record: &Value) -> Option<String> {
    record.pointer("/data/received_at").or_else(|| record.get("created_at")).and_then(Value::as_str).map(str::to_string)
}
