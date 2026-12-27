//! What an AI app may see and do, by the access the athlete chose (spec section
//! 13, D378).
//!
//! Full access and read only see the whole record, as the terminal does. Chosen
//! data uses the same core filter the host uses for coaches and apps (D340):
//! every record a result holds is filtered, a calculation runs only when every
//! record it read is shared, and a change keeps the parts the app cannot read
//! (D374).

use std::collections::BTreeMap;
use std::path::Path;

use crate::access::{self, AccessDescription, AccessOperation, Class, Filter, RecordLookup};
use crate::calculate::RecordKind;
use crate::json::{Map, Value};
use crate::model::{PointMeasurementType, RecordType, RecordingQuantity, SeriesQuantity};
use crate::store::{OpenOptions, Store};

use super::catalog::{Kind, ToolSpec};
use super::settings::Access;

/// True when the access lists this tool (spec section 13.1).
pub fn allows(access: &Access, tool: &ToolSpec) -> bool {
    match access {
        Access::Full => true,
        Access::ReadOnly => tool.kind == Kind::Read,
        Access::Choose { changes, .. } => {
            !tool.owner && (tool.kind == Kind::Read || (*changes && tool.kind == Kind::Save))
        }
    }
}

/// True when the access lists the preview tool: it can save something.
pub fn allows_preview(access: &Access) -> bool {
    match access {
        Access::Full => true,
        Access::ReadOnly => false,
        Access::Choose { changes, .. } => *changes,
    }
}

/// The refusal for a tool the access does not list. Through a hosted connector
/// the athlete chose the access on the host's approval page, and a linked
/// computer applies it as the host sends it (spec section 15.2). The account
/// page only withdraws an app, so new access is chosen when the app asks again.
pub fn not_allowed(tool: &str, app: Option<&str>, hosted: bool) -> String {
    if hosted {
        return format!("This app's access does not include {tool}. {HOSTED_CHANGE}");
    }
    let change = match app {
        Some(app) => format!("ath mcp access {app}"),
        None => "ath mcp access".to_string(),
    };
    format!("This app's access does not include {tool}. The athlete can change what it may do with `{change}`.")
}

/// How the athlete gives a hosted chat app other access: the account page
/// withdraws the app, and the next call from the chat asks again.
const HOSTED_CHANGE: &str =
    "The athlete can withdraw this app on the host's account page, then ask in the chat again and choose new access.";

/// Current records read by ID from the record, for the filter's links and
/// inputs.
struct StoreLookup<'a>(&'a Store);

impl RecordLookup for StoreLookup<'_> {
    fn current(&self, record_id: &str) -> Option<Value> {
        self.0.get_record(record_id).ok().flatten().map(|record| record.to_value())
    }
}

fn open(record: &Path) -> Result<Store, String> {
    Store::open(record, OpenOptions { read_only: true, allow_outdated_schema: false })
        .map_err(|error| error.to_string())
}

fn now() -> String {
    crate::model::time::now_utc()
}

/// The records a call names by ID that the app may not see, with chosen data:
/// hidden ones, deleted ones, and ones the record does not hold. The connector
/// runs the call as if none of them existed, so a hidden record looks the same
/// as a missing one (spec section 13.1). A value that is not a record ID is
/// left to the command, which refuses it.
pub fn unseen(
    access: &Access,
    tool: &ToolSpec,
    inputs: &Map<String, Value>,
    record: &Path,
) -> Result<Vec<String>, String> {
    let Some(description) = access.description() else { return Ok(Vec::new()) };
    let named = named_records(tool, inputs);
    if named.is_empty() {
        return Ok(Vec::new());
    }
    let store = open(record)?;
    let lookup = StoreLookup(&store);
    let filter = Filter::new(&description, &now(), &lookup);
    Ok(named.into_iter().filter(|id| !filter.sees(id)).collect())
}

