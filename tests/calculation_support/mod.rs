//! A small database for calculation tests and skill examples.
//!
//! Records are written in a short form: the fields that matter to a
//! calculation, with an `id` the test chooses. The helper fills in the
//! envelope, the source, timestamps, and receipts, so a test or a skill's
//! worked example states only what the calculation reads.
//!
//! Short forms by `record_type`:
//!
//! - `point_measurement`, `measurement_sample`: `quantity`, `at`, `value`,
//!   optional `basis` (`field_basis.value`) and `source`.
//! - `sleep_session`, `workout_session`: `start`, `end`, and any other data
//!   fields as written, such as `asleep_seconds` or `heart_rate_samples`.
//! - `athlete_report`: `report_type`, `at`, optional `workout` (the `id` of a
//!   workout), and any other data fields.
//! - `athlete_profile`: data fields as written.
//! - `benchmark_result`: `benchmark` (a key), `at`, `score`, optional
//!   `segments` and `extensions`.
//!
//! - `device_recording`: `quantity`, `start`, optional `workout` (the `id` of
//!   a workout), `unit` (the quantity's usual unit), and the readings as
//!   `values` one every `every_s` seconds (default 1; `null` is a gap) or as
//!   `readings`, a list of `[offset_s, value]`, or as `steady`, pieces of
//!   `[seconds, value]` at one reading a second. `pauses` is a list of
//!   `[start_s, end_s]`.
//! - `intensity_reference`: data fields as written; the athlete authors it
//!   unless `authorship` is given.
//! - `planned_session`: data fields as written, with optional
//!   `completed_workout` (the `id` of a workout); the athlete authors it.
//! - `provider_score`: `metric`, `value`, `unit`, optional `at`, `scale`, and
//!   any other data fields. `provider_summary`: the same with `summary_type`.
//!
//! Any record may name a second `source` (`"source": "b"`); it gets its own
//! wearable source. A source whose name starts with `manual` is a manual
//! source. `"deleted": true` deletes the record after it is written, and
//! `{"delete": "<id>"}` deletes an earlier record, such as `source:b`, and
//! `{"correct": "<id>", "data": {...}}` replaces some of its data fields.

#![allow(dead_code)]

pub mod cases;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use athleticstandard::calculate;
use athleticstandard::json::{self, Value};
use athleticstandard::model::{point_measurement_unit, series_quantity_unit, RecordActor, RecordData, RecordType};
use athleticstandard::store::{Changes, CreateOptions, NewRecord, Store};
use serde_json::json;

/// A JSON value with every number as a double, for comparison.
pub fn canon(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Number(number) => {
            serde_json::Number::from_f64(number.as_f64().unwrap()).map(serde_json::Value::Number).unwrap()
        }
        serde_json::Value::Array(items) => serde_json::Value::Array(items.iter().map(canon).collect()),
        serde_json::Value::Object(map) => {
            serde_json::Value::Object(map.iter().map(|(key, item)| (key.clone(), canon(item))).collect())
        }
        other => other.clone(),
    }
}

pub struct Lab {
    pub directory: PathBuf,
    pub store: Store,
    ids: BTreeMap<String, String>,
    sources: BTreeMap<String, String>,
    next: u64,
}

fn receipt(at: &str) -> serde_json::Value {
    json!({
        "timestamp_text": at,
        "utc_offset_text": "Z",
        "utc_offset_meaning": "documented_recording_offset",
        "timestamp_basis": "source_instant"
    })
}

fn tool() -> RecordActor {
    serde_json::from_value(json!({ "author_type": "tool", "tool": "test", "tool_version": "1.0.0" })).unwrap()
}

fn athlete() -> RecordActor {
    serde_json::from_value(json!({ "author_type": "athlete" })).unwrap()
}

/// Copy every field except the short-form keys.
fn rest(record: &serde_json::Value, skip: &[&str]) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    for (key, value) in record.as_object().unwrap() {
        if !skip.contains(&key.as_str()) {
            out.insert(key.clone(), value.clone());
        }
    }
    out
}

impl Lab {
    pub fn new() -> Lab {
        let directory = athleticstandard::files::make_temporary_directory("ath-calculation-lab-").unwrap();
        let store = Store::create(directory.join("athlete.ath.sqlite"), CreateOptions::default()).unwrap();
        Lab { directory, store, ids: BTreeMap::new(), sources: BTreeMap::new(), next: 0x100 }
    }

