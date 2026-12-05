//! The SQLite reader and a memory snapshot give the same calculations (D326).
//!
//! Every worked example in the shipped skills and every case in
//! `calculation_support::cases` runs twice: on the database through the
//! desktop entry points, and on a memory snapshot of the same records through
//! the core. The complete outputs must match byte for byte, and failures must
//! have the same code and message.
//!
//! A memory snapshot does not hold device recordings yet. A calculation that
//! reads recordings or intensity references must get exactly the refusal
//! that says to run it on a database (D326); those runs are counted apart.

mod calculation_support;

use std::collections::BTreeMap;

use athleticstandard::calculate::{self, CalculationFile, OneRecordCalculation, SnapshotBuilder};
use athleticstandard::json;
use athleticstandard_core::assets::resolve_shipped_calculation;
use calculation_support::{cases, Lab};

/// `ok <json>` or `error <code> <message>`.
fn outcome<T: serde::Serialize>(result: Result<T, (String, String)>) -> String {
    match result {
        Ok(value) => format!("ok {}", json::encode(&value)),
        Err((code, message)) => format!("error {code} {message}"),
    }
}

fn desktop<T>(result: athleticstandard::Result<T>) -> Result<T, (String, String)> {
    result.map_err(|error| (error.code().to_string(), error.to_string()))
}

fn core<T>(result: athleticstandard_core::Result<T>) -> Result<T, (String, String)> {
    result.map_err(|error| (error.code().to_string(), error.to_string()))
}

/// The two outcomes of one request.
struct Outcomes {
    sqlite: String,
    memory: String,
    /// The memory snapshot's refusal, when the calculation reads recordings.
    refusal: Option<String>,
}

impl Outcomes {
    /// `None` when the readers agree, `Some(true)` for the documented
    /// refusal, and `Some(false)` for a difference.
    fn refused(&self) -> Option<bool> {
        if self.sqlite == self.memory {
            return None;
        }
        Some(self.refusal.as_deref() == Some(self.memory.as_str()))
    }
}

/// What the memory snapshot answers when a calculation reads recordings.
fn refusal_for(text: &str, parameters: &BTreeMap<String, String>) -> Option<String> {
    let parsed = CalculationFile::parse(text).ok()?;
    if !parsed.calculation.reads_recordings() {
        return None;
    }
    let operation = match &parsed.calculation {
        OneRecordCalculation::Thresholds { operations, .. } => {
            parameters.get("operation").cloned().or_else(|| operations.first().cloned()).unwrap_or_default()
        }
        other => other.operation().to_string(),
    };
    Some(format!(
        "error refused {operation} reads device recordings and intensity references, which a record snapshot does not hold; run it on a database"
    ))
}

/// Run one request through both readers and return both outcomes.
fn both(lab: &mut Lab, snapshot: &calculate::RecordSnapshot, request: &serde_json::Value) -> Outcomes {
    let working = lab.directory.join("empty-work");
    std::fs::create_dir_all(&working).unwrap();
    if let Some(request) = request.get("calculate") {
        let options = lab.options(request);
        let sqlite = outcome(desktop(calculate::calculate_range(&lab.store, &options)));
        let memory = outcome(core(athleticstandard_core::calculate::calculate_range(snapshot, &options)));
        return Outcomes { sqlite, memory, refusal: None };
    }
    let target = request.get("target").and_then(|value| value.as_str()).map(|short| lab.id(short));
    let parameters: BTreeMap<String, String> = request
        .get("set")
        .and_then(|value| value.as_object())
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.clone(), value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string())))
        .collect();
    let (sqlite, text) = match request.get("apply").and_then(|value| value.as_str()) {
        Some(name) => (
            outcome(desktop(calculate::apply_with(&lab.store, name, target.as_deref(), &parameters, &working))),
            resolve_shipped_calculation(name),
        ),
        None => {
            let text = request["apply_text"].as_str().unwrap();
            (outcome(desktop(calculate::apply_text_with(&lab.store, text, target.as_deref(), &parameters))), Ok(text))
        }
    };
    let refusal = text.as_ref().ok().and_then(|text| refusal_for(text, &parameters));
    let memory = outcome(core(text.and_then(|text| {
        athleticstandard_core::calculate::apply_with(snapshot, text, target.as_deref(), &parameters)
    })));
    Outcomes { sqlite, memory, refusal }
}

fn snapshot_of(lab: &Lab) -> calculate::RecordSnapshot {
    let mut builder = SnapshotBuilder::new();
    builder.add_batch(&lab.current_records()).unwrap();
    builder.finish()
}