/// The record IDs a call's inputs name, for the tools chosen data lists.
fn named_records(tool: &ToolSpec, inputs: &Map<String, Value>) -> Vec<String> {
    let text = |name: &str| inputs.get(name).and_then(Value::as_str);
    let names: &[&str] = match tool.path {
        ["records", "show"] | ["correct"] | ["delete"] => &["record_id"],
        ["recordings"] => &["recording"],
        ["calculate"] => &["session"],
        ["link"] => &["result_id", "session_id"],
        ["lookup"] => &["reference"],
        _ => &[],
    };
    let mut named: Vec<String> = Vec::new();
    for value in names.iter().filter_map(|name| text(name)) {
        let id = if tool.path == ["lookup"] { reference_record_id(value) } else { value };
        if crate::model::is_record_id(id) && !named.iter().any(|seen| seen == id) {
            named.push(id.to_string());
        }
    }
    named
}

/// The record ID in a reference `ath lookup` reads: a record ID, `<id>@<revision>`,
/// or `athleticstandard:<database_id>/<record_id>@<revision>`.
fn reference_record_id(reference: &str) -> &str {
    let reference = reference.trim();
    let rest = match reference.strip_prefix(crate::store::lookup::PREFIX) {
        Some(rest) => rest.split_once('/').map_or(rest, |(_, rest)| rest),
        None => reference,
    };
    rest.split_once('@').map_or(rest, |(id, _)| id)
}

/// Check a read with chosen data before it runs, from its inputs alone. A read
/// that could reach a category the app is not given is refused whatever the
/// record holds, so the refusal says nothing about what is there.
pub fn check_read(access: &Access, tool: &ToolSpec, inputs: &Map<String, Value>) -> Result<(), String> {
    let Some(description) = access.description() else { return Ok(()) };
    let lookup = access::MemoryLookup::default();
    let filter = Filter::new(&description, &now(), &lookup);
    let reads = |class: Class| filter.reads(class, None);
    let text = |name: &str| inputs.get(name).and_then(Value::as_str);
    if let ["recordings"] = tool.path {
        // One recording read by its ID is checked as that record. A time range
        // reads every recording of the quantity in it, in a workout or not.
        // The command refuses a quantity it does not know.
        let Some(quantity) = text("quantity").and_then(RecordingQuantity::parse) else { return Ok(()) };
        if text("recording").is_some() {
            return Ok(());
        }
        if quantity == RecordingQuantity::Position {
            if !reads(access::recording_class(quantity, false)) {
                return Err("position recordings are location data, which this app is not given".to_string());
            }
        } else if !(reads(access::recording_class(quantity, true)) && reads(access::recording_class(quantity, false))) {
            let outside = access::recording_class(quantity, false).category().map_or("", |category| category.as_str());
            return Err(format!(
                "{quantity} recordings across a time range are workout_streams in a workout and {outside} outside one, and this app is not given both. Read one recording by its ID instead."
            ));
        }
    }
    if let ["calculate"] = tool.path {
        // A calculation reads every current record of its quantities in the
        // range, and the receipt lists only the first 1,000. So every class
        // the quantities can have must be shared before it runs.
        let kind = match text("record_kind") {
            None => RecordKind::Measurement,
            Some(name) => match RecordKind::parse(name) {
                Some(kind) => kind,
                None => return Ok(()),
            },
        };
        for quantity in [text("quantity"), text("other_quantity")].into_iter().flatten() {
            // The command refuses a measurement quantity it does not know.
            let Some(classes) = calculation_classes(kind, quantity) else { continue };
            if let Some(class) = classes.into_iter().find(|class| !reads(*class)) {
                return Err(match class.category() {
                    Some(category) => {
                        format!("a calculation over {quantity} reads {category} data, which this app is not given")
                    }
                    None => format!(
                        "a calculation over {quantity} reads data Athletic Standard has not classified, which is never shared"
                    ),
                });
            }
        }
    }
    Ok(())
}