    /// The record ID for a short `id`, made the first time it is used.
    pub fn id(&mut self, short: &str) -> String {
        if let Some(id) = self.ids.get(short) {
            return id.clone();
        }
        self.next += 1;
        let id = format!("01890f3e-e7d3-7cc0-88c8-{:012x}", self.next);
        self.ids.insert(short.to_string(), id.clone());
        id
    }

    /// The record ID of a named wearable source, made when first used.
    pub fn source_id(&mut self, name: &str) -> String {
        self.source(name)
    }

    fn source(&mut self, name: &str) -> String {
        if let Some(id) = self.sources.get(name) {
            return id.clone();
        }
        let id = self.id(&format!("source:{name}"));
        let source_type = if name.starts_with("manual") { "manual" } else { "wearable" };
        let data = json!({ "source_type": source_type, "data_writer": format!("Device {name}"), "data_route": "test" });
        self.create(RecordType::Source, &id, data, None, tool());
        self.sources.insert(name.to_string(), id.clone());
        id
    }

    fn create(
        &mut self,
        record_type: RecordType,
        id: &str,
        data: serde_json::Value,
        extensions: Option<serde_json::Value>,
        actor: RecordActor,
    ) {
        self.create_with(record_type, id, data, extensions, actor, Vec::new());
    }

    fn create_with(
        &mut self,
        record_type: RecordType,
        id: &str,
        data: serde_json::Value,
        extensions: Option<serde_json::Value>,
        actor: RecordActor,
        readings: Vec<athleticstandard::model::Reading>,
    ) {
        let mut value: Value = json::parse(&data.to_string()).unwrap();
        let retired = split_retired_workout_fields(record_type, &mut value);
        let data =
            RecordData::decode(record_type, &value).unwrap_or_else(|error| panic!("{record_type:?} {id}: {error:?}"));
        let extensions = extensions.map(|value| match json::parse(&value.to_string()).unwrap() {
            Value::Object(map) => athleticstandard::json::JsonObject(map),
            _ => panic!("extensions must be an object"),
        });
        let record = NewRecord {
            record_id: Some(id.to_string()),
            created_at: Some("2026-01-01T00:00:00.000Z".to_string()),
            extensions,
            ..NewRecord::new(data, actor)
        };
        let recording_readings = if record_type == RecordType::DeviceRecording {
            vec![athleticstandard::store::recording::RecordingReadings { record_id: id.to_string(), readings }]
        } else {
            Vec::new()
        };
        self.store.apply(Changes { creates: vec![record], recording_readings, ..Changes::default() }).unwrap();
        store_retired_workout_fields(self.store.path(), id, &retired);
    }

    /// Write short-form records in order.
    pub fn write(&mut self, records: &[serde_json::Value]) {
        for record in records {
            self.write_one(record);
        }
    }

    pub fn write_one(&mut self, record: &serde_json::Value) {
        if let Some(short) = record.get("delete").and_then(|value| value.as_str()) {
            let id = self.id(short);
            self.delete(&id);
            return;
        }
        if let Some(short) = record.get("correct").and_then(|value| value.as_str()) {
            let id = self.id(short);
            self.correct(&id, &record["data"]);
            return;
        }
        self.write_record(record);
        if record.get("deleted").and_then(|value| value.as_bool()) == Some(true) {
            let id = self.id(record["id"].as_str().unwrap());
            self.delete(&id);
        }
    }

    /// Delete a current record, keeping its history.
    fn delete(&mut self, id: &str) {
        let revision = self.store.get_record(id).unwrap().expect("a record to delete").current_revision;
        let deletion = athleticstandard::store::Deletion {
            record_id: id.to_string(),
            expected_revision: revision,
            deleted_by: tool(),
            deleted_at: Some("2026-01-02T00:00:00.000Z".to_string()),
        };
        self.store.apply(Changes { deletions: vec![deletion], ..Changes::default() }).unwrap();
    }