/// The fenced `json ath-example` blocks of every shipped skill.
fn worked_examples() -> Vec<(String, serde_json::Value)> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("skills");
    let mut dirs: Vec<_> = std::fs::read_dir(root).unwrap().map(|entry| entry.unwrap().path()).collect();
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join("SKILL.md")) else {
            continue;
        };
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let marker = "```json ath-example\n";
        let mut rest = text.as_str();
        while let Some(start) = rest.find(marker) {
            let body = &rest[start + marker.len()..];
            let end = body.find("\n```").unwrap();
            out.push((name.clone(), serde_json::from_str(&body[..end]).unwrap()));
            rest = &body[end..];
        }
    }
    out
}

#[test]
fn every_worked_example_agrees_on_both_readers() {
    let examples = worked_examples();
    assert!(examples.len() >= 32, "found {} worked examples", examples.len());
    let mut differences = Vec::new();
    let mut refused = 0;
    for (skill, example) in &examples {
        let mut lab = Lab::new();
        lab.write(example["records"].as_array().unwrap());
        let snapshot = snapshot_of(&lab);
        let request = if example.get("set").is_some() || example.get("apply").is_some() {
            serde_json::json!({ "apply": skill, "target": example.get("apply"), "set": example.get("set") })
        } else {
            serde_json::json!({ "calculate": example["calculate"] })
        };
        let outcomes = both(&mut lab, &snapshot, &request);
        match outcomes.refused() {
            None => {}
            Some(true) => refused += 1,
            Some(false) => {
                differences.push(format!("{skill}:\n  sqlite {}\n  memory {}", outcomes.sqlite, outcomes.memory))
            }
        }
    }
    assert!(differences.is_empty(), "{} examples differ:\n{}", differences.len(), differences.join("\n"));
    eprintln!("worked examples: {} agree, {refused} need a database", examples.len() - refused);
    assert!(examples.len() - refused >= 30, "{} examples agree", examples.len() - refused);
}

#[test]
fn every_reader_case_agrees_on_both_readers() {
    let mut differences = Vec::new();
    let mut ran = 0;
    let mut refused = 0;
    for case in cases::all() {
        let mut lab = Lab::new();
        lab.write(&case.records);
        let snapshot = snapshot_of(&lab);
        for request in &case.requests {
            ran += 1;
            let outcomes = both(&mut lab, &snapshot, request);
            if std::env::var_os("ATH_SHOW_OUTCOMES").is_some() {
                eprintln!("{} | {}", case.name, outcomes.sqlite.chars().take(150).collect::<String>());
            }
            match outcomes.refused() {
                None => {}
                Some(true) => refused += 1,
                Some(false) => differences.push(format!(
                    "{} / {request}:\n  sqlite {}\n  memory {}",
                    case.name, outcomes.sqlite, outcomes.memory
                )),
            }
        }
    }
    assert!(differences.is_empty(), "{} of {ran} requests differ:\n{}", differences.len(), differences.join("\n"));
    eprintln!("reader cases: {} agree, {refused} need a database", ran - refused);
    assert!(ran - refused >= 60, "{} requests agree", ran - refused);
}