/// Every class the records a range calculation reads for one quantity can
/// have, or `None` for a measurement quantity the command does not know.
fn calculation_classes(kind: RecordKind, quantity: &str) -> Option<Vec<Class>> {
    use crate::access::names;
    match kind {
        RecordKind::Measurement => {
            // Point measurements and samples of the quantity, such as a daily
            // hrv_sdnn and the beat-to-beat one.
            let point = PointMeasurementType::parse(quantity).map(access::point_quantity_class);
            let sample = SeriesQuantity::parse(quantity).map(access::series_quantity_class);
            let classes: Vec<Class> = [point, sample].into_iter().flatten().collect();
            (!classes.is_empty()).then_some(classes)
        }
        RecordKind::ProviderScore => Some(vec![names::provider_score_class(quantity)]),
        RecordKind::ProviderSummary => Some(vec![names::provider_summary_class(quantity)]),
        RecordKind::SessionSummary => {
            // A summary a sleep or a workout reported: each session, and the
            // summary of that name on it. A name only one type classifies is
            // checked on each input after the run (see `session_summaries_shown`).
            let mut classes = Vec::new();
            for record_type in SESSION_TYPES {
                let main = access::record_class(record_type, &Value::Null);
                let class = access::source_summary_class(record_type, quantity, main);
                if class != Class::Unclassified {
                    classes.extend([main, class]);
                }
            }
            Some(if classes.is_empty() { vec![Class::Unclassified] } else { classes })
        }
    }
}

/// The record types whose reported summaries a calculation reads.
const SESSION_TYPES: [RecordType; 2] = [RecordType::SleepSession, RecordType::WorkoutSession];

/// Whether the app may read the summary a session-summary calculation read
/// from each of its inputs. An input whose type does not classify the summary
/// name is hidden. When the receipt lists only some inputs, the rest are
/// shared only when both session types classify the name.
fn session_summaries_shown(store: &Store, filter: &Filter<'_>, inputs: &Map<String, Value>, result: &Value) -> bool {
    if inputs.get("record_kind").and_then(Value::as_str) != Some(RecordKind::SessionSummary.as_str()) {
        return true;
    }
    let quantity = inputs.get("quantity").and_then(Value::as_str).unwrap_or_default();
    let class_on = |record_type: RecordType, data: &Value| {
        access::source_summary_class(record_type, quantity, access::record_class(record_type, data))
    };
    let truncated = result.pointer("/input/references_truncated").and_then(Value::as_bool).unwrap_or(true);
    if truncated && SESSION_TYPES.iter().any(|record_type| class_on(*record_type, &Value::Null) == Class::Unclassified)
    {
        return false;
    }
    let listed = result.pointer("/input/record_references").and_then(Value::as_array).into_iter().flatten();
    listed.filter_map(|reference| reference.get("record_id").and_then(Value::as_str)).all(|id| {
        store.get_record(id).ok().flatten().is_some_and(|input| {
            let data = input.data.to_value();
            filter.reads(class_on(input.record_type(), &data), None)
        })
    })
}