    /// Replace some data fields of a current record with a correction, so its
    /// revision advances.
    fn correct(&mut self, id: &str, fields: &serde_json::Value) {
        let current = self.store.get_record(id).unwrap().expect("a record to correct");
        let mut data: serde_json::Value = serde_json::from_str(&current.data.to_json()).unwrap();
        for (key, value) in fields.as_object().expect("fields to replace") {
            data[key] = value.clone();
        }
        let value: Value = json::parse(&data.to_string()).unwrap();
        let correction = athleticstandard::store::Correction {
            record_id: id.to_string(),
            expected_revision: current.current_revision,
            data: RecordData::decode(current.record_type(), &value).unwrap(),
            extensions: athleticstandard::store::ExtensionsUpdate::Keep,
            changed_by: tool(),
            became_known_at: Some("2026-01-03T00:00:00.000Z".to_string()),
            became_known_at_basis: athleticstandard::model::BecameKnownAtBasis::LocalWrite,
            stale_style: athleticstandard::store::write::StaleStyle::Revision,
        };
        self.store.apply(Changes { corrections: vec![correction], ..Changes::default() }).unwrap();
    }

    /// Every record as current-record JSON, deleted ones included, in creation
    /// order: what an app supplies to a memory snapshot.
    pub fn current_records(&self) -> Value {
        let options = athleticstandard::store::read::ListOptions {
            record_type: None,
            include_deleted: true,
            limit: athleticstandard::store::read::MAX_LIST_LIMIT,
        };
        Value::Array(self.store.list_records(&options).unwrap().iter().map(|record| record.to_value()).collect())
    }