#[test]
fn a_refused_batch_leaves_the_builder_as_it_was() {
    let mut lab = Lab::new();
    lab.write(&[serde_json::json!({ "id": "p1", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-01T06:00:00.000Z", "value": 50 })]);
    let records = lab.current_records();
    let mut builder = SnapshotBuilder::new();
    assert_eq!(builder.add_batch(&records).unwrap(), 2);
    // The same records again: a duplicate ID refuses the whole batch.
    let error = builder.add_batch(&records).unwrap_err();
    assert_eq!(error.code(), "refused");
    assert!(error.to_string().contains("is already in this snapshot"), "{error}");
    assert_eq!(builder.len(), 2);
    // An invalid record names its place in the batch.
    let mut invalid = records
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["record_type"].as_str() == Some("point_measurement"))
        .unwrap()
        .clone();
    invalid["record_id"] = json::Value::from("01890f3e-e7d3-7cc0-88c8-0000000fffff");
    invalid["data"].as_object_mut().unwrap().remove("source_id");
    let error = builder.add_batch(&json::Value::Array(vec![invalid])).unwrap_err();
    let athleticstandard_core::Error::Invalid(validation) = error else { panic!("expected an invalid record") };
    assert_eq!(validation.issues[0].path_text(), "0.data.source_id");
    assert_eq!(builder.len(), 2);
    assert_eq!(builder.add_batch(&json::Value::from("not an array")).unwrap_err().code(), "error");
}

#[test]
fn a_record_whose_source_was_not_supplied_is_not_an_input() {
    // A database always holds a measurement's source. A memory snapshot holds
    // what the app supplied, and an input whose source is missing is left
    // out, as the SQL join leaves it out.
    let mut lab = Lab::new();
    lab.write(&[
        serde_json::json!({ "id": "p1", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-01T06:00:00.000Z", "value": 50 }),
        serde_json::json!({ "id": "p2", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-02T06:00:00.000Z", "value": 52, "source": "b" }),
    ]);
    let source_b = lab.source_id("b");
    let records: Vec<json::Value> = lab
        .current_records()
        .as_array()
        .unwrap()
        .iter()
        .filter(|record| record["record_id"].as_str() != Some(source_b.as_str()))
        .cloned()
        .collect();
    let mut builder = SnapshotBuilder::new();
    builder.add_batch(&json::Value::Array(records)).unwrap();
    let snapshot = builder.finish();
    let options = lab.options(&serde_json::json!({ "operation": "summary", "quantity": "hrv_rmssd" }));
    let receipt = athleticstandard_core::calculate::calculate_range(&snapshot, &options).unwrap();
    assert_eq!(receipt.input.record_count, 1);
    assert_eq!(receipt.sources, vec![lab.source_id("a")]);
}

/// 100,000 inputs are accepted and 100,001 are refused, on both readers.
#[test]
fn the_input_limit_holds_at_the_boundary_and_one_beyond() {
    use athleticstandard::model::{CurrentRecord, RecordActor};
    use athleticstandard::store::{Changes, CreateOptions, NewRecord, Store};
    let folder = athleticstandard::files::make_temporary_directory("ath-limit-").unwrap();
    let mut store = Store::create(folder.join("limit.ath.sqlite"), CreateOptions::default()).unwrap();
    let source_id = "01890f3e-e7d3-7cc0-88c8-0000000000a0";
    let record = |id: &str, record_type: &str, data: String| {
        format!(
            r#"{{"record_id":"{id}","record_type":"{record_type}","created_at":"2026-01-01T00:00:00.000Z","current_revision":1,"is_deleted":false,"data":{data}}}"#
        )
    };
    let mut texts = vec![record(
        source_id,
        "source",
        r#"{"source_type":"wearable","data_writer":"Band","data_route":"test"}"#.to_string(),
    )];
    for index in 0..=athleticstandard::calculate::MAX_RUNTIME_INPUTS {
        let at = athleticstandard::model::time::format_utc_millis(1_790_000_000_000 + index as i64 * 1000);
        texts.push(record(
            &format!("01890f3e-e7d3-7cc0-88c8-{:012x}", 0x1000 + index),
            "measurement_sample",
            format!(
                r#"{{"source_id":"{source_id}","received_at":"{at}","received_at_basis":"import_time","quantity":"heart_rate","recorded_at":"{at}","input_timestamp":{{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"}},"value":{{"standard_value":{},"standard_unit":"bpm","input_value_missing_reason":"not_provided_by_source","input_unit_missing_reason":"not_provided_by_source"}}}}"#,
                60 + index % 30
            ),
        ));
    }
    let actor: RecordActor = serde_json::from_str(r#"{"author_type":"athlete"}"#).unwrap();
    let records: Vec<CurrentRecord> =
        texts.iter().map(|text| CurrentRecord::from_value(&json::parse(text).unwrap()).unwrap()).collect();
    let creates = records
        .iter()
        .map(|record| NewRecord {
            record_id: Some(record.record_id.clone()),
            created_at: Some(record.created_at.clone()),
            ..NewRecord::new(record.data.clone(), actor.clone())
        })
        .collect();
    store.apply(Changes { creates, ..Changes::default() }).unwrap();
    let mut builder = SnapshotBuilder::new();
    builder.add_batch(&json::Value::Array(records.iter().map(|record| record.to_value()).collect())).unwrap();
    let snapshot = builder.finish();

    let last = athleticstandard::model::time::format_utc_millis(
        1_790_000_000_000 + (athleticstandard::calculate::MAX_RUNTIME_INPUTS as i64 - 1) * 1000,
    );
    let mut at_limit = athleticstandard::calculate::CalculateOptions::new(calculate::Operation::Summary, "heart_rate");
    at_limit.to = Some(last);
    let beyond = athleticstandard::calculate::CalculateOptions::new(calculate::Operation::Summary, "heart_rate");
    for (options, expected) in
        [(&at_limit, None), (&beyond, Some("Calculation matched more than 100000 records. Narrow --from and --to."))]
    {
        let sqlite = outcome(desktop(calculate::calculate_range(&store, options)));
        let memory = outcome(core(athleticstandard_core::calculate::calculate_range(&snapshot, options)));
        assert_eq!(sqlite, memory);
        match expected {
            Some(message) => assert_eq!(sqlite, format!("error refused {message}")),
            None => assert!(
                sqlite.contains(r#""record_count":100000,"#) && sqlite.contains(r#""references_truncated":true"#),
                "{}",
                &sqlite[..300]
            ),
        }
    }
    drop(store);
    std::fs::remove_dir_all(folder).unwrap();
}