/// Check, and where needed change, a call's inputs before it runs with chosen
/// data. A change keeps the parts the app cannot read, and a save must stay in
/// the shared categories.
pub fn before(access: &Access, tool: &ToolSpec, inputs: &mut Map<String, Value>, record: &Path) -> Result<(), String> {
    let Some(description) = access.description() else { return Ok(()) };
    if tool.kind != Kind::Save {
        return Ok(());
    }
    let store = open(record)?;
    let lookup = StoreLookup(&store);
    let filter = Filter::new(&description, &now(), &lookup);
    let at = now();
    let current = |id: &str| -> Result<(RecordType, Value), String> {
        let found = store.get_record(id).map_err(|error| error.to_string())?;
        match found {
            Some(record) if !record.is_deleted && filter.sees(id) => Ok((record.record_type(), record.data.to_value())),
            _ => Err(format!("record not found: {id}")),
        }
    };
    let text = |name: &str| inputs.get(name).and_then(Value::as_str).map(str::to_string);
    match tool.path {
        ["correct"] => {
            let id = text("record_id").ok_or("record_id is required")?;
            let (record_type, existing) = current(&id)?;
            let sent = inputs.get("data").cloned().ok_or("data is required")?;
            // Any other value would be merged as an empty record, and the
            // change would erase every part the app can see. The command
            // refuses it with full access, so chosen data refuses it too.
            if !sent.is_object() {
                return Err("data must be a complete record data object".to_string());
            }
            if let Some(field) = hidden_retired_field(&filter, &id, record_type, &existing) {
                return Err(format!(
                    "This workout holds {field}, which Athletic Standard 3.0.0 retired (D301). A correction removes it, and this app cannot read it. The athlete can correct this workout on the terminal, or from an app with full access."
                ));
            }
            let kept = access::keep_unread_parts(&description, record_type, &sent, &existing, &at, &lookup)?;
            access::check_write(&description, AccessOperation::Change, record_type, &kept, Some(&existing), &at)?;
            inputs.insert("data".into(), kept);
        }
        ["delete"] => {
            let id = text("record_id").ok_or("record_id is required")?;
            let (record_type, existing) = current(&id)?;
            access::check_write(&description, AccessOperation::Delete, record_type, &existing, Some(&existing), &at)?;
        }
        ["link"] => {
            let result = text("result_id").ok_or("result_id is required")?;
            let session = text("session_id").ok_or("session_id is required")?;
            let (record_type, existing) = current(&result)?;
            current(&session)?;
            access::check_write(&description, AccessOperation::Change, record_type, &existing, Some(&existing), &at)?;
        }
        _ => {}
    }
    Ok(())
}

/// A retired field that a workout saved before 3.0.0 still holds and the app
/// cannot read. `ath correct` removes every retired field and shows its value
/// in the preview (D301), so the app would see a value it may not read and
/// remove a part it cannot see (D374).
fn hidden_retired_field(
    filter: &Filter<'_>,
    id: &str,
    record_type: RecordType,
    existing: &Value,
) -> Option<&'static str> {
    if record_type != RecordType::WorkoutSession {
        return None;
    }
    let stored = serde_json::json!({ "record_id": id, "record_type": record_type.as_str(), "data": existing });
    let shown = filter.record(&stored).and_then(|record| record.get("data").cloned()).unwrap_or(Value::Null);
    crate::model::RETIRED_WORKOUT_FIELDS
        .into_iter()
        .find(|field| existing.get(*field).is_some() && shown.get(*field).is_none())
}

/// Check what a preview of `log` would add: every planned record must be in a
/// shared category the app may add to.
pub fn check_planned(access: &Access, preview: &Value) -> Result<(), String> {
    let Some(description) = access.description() else { return Ok(()) };
    let at = now();
    for planned in preview.get("records").and_then(Value::as_array).into_iter().flatten() {
        let Some(record_type) = planned.get("record_type").and_then(Value::as_str).and_then(RecordType::parse) else {
            continue;
        };
        let data = planned.get("data").cloned().unwrap_or(Value::Null);
        access::check_write(&description, AccessOperation::Add, record_type, &data, None, &at)?;
    }
    Ok(())
}

/// With chosen data, check the attachment records a correction would add: they
/// are records of their own, in `attachments_and_files`, whatever the corrected
/// record is.
pub fn check_attached(access: &Access, preview: &Value) -> Result<(), String> {
    let Some(description) = access.description() else { return Ok(()) };
    let at = now();
    for attached in preview.get("attachments").and_then(Value::as_array).into_iter().flatten() {
        let data = attached.get("data").cloned().unwrap_or(Value::Null);
        access::check_write(&description, AccessOperation::Add, RecordType::Attachment, &data, None, &at)?;
    }
    Ok(())
}