    fn write_record(&mut self, record: &serde_json::Value) {
        let kind = record["record_type"].as_str().unwrap();
        let id = self.id(record["id"].as_str().unwrap());
        let source_name = record.get("source").and_then(|value| value.as_str()).unwrap_or("a").to_string();
        let at = |key: &str| record.get(key).and_then(|value| value.as_str()).map(str::to_string);
        match kind {
            "point_measurement" | "measurement_sample" => {
                let source = self.source(&source_name);
                let quantity = record["quantity"].as_str().unwrap();
                let unit = point_measurement_unit(quantity).or_else(|| series_quantity_unit(quantity)).unwrap();
                let when = at("at").unwrap();
                let value = &record["value"];
                let mut data = json!({
                    "source_id": source,
                    "received_at": when,
                    "received_at_basis": "import_time",
                    "quantity": quantity,
                    "recorded_at": when,
                    "input_timestamp": receipt(&when),
                    "value": { "standard_value": value, "standard_unit": unit, "input_value": value, "input_unit": unit }
                });
                for (key, extra) in
                    rest(record, &["id", "record_type", "quantity", "at", "value", "basis", "source", "deleted"])
                {
                    data[key] = extra;
                }
                if let Some(basis) = record.get("basis") {
                    data["field_basis"] = json!({ "value": basis });
                }
                let record_type = if kind == "point_measurement" {
                    RecordType::PointMeasurement
                } else {
                    RecordType::MeasurementSample
                };
                self.create(record_type, &id, data, None, tool());
            }
            "sleep_session" | "workout_session" => {
                let source = self.source(&source_name);
                let (start, end) = (at("start").unwrap(), at("end").unwrap());
                let mut data = rest(record, &["id", "record_type", "start", "end", "source", "deleted"]);
                data.insert("source_id".into(), json!(source));
                data.insert("received_at".into(), json!(end));
                data.insert("received_at_basis".into(), json!("import_time"));
                data.insert("start_at".into(), json!(start));
                data.insert("end_at".into(), json!(end));
                data.insert("input_start_timestamp".into(), receipt(&start));
                data.insert("input_end_timestamp".into(), receipt(&end));
                data.entry("source_reported_summaries").or_insert(json!([]));
                let record_type =
                    if kind == "sleep_session" { RecordType::SleepSession } else { RecordType::WorkoutSession };
                self.create(record_type, &id, serde_json::Value::Object(data), None, tool());
            }
            "athlete_report" => {
                let when = at("at").unwrap();
                let mut data = rest(record, &["id", "record_type", "at", "workout", "deleted"]);
                data.insert("reported_at".into(), json!(when));
                data.insert("input_reported_at".into(), receipt(&when));
                data.entry("reported_via").or_insert(json!("text"));
                if let Some(workout) = at("workout") {
                    data.insert("workout_session_id".into(), json!(self.id(&workout)));
                }
                self.create(RecordType::AthleteReport, &id, serde_json::Value::Object(data), None, athlete());
            }
            "athlete_profile" => {
                let data = rest(record, &["id", "record_type", "deleted"]);
                self.create(RecordType::AthleteProfile, &id, serde_json::Value::Object(data), None, athlete());
            }
            "benchmark_result" => {
                let source = self.source(&source_name);
                let key = record["benchmark"].as_str().unwrap();
                let definition = self.id(&format!("benchmark:{key}"));
                if let std::collections::btree_map::Entry::Vacant(entry) = self.ids.entry(format!("written:{key}")) {
                    entry.insert(definition.clone());
                    let data = json!({
                        "authorship": {
                            "author": { "author_type": "athlete" },
                            "authored_at": "2026-01-01T00:00:00.000Z",
                            "evidence": [],
                            "content_version": 1,
                            "status": "active"
                        },
                        "benchmark_key": key,
                        "benchmark_type": record.get("benchmark_type").cloned().unwrap_or(json!("custom")),
                        "score_type": "time",
                        "definition": key
                    });
                    self.create(RecordType::BenchmarkDefinition, &definition, data, None, athlete());
                }
                let when = at("at").unwrap();
                let mut data =
                    rest(record, &["id", "record_type", "at", "benchmark", "benchmark_type", "extensions", "source"]);
                data.insert("source_id".into(), json!(source));
                data.insert("received_at".into(), json!(when));
                data.insert("received_at_basis".into(), json!("import_time"));
                data.insert("benchmark_definition_id".into(), json!(definition));
                data.insert("recorded_at".into(), json!(when));
                data.insert("input_timestamp".into(), receipt(&when));
                let extensions = record.get("extensions").cloned();
                self.create(RecordType::BenchmarkResult, &id, serde_json::Value::Object(data), extensions, tool());
            }
            "device_recording" => {
                use athleticstandard::model::{Reading, ReadingValue};
                let source = self.source(&source_name);
                let quantity = record["quantity"].as_str().unwrap();
                let unit =
                    record.get("unit").and_then(|value| value.as_str()).map(str::to_string).unwrap_or_else(|| {
                        match quantity {
                            "power" => "W",
                            "heart_rate" => "bpm",
                            "cadence" => "rpm",
                            "speed" => "m/s",
                            "temperature" => "°C",
                            "position" => "deg",
                            _ => "m",
                        }
                        .to_string()
                    });
                let start = at("start").unwrap();
                let every = record.get("every_s").and_then(|value| value.as_f64()).unwrap_or(1.0);
                let mut readings: Vec<Reading> = Vec::new();
                let number = |offset_s: f64, value: &serde_json::Value| {
                    value.as_f64().map(|value| Reading {
                        offset_ms: (offset_s * 1000.0).round() as u64,
                        value: ReadingValue::Number(value),
                        duration_ms: None,
                    })
                };
                if let Some(values) = record.get("values").and_then(|value| value.as_array()) {
                    readings.extend(
                        values.iter().enumerate().filter_map(|(index, value)| number(index as f64 * every, value)),
                    );
                }
                // `steady`: pieces of `[seconds, value]`, one reading a second.
                if let Some(pieces) = record.get("steady").and_then(|value| value.as_array()) {
                    let mut second = 0.0;
                    for piece in pieces {
                        let (seconds, value) = (piece[0].as_f64().unwrap(), &piece[1]);
                        for _ in 0..seconds as u64 {
                            readings.extend(number(second, value));
                            second += 1.0;
                        }
                    }
                }
                if let Some(pairs) = record.get("readings").and_then(|value| value.as_array()) {
                    readings.extend(pairs.iter().filter_map(|pair| number(pair[0].as_f64()?, &pair[1])));
                }
                let mut data = json!({
                    "source_id": source,
                    "received_at": start,
                    "received_at_basis": "import_time",
                    "quantity": quantity,
                    "unit": unit,
                    "reading_kind": "instant",
                    "start_at": start,
                    "end_at": start,
                    "input_start_timestamp": receipt(&start),
                    "window_ms": 1000,
                    "reading_count": 0,
                    "blocks": [],
                });
                if let Some(workout) = at("workout") {
                    data["workout_session_id"] = json!(self.id(&workout));
                }
                if let Some(pauses) = record.get("pauses").and_then(|value| value.as_array()) {
                    data["pauses"] = serde_json::Value::Array(
                        pauses
                            .iter()
                            .map(|pause| {
                                let ms = |index: usize| (pause[index].as_f64().unwrap() * 1000.0).round() as u64;
                                json!({ "start_offset_ms": ms(0), "end_offset_ms": ms(1) })
                            })
                            .collect(),
                    );
                }
                self.create_with(RecordType::DeviceRecording, &id, data, None, tool(), readings);
            }
            "intensity_reference" | "planned_session" => {
                let mut data = rest(record, &["id", "record_type", "completed_workout"]);
                data.entry("authorship").or_insert(json!({
                    "author": { "author_type": "athlete" },
                    "authored_at": "2026-01-01T00:00:00.000Z",
                    "evidence": [],
                    "content_version": 1,
                    "status": "active"
                }));
                if let Some(workout) = at("completed_workout") {
                    data.insert("completed_workout_session_id".into(), json!(self.id(&workout)));
                }
                let record_type = if kind == "intensity_reference" {
                    RecordType::IntensityReference
                } else {
                    RecordType::PlannedSession
                };
                self.create(record_type, &id, serde_json::Value::Object(data), None, athlete());
            }
            "provider_score" | "provider_summary" => {
                let source = self.source(&source_name);
                let key = if kind == "provider_score" { "metric" } else { "summary_type" };
                let value = &record["value"];
                let unit = record["unit"].as_str().unwrap();
                let mut data = rest(record, &["id", "record_type", "at", "value", "unit", "source", "deleted"]);
                data.insert("source_id".into(), json!(source));
                data.insert("received_at".into(), json!("2026-01-01T00:00:00.000Z"));
                data.insert("received_at_basis".into(), json!("import_time"));
                data.insert(
                    "value".into(),
                    json!({ "standard_value": value, "standard_unit": unit, "input_value": value, "input_unit": unit }),
                );
                match at("at") {
                    Some(when) => {
                        data.insert("recorded_at".into(), json!(when));
                        data.insert("input_timestamp".into(), receipt(&when));
                    }
                    None => {
                        data.insert(
                            "input_timestamp".into(),
                            json!({ "timestamp_missing_reason": "not_provided_by_source", "utc_offset_missing_reason": "not_provided_by_source" }),
                        );
                    }
                }
                if kind == "provider_score" {
                    data.entry("scale").or_insert(json!("0-100"));
                }
                assert!(data.contains_key(key), "a {kind} needs {key}");
                let record_type =
                    if kind == "provider_score" { RecordType::ProviderScore } else { RecordType::ProviderSummary };
                self.create(record_type, &id, serde_json::Value::Object(data), None, tool());
            }
            other => panic!("the lab does not write {other}"),
        }
    }

    /// Run calculation file text on a short-form record. The text is
    /// installed as `.agents/skills/<name>/SKILL.md` in a new folder.
    pub fn apply_text(&mut self, text: &str, short: &str) -> serde_json::Value {
        let working = self.directory.join(format!("work-{}", self.next));
        self.next += 1;
        let folder = working.join(".agents/skills/lab-calculation");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("SKILL.md"), text).unwrap();
        let id = self.id(short);
        self.run(&working, "lab-calculation", &id)
    }

    /// Run a shipped calculation skill on a short-form record.
    pub fn apply_shipped(&mut self, name: &str, short: &str) -> serde_json::Value {
        let working = self.directory.join("empty-work");
        std::fs::create_dir_all(&working).unwrap();
        let id = self.id(short);
        self.run(&working, name, &id)
    }

    /// Run a shipped threshold file with `--set` parameters, on a short-form
    /// record when one is named, else on the window it reads.
    pub fn apply_shipped_with(
        &mut self,
        name: &str,
        short: Option<&str>,
        parameters: &serde_json::Map<String, serde_json::Value>,
    ) -> serde_json::Value {
        let working = self.directory.join("empty-work");
        std::fs::create_dir_all(&working).unwrap();
        let id = short.map(|short| self.id(short));
        let parameters: std::collections::BTreeMap<String, String> = parameters
            .iter()
            .map(|(key, value)| (key.clone(), value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string())))
            .collect();
        match calculate::apply_with(&self.store, name, id.as_deref(), &parameters, &working) {
            Ok(result) => serde_json::from_str(&json::encode(&result)).unwrap(),
            Err(error) => json!({ "error": error.to_string() }),
        }
    }

    fn run(&self, working: &Path, name: &str, id: &str) -> serde_json::Value {
        match calculate::apply(&self.store, name, id, working) {
            Ok(result) => serde_json::from_str(&json::encode(&result)).unwrap(),
            Err(error) => json!({ "error": error.to_string() }),
        }
    }

    /// Replace every record ID the lab made with its short name; a source
    /// becomes its name, such as `a`.
    pub fn shorten(&self, value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::String(text) => {
                match self.ids.iter().find(|(short, id)| *id == text && !short.starts_with("written:")) {
                    Some((short, _)) => json!(short.strip_prefix("source:").unwrap_or(short)),
                    None => value.clone(),
                }
            }
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(|item| self.shorten(item)).collect())
            }
            serde_json::Value::Object(map) => {
                serde_json::Value::Object(map.iter().map(|(key, item)| (key.clone(), self.shorten(item))).collect())
            }
            other => other.clone(),
        }
    }

    /// Run a range calculation from a short request: `operation`,
    /// `quantity`, and optional `record_kind`, `source` and `compare_source`
    /// (names), `other_quantity`, `session` (a short ID), `from`, `to`,
    /// `time_zone`, `group`, and `period_type`.
    pub fn calculate(&mut self, request: &serde_json::Value) -> serde_json::Value {
        let options = self.options(request);
        match calculate::calculate_range(&self.store, &options) {
            Ok(receipt) => serde_json::from_str(&json::encode(&receipt)).unwrap(),
            Err(error) => json!({ "error": error.to_string() }),
        }
    }

    /// The range options for a short request, with full IDs.
    pub fn options(&mut self, request: &serde_json::Value) -> athleticstandard::calculate::CalculateOptions {
        use athleticstandard::calculate::{CalculateOptions, Group, Operation, RecordKind};
        let text = |key: &str| request.get(key).and_then(|value| value.as_str()).map(str::to_string);
        let mut options = CalculateOptions::new(
            Operation::parse(&text("operation").unwrap()).expect("a range operation"),
            text("quantity").unwrap(),
        );
        if let Some(kind) = text("record_kind") {
            options.record_kind = RecordKind::parse(&kind).unwrap();
        }
        options.source_id = text("source").map(|name| self.source(&name));
        options.compare_source_id = text("compare_source").map(|name| self.source(&name));
        options.other_quantity = text("other_quantity");
        options.workout_session_id = text("session").map(|short| self.id(&short));
        options.from = text("from");
        options.to = text("to");
        options.time_zone = text("time_zone");
        if let Some(group) = text("group") {
            options.group = Group::parse(&group).unwrap();
        }
        options.provider_period_type =
            text("period_type").map(|kind| athleticstandard::model::ProviderReportingPeriodType::parse(&kind).unwrap());
        options
    }

    /// Save a verified copy of the database to `destination`.
    pub fn save_copy(&self, destination: &Path) {
        if destination.exists() {
            std::fs::remove_file(destination).unwrap();
        }
        self.store.create_verified_backup(destination).unwrap();
    }

    /// A one-line calculation block with settings.
    pub fn block(operation: &str, settings: &[(&str, &str)]) -> String {
        let mut text = format!("```ath-calculation\nname: lab-calculation\nuse: {operation}\n");
        for (key, value) in settings {
            text.push_str(&format!("{key}: {value}\n"));
        }
        text.push_str("```\n");
        text
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// Save a workout as a program before 3.0.0 could: without the two retired
/// fields through the library, which refuses them (D301), then with them
/// added by direct SQL to the stored revision and the typed row. Tests of the
/// calculations that read saved workouts use this.
pub fn split_retired_workout_fields(record_type: RecordType, value: &mut Value) -> Vec<(String, Value)> {
    let mut retired = Vec::new();
    if record_type == RecordType::WorkoutSession {
        if let Value::Object(fields) = value {
            for field in athleticstandard::model::RETIRED_WORKOUT_FIELDS {
                if let Some(found) = fields.remove(field) {
                    retired.push((field.to_string(), found));
                }
            }
        }
    }
    retired
}

pub fn store_retired_workout_fields(database: &std::path::Path, record_id: &str, retired: &[(String, Value)]) {
    if retired.is_empty() {
        return;
    }
    let connection = rusqlite::Connection::open(database).unwrap();
    connection.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    for (table, column) in [("record_revisions", "record_json"), ("workout_sessions", "data_json")] {
        for (field, value) in retired {
            connection
                .execute(
                    &format!(
                        "UPDATE {table} SET {column} = json_set({column}, '$.{field}', json(?2)) WHERE record_id = ?1"
                    ),
                    rusqlite::params![record_id, json::to_string(value)],
                )
                .unwrap();
        }
    }
}