/// Filter what a call returned for chosen data. Full access and read only get
/// the result as it is.
pub fn after(
    access: &Access,
    tool: &ToolSpec,
    inputs: &Map<String, Value>,
    result: Value,
    record: &Path,
) -> Result<Value, String> {
    let Some(description) = access.description() else { return Ok(result) };
    let store = open(record)?;
    let lookup = StoreLookup(&store);
    let at = now();
    let filter = Filter::new(&description, &at, &lookup);
    match tool.path {
        ["stats"] => return visible_counts(&store, &filter, &description),
        ["series"] | ["recordings"] | ["calculate"] => {
            // A total, a series, a recording, or a calculation is shared only
            // when every record it read is: a hidden reading could change a
            // mean or a count. A recording names itself by `recording_id`.
            let mut read = Vec::new();
            references(&result, &mut read);
            let hidden = read.iter().any(|id| !filter.sees(id))
                || (tool.path == ["recordings"] && !recordings_shown(&store, &filter, &result))
                || (tool.path == ["calculate"] && !session_summaries_shown(&store, &filter, inputs, &result));
            if hidden {
                return Err(format!(
                    "{} reads data this app may not see, so its result is not shared. The athlete can share more with `ath mcp access`. For a hosted connector, the athlete can withdraw this app on the host's account page, then ask in the chat again and choose new access.",
                    tool.name()
                ));
            }
            if read.is_empty() && tool.path == ["series"] {
                let quantity = inputs.get("quantity").and_then(Value::as_str).unwrap_or_default();
                let shared = crate::model::SeriesQuantity::parse(quantity)
                    .is_some_and(|quantity| filter.reads(access::series_quantity_class(quantity), None));
                if !shared {
                    return Err(format!("the {quantity} series is not shared with this app"));
                }
            }
        }
        _ => {}
    }
    let mut result = result;
    keep_shown(&filter, &mut result);
    shown_sides(&filter, &mut result);
    if tool.path == ["recordings"] {
        hide_unseen_workouts(&filter, &mut result);
    }
    if tool.path == ["records", "show"] && result.get("record").is_none_or(Value::is_null) {
        let id = inputs.get("record_id").and_then(Value::as_str).unwrap_or_default();
        return Err(format!("record not found: {id}"));
    }
    if let Some(object) = result.as_object_mut() {
        object.remove("file");
    }
    Ok(result)
}

/// Whether the app may see every recording an `ath recordings` result read, at
/// the revision it read. A recording's category can change with its revision,
/// such as when a correction links it to a workout.
fn recordings_shown(store: &Store, filter: &Filter<'_>, result: &Value) -> bool {
    result.get("recordings").and_then(Value::as_array).into_iter().flatten().all(|item| {
        let Some(id) = item.get("recording_id").and_then(Value::as_str) else { return false };
        let Some(revision) = item.get("revision").and_then(Value::as_u64) else { return false };
        let Some(current) = store.get_record(id).ok().flatten() else { return false };
        if !filter.sees(id) {
            return false;
        }
        if current.current_revision == revision {
            return true;
        }
        store.revision(id, revision).ok().flatten().is_some_and(|read| {
            let record = serde_json::json!({
                "record_id": id,
                "record_type": read.record_type().as_str(),
                "data": read.data.to_value(),
            });
            filter.shows_record(&record)
        })
    })
}

/// A recording names the workout it belongs to. The link is left out when the
/// app may not see that workout, as the filter leaves it out of the record.
fn hide_unseen_workouts(filter: &Filter<'_>, result: &mut Value) {
    let Some(items) = result.get_mut("recordings").and_then(Value::as_array_mut) else { return };
    for item in items.iter_mut().filter_map(Value::as_object_mut) {
        if item.get("workout_session_id").and_then(Value::as_str).is_some_and(|workout| !filter.sees(workout)) {
            item.remove("workout_session_id");
        }
    }
}

/// Replace every record a result holds with what the filter shows: a record in
/// a list is left out, and a record in a field becomes null. A record is an
/// object with `record_id`, `record_type`, and `data`.
fn keep_shown(filter: &Filter<'_>, value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.retain_mut(|item| {
                if is_record(item) {
                    match filter.record(item) {
                        Some(shown) => {
                            *item = shown;
                            true
                        }
                        None => false,
                    }
                } else if let Some(id) = item.get("record_id").and_then(Value::as_str).filter(|_| item.is_object()) {
                    // A summary of a record, such as a recording in a list.
                    let seen = filter.sees(id);
                    if seen {
                        keep_shown(filter, item);
                    }
                    seen
                } else {
                    keep_shown(filter, item);
                    true
                }
            });
        }
        Value::Object(map) => {
            for (_, item) in map.iter_mut() {
                if is_record(item) {
                    *item = filter.record(item).unwrap_or(Value::Null);
                } else {
                    keep_shown(filter, item);
                }
            }
        }
        _ => {}
    }
}

/// A `correct` preview shows the record's data before and after the change, as
/// bare data. Each side is filtered as the record it belongs to.
fn shown_sides(filter: &Filter<'_>, value: &mut Value) {
    let Some(map) = value.as_object_mut() else { return };
    let (Some(Value::String(record_id)), Some(Value::String(record_type))) =
        (map.get("record_id").cloned(), map.get("record_type").cloned())
    else {
        return;
    };
    for side in ["before", "after"] {
        if let Some(data) = map.get(side).cloned() {
            let record = serde_json::json!({ "record_id": record_id, "record_type": record_type, "data": data });
            let shown = filter.record(&record).and_then(|record| record.get("data").cloned()).unwrap_or(Value::Null);
            map.insert(side.to_string(), shown);
        }
    }
}

fn is_record(value: &Value) -> bool {
    value.get("record_id").is_some_and(Value::is_string)
        && value.get("record_type").is_some_and(Value::is_string)
        && value.get("data").is_some()
}

/// Every record a result says it read: each `{record_id, revision}` reference,
/// and each `record_id` in an input list.
fn references(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let (Some(Value::String(id)), Some(Value::Number(_))) = (map.get("record_id"), map.get("revision")) {
                if !out.contains(id) {
                    out.push(id.clone());
                }
            }
            for item in map.values() {
                references(item, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                references(item, out);
            }
        }
        _ => {}
    }
}

/// Counts of the current records the app may see, by type.
fn visible_counts(store: &Store, filter: &Filter<'_>, description: &AccessDescription) -> Result<Value, String> {
    let mut by_type: BTreeMap<String, u64> = BTreeMap::new();
    let mut total = 0u64;
    store
        .each_current_record(None, false, |record| {
            if filter.record(&record.to_value()).is_some() {
                *by_type.entry(record.record_type().as_str().to_string()).or_default() += 1;
                total += 1;
            }
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    let categories: Vec<Value> = description
        .permissions
        .iter()
        .map(|permission| Value::String(permission.category.as_str().to_string()))
        .collect();
    Ok(serde_json::json!({
        "current_records": { "total": total, "by_type": by_type },
        "shared_categories": categories,
    }))
}

#[cfg(test)]
mod tests {
    use super::super::catalog::find;
    use super::*;

    #[test]
    fn each_level_lists_its_tools() {
        let chosen = Access::Choose { categories: vec!["completed_workouts".into()], changes: false };
        let with_changes = Access::Choose { categories: vec!["completed_workouts".into()], changes: true };
        for (name, full, read_only, chosen_only, changes) in [
            ("records_list", true, true, true, true),
            ("log", true, false, false, true),
            ("erase", true, false, false, false),
            ("connect_status", true, true, false, false),
            ("key_set", true, false, false, false),
        ] {
            let tool = find(name).unwrap();
            assert_eq!(allows(&Access::Full, tool), full, "{name} full");
            assert_eq!(allows(&Access::ReadOnly, tool), read_only, "{name} read only");
            assert_eq!(allows(&chosen, tool), chosen_only, "{name} chosen");
            assert_eq!(allows(&with_changes, tool), changes, "{name} with changes");
        }
        assert!(!allows_preview(&Access::ReadOnly) && !allows_preview(&chosen) && allows_preview(&with_changes));
    }

    #[test]
    fn references_find_every_record_a_result_read() {
        let value = serde_json::json!({ "inputs": [{ "record_id": "a", "revision": 1 }, { "record_id": "b", "revision": 2 }], "nested": { "evidence": { "record_id": "a", "revision": 1 } } });
        let mut read = Vec::new();
        references(&value, &mut read);
        assert_eq!(read, ["a", "b"]);
    }
}
