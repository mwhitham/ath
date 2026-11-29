//! The phone test bundle (D333).
//!
//! Every suite runs here through the binding's Rust functions, the same calls
//! the Swift and Kotlin bindings make. With `ATH_MOBILE_FIXTURES=<folder>` set,
//! each suite is also written there as JSON, for the Swift and Kotlin tests to
//! run through the installed packages. Inputs are synthetic.
//!
//! Each suite file holds its cases, the expected outcome of each, the cases
//! skipped with their documented reason, and the counts. A phone run must skip
//! exactly the listed cases and match every other one.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use athleticstandard_core::json::{self, Map, Value};
use athleticstandard_mobile::{validate, AthleticStandardError, PathSegment};

#[path = "../../tests/vector_rules/mod.rs"]
mod vector_rules;

#[path = "../../tests/calculation_support/mod.rs"]
mod calculation_support;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Write a suite when `ATH_MOBILE_FIXTURES` names a folder.
fn export(name: &str, suite: Value) {
    let Some(folder) = std::env::var_os("ATH_MOBILE_FIXTURES") else {
        return;
    };
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join(format!("{name}.json")), json::to_string(&suite)).unwrap();
}

/// An issue as the phone tests print it: `[path] code message`, the format
/// `tests/vector_rules` uses for the recorded vectors.
fn binding_issue_text(path: &[PathSegment], code: &str, message: &str) -> String {
    let path: Vec<String> = path
        .iter()
        .map(|segment| match segment {
            PathSegment::Field { name } => name.clone(),
            PathSegment::Position { index } => index.to_string(),
        })
        .collect();
    format!("[{}] {code} {message}", path.join("."))
}

/// What a phone compares: the issue texts, and the checked output when valid.
fn binding_outcome(schema: &str, input_text: &str) -> Result<(Vec<String>, Option<String>), String> {
    match validate(schema.to_string(), input_text.as_bytes().to_vec()) {
        Ok(output) => Ok((Vec::new(), Some(String::from_utf8(output).unwrap()))),
        Err(AthleticStandardError::Invalid { issues, .. }) => Ok((
            issues.iter().map(|issue| binding_issue_text(&issue.path, &issue.code, &issue.message)).collect(),
            None,
        )),
        Err(other) => Err(format!("{}: {}", other.code(), other.detail())),
    }
}

/// The skips the desktop harness documents, with their counts. A new skip
/// fails here and on every phone.
const MODEL_VECTOR_SKIPS: &[(&str, usize)] = &[
    ("a __proto__ key is kept and checked like any other key instead of being dropped", 51),
    ("a number too large for a double is refused when the JSON is read", 31),
    ("lone UTF-16 surrogates cannot be held in Rust text; the reader refuses them", 4),
    ("version 2.1.1 is accepted, so the version list in messages names it", 28),
];

#[test]
fn every_model_vector_runs_through_the_binding() {
    let folder = repository().join("tests/vectors/model");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    let mut cases = Vec::new();
    let mut skipped: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut run = 0usize;
    for file in &files {
        let document = json::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
        let schema = document["schema"].as_str().unwrap().to_string();
        for case in document["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap().to_string();
            let input_text = match case.get("input_text").and_then(Value::as_str) {
                Some(text) => text.to_string(),
                None => json::to_string(&case["input"]),
            };
            let mut item = Map::new();
            item.insert("schema".into(), Value::String(schema.clone()));
            item.insert("name".into(), Value::String(name.clone()));
            item.insert("input_text".into(), Value::String(input_text.clone()));
            if let Some(reason) = vector_rules::deliberate_difference(&schema, case) {
                *skipped.entry(reason).or_default() += 1;
                item.insert("skip".into(), Value::String(reason.to_string()));
                cases.push(Value::Object(item));
                continue;
            }
            let issues: Vec<String> =
                case["issues"].as_array().unwrap().iter().map(vector_rules::expected_issue_text).collect();
            let output = if case["valid"].as_bool() == Some(true) {
                Some(match case.get("output_text").and_then(Value::as_str) {
                    Some(text) => text.to_string(),
                    None => json::to_string(&case["output"]),
                })
            } else {
                None
            };
            run += 1;
            match binding_outcome(&schema, &input_text) {
                Ok((actual_issues, actual_output)) => {
                    if actual_issues != issues || actual_output != output {
                        failures.push(format!(
                            "{schema} / {name}: expected {issues:?} {output:?}, got {actual_issues:?} {actual_output:?}"
                        ));
                    }
                }
                Err(error) => failures.push(format!("{schema} / {name}: {error}")),
            }
            item.insert("issues".into(), Value::Array(issues.into_iter().map(Value::String).collect()));
            item.insert("output_text".into(), output.map(Value::String).unwrap_or(Value::Null));
            cases.push(Value::Object(item));
        }
    }
    let expected_skips: BTreeMap<&str, usize> = MODEL_VECTOR_SKIPS.iter().copied().collect();
    assert_eq!(skipped, expected_skips, "the documented skips changed");
    assert!(failures.is_empty(), "{} of {run} cases differ:\n{}", failures.len(), failures.join("\n"));
    assert_eq!(cases.len(), run + skipped.values().sum::<usize>());
    eprintln!("model vectors: {} files, {} cases, {run} run, {} skipped", files.len(), cases.len(), cases.len() - run);

    let mut counts = Map::new();
    counts.insert("files".into(), Value::from(files.len() as u64));
    counts.insert("cases".into(), Value::from(cases.len() as u64));
    counts.insert("run".into(), Value::from(run as u64));
    counts.insert("skipped".into(), Value::from((cases.len() - run) as u64));
    let mut suite = Map::new();
    suite.insert("suite".into(), Value::String("model-vectors".into()));
    suite.insert("counts".into(), Value::Object(counts));
    suite.insert("cases".into(), Value::Array(cases));
    export("model-vectors", Value::Object(suite));
}

/// Files the storage tests open. The 2.1.0 database is an approved synthetic
/// fixture (`tools/public-data-allowlist.json`); the phones open a copy to test
/// the migration rules.
#[test]
fn storage_files_are_exported() {
    let outdated = repository().join("tests/fixtures/version-2-1-0/athlete.ath.sqlite");
    assert!(outdated.exists(), "the 2.1.0 database fixture is present");
    if let Some(folder) = std::env::var_os("ATH_MOBILE_FIXTURES") {
        let folder = Path::new(&folder);
        std::fs::create_dir_all(folder).unwrap();
        std::fs::copy(&outdated, folder.join("outdated-2-1-0.ath.sqlite")).unwrap();
    }
    // The version every phone build must report, and the SQL schema step a
    // migrated file reaches.
    let mut library = Map::new();
    library.insert("version".into(), Value::String(athleticstandard_mobile::library_version()));
    library.insert("sql_schema_version".into(), Value::from(u64::from(athleticstandard::store::SQL_SCHEMA_VERSION)));
    export("library", Value::Object(library));
}

/// A request as the phone tests read it: full record IDs and the binding's
/// names, with the desktop outcome.
fn phone_request(
    lab: &mut calculation_support::Lab,
    request: &serde_json::Value,
) -> (Value, Result<String, (String, String)>) {
    use athleticstandard::calculate;
    let working = lab.directory.join("empty-work");
    std::fs::create_dir_all(&working).unwrap();
    let desktop = |result: athleticstandard::Result<String>| {
        result.map_err(|error| (error.code().to_string(), error.to_string()))
    };
    if let Some(short) = request.get("calculate") {
        let options = lab.options(short);
        let outcome = desktop(calculate::calculate_range(&lab.store, &options).map(|receipt| json::encode(&receipt)));
        let text = |value: &Option<String>| value.clone().map(Value::String).unwrap_or(Value::Null);
        let mut fields = Map::new();
        fields.insert("operation".into(), Value::String(options.operation.as_str().into()));
        fields.insert("quantity".into(), Value::String(options.quantity.clone()));
        fields.insert("record_kind".into(), Value::String(options.record_kind.as_str().into()));
        fields.insert("group".into(), Value::String(options.group.as_str().into()));
        fields.insert("from".into(), text(&options.from));
        fields.insert("to".into(), text(&options.to));
        fields.insert("time_zone".into(), text(&options.time_zone));
        fields.insert("source_id".into(), text(&options.source_id));
        fields.insert("compare_source_id".into(), text(&options.compare_source_id));
        fields.insert("other_quantity".into(), text(&options.other_quantity));
        fields.insert("workout_session_id".into(), text(&options.workout_session_id));
        fields.insert(
            "provider_period_type".into(),
            options.provider_period_type.map(|kind| Value::String(kind.as_str().into())).unwrap_or(Value::Null),
        );
        let mut out = Map::new();
        out.insert("kind".into(), Value::String("calculate".into()));
        out.insert("request".into(), Value::Object(fields));
        return (Value::Object(out), outcome);
    }
    let target = request.get("target").and_then(|value| value.as_str()).map(|short| lab.id(short));
    let parameters: BTreeMap<String, String> = request
        .get("set")
        .and_then(|value| value.as_object())
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.clone(), value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string())))
        .collect();
    let mut skill = Map::new();
    let outcome = if let Some(name) = request.get("apply").and_then(|value| value.as_str()) {
        skill.insert("shipped".into(), Value::String(name.into()));
        desktop(
            calculate::apply_with(&lab.store, name, target.as_deref(), &parameters, &working)
                .map(|result| json::encode(&result)),
        )
    } else {
        let text = request["apply_text"].as_str().unwrap();
        skill.insert("text".into(), Value::String(text.into()));
        desktop(
            calculate::apply_text_with(&lab.store, text, target.as_deref(), &parameters)
                .map(|result| json::encode(&result)),
        )
    };
    let mut out = Map::new();
    out.insert("kind".into(), Value::String("apply".into()));
    out.insert("record_id".into(), target.map(Value::String).unwrap_or(Value::Null));
    out.insert("skill".into(), Value::Object(skill));
    out.insert(
        "parameters".into(),
        Value::Object(parameters.into_iter().map(|(key, value)| (key, Value::String(value))).collect()),
    );
    (Value::Object(out), outcome)
}

/// What a memory snapshot answers for a calculation that reads device
/// recordings or intensity references, which it does not hold (D326). The
/// phones must get exactly this refusal from the snapshot.
fn memory_refusal(request: &Value) -> Option<(String, String)> {
    use athleticstandard_core::calculate::{CalculationFile, OneRecordCalculation};
    if request["kind"].as_str() != Some("apply") {
        return None;
    }
    let text = match request["skill"].get("shipped").and_then(Value::as_str) {
        Some(name) => athleticstandard_core::assets::resolve_shipped_calculation(name).ok()?.to_string(),
        None => request["skill"]["text"].as_str()?.to_string(),
    };
    let parsed = CalculationFile::parse(&text).ok()?;
    if !parsed.calculation.reads_recordings() {
        return None;
    }
    let operation = match &parsed.calculation {
        OneRecordCalculation::Thresholds { operations, .. } => request["parameters"]
            .get("operation")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| operations.first().cloned())
            .unwrap_or_default(),
        other => other.operation().to_string(),
    };
    Some((
        "refused".into(),
        format!(
            "{operation} reads device recordings and intensity references, which a record snapshot does not hold; run it on a database"
        ),
    ))
}

/// Run a phone request through a binding entry point.
/// A request without parameters on one record runs through `apply`; any
/// other runs through `apply_with`.
fn calculation_outcome(
    request: &Value,
    apply: impl Fn(String, athleticstandard_mobile::CalculationSkill) -> Result<Vec<u8>, AthleticStandardError>,
    apply_with: impl Fn(
        Option<String>,
        athleticstandard_mobile::CalculationSkill,
        HashMap<String, String>,
    ) -> Result<Vec<u8>, AthleticStandardError>,
    calculate: impl Fn(athleticstandard_mobile::RangeRequest) -> Result<Vec<u8>, AthleticStandardError>,
) -> Result<String, (String, String)> {
    use athleticstandard_mobile::{CalculationSkill, RangeGroup, RangeOperation, RangeRecordKind, RangeRequest};
    let result = if request["kind"].as_str() == Some("apply") {
        let skill = match request["skill"].get("shipped").and_then(Value::as_str) {
            Some(name) => CalculationSkill::Shipped { name: name.into() },
            None => CalculationSkill::Text { text: request["skill"]["text"].as_str().unwrap().into() },
        };
        let record_id = request["record_id"].as_str().map(str::to_string);
        let parameters: HashMap<String, String> = request["parameters"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_string()))
            .collect();
        match record_id {
            Some(record_id) if parameters.is_empty() => apply(record_id, skill),
            record_id => apply_with(record_id, skill, parameters),
        }
    } else {
        let fields = &request["request"];
        let text = |key: &str| fields[key].as_str().map(str::to_string);
        let operation = match fields["operation"].as_str().unwrap() {
            "summary" => RangeOperation::Summary,
            "baseline" => RangeOperation::Baseline,
            "trend" => RangeOperation::Trend,
            "coverage" => RangeOperation::Coverage,
            "compare-sources" => RangeOperation::CompareSources,
            "correlation" => RangeOperation::Correlation,
            "workout-drift" => RangeOperation::WorkoutDrift,
            _ => RangeOperation::ProviderPeriodSummary,
        };
        let record_kind = match fields["record_kind"].as_str().unwrap() {
            "measurement" => RangeRecordKind::Measurement,
            "provider-score" => RangeRecordKind::ProviderScore,
            "provider-summary" => RangeRecordKind::ProviderSummary,
            _ => RangeRecordKind::SessionSummary,
        };
        let group = match fields["group"].as_str().unwrap() {
            "none" => RangeGroup::Ungrouped,
            "day" => RangeGroup::Day,
            "week" => RangeGroup::Week,
            _ => RangeGroup::Month,
        };
        calculate(RangeRequest {
            operation,
            quantity: text("quantity").unwrap(),
            record_kind,
            group,
            from: text("from"),
            to: text("to"),
            time_zone: text("time_zone"),
            source_id: text("source_id"),
            compare_source_id: text("compare_source_id"),
            other_quantity: text("other_quantity"),
            workout_session_id: text("workout_session_id"),
            provider_period_type: text("provider_period_type"),
        })
    };
    result
        .map(|bytes| String::from_utf8(bytes).unwrap())
        .map_err(|error| (error.code().to_string(), error.detail().to_string()))
}

/// `{"output": <json text>}` or `{"error": {"code", "detail"}}`.
fn expected_outcome(outcome: Result<String, (String, String)>) -> Value {
    let mut expected = Map::new();
    match outcome {
        Ok(output) => {
            expected.insert("output".into(), Value::String(output));
        }
        Err((code, detail)) => {
            let mut error = Map::new();
            error.insert("code".into(), Value::String(code));
            error.insert("detail".into(), Value::String(detail));
            expected.insert("error".into(), Value::Object(error));
        }
    }
    Value::Object(expected)
}

/// Every worked calculation example and every reader case, through the
/// binding's memory snapshot and its database, compared with the desktop. A
/// request whose snapshot answer is the documented refusal carries it as
/// `expected_memory`.
#[test]
fn every_calculation_case_runs_through_the_binding() {
    use athleticstandard_mobile::{Database, OpenDatabaseOptions, RecordSnapshotBuilder};
    let mut groups: Vec<(String, Vec<serde_json::Value>, Vec<serde_json::Value>)> = Vec::new();
    let skills = repository().join("skills");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&skills).unwrap().map(|entry| entry.unwrap().path()).collect();
    dirs.sort();
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join("SKILL.md")) else { continue };
        let skill = dir.file_name().unwrap().to_string_lossy().to_string();
        let marker = "```json ath-example\n";
        let mut rest = text.as_str();
        let mut index = 0;
        while let Some(start) = rest.find(marker) {
            let body = &rest[start + marker.len()..];
            let end = body.find("\n```").unwrap();
            let example: serde_json::Value = serde_json::from_str(&body[..end]).unwrap();
            let request = if example.get("set").is_some() || example.get("apply").is_some() {
                serde_json::json!({ "apply": skill, "target": example.get("apply"), "set": example.get("set") })
            } else {
                serde_json::json!({ "calculate": example["calculate"] })
            };
            groups.push((
                format!("{skill} example {index}"),
                example["records"].as_array().unwrap().clone(),
                vec![request],
            ));
            rest = &body[end..];
            index += 1;
        }
    }
    let examples = groups.len();
    assert!(examples >= 32, "found {examples} worked examples");
    for case in calculation_support::cases::all() {
        groups.push((case.name.to_string(), case.records, case.requests));
    }
    let export_folder = std::env::var_os("ATH_MOBILE_FIXTURES").map(PathBuf::from);
    if let Some(folder) = &export_folder {
        std::fs::create_dir_all(folder.join("calculations")).unwrap();
    }
    let mut suite_cases = Vec::new();
    let mut failures = Vec::new();
    let mut requests_run = 0;
    let mut memory_refusals = 0;
    for (number, (name, records, requests)) in groups.into_iter().enumerate() {
        let mut lab = calculation_support::Lab::new();
        lab.write(&records);
        let current = lab.current_records();
        let database_file = lab.directory.join(format!("case-{number}.ath.sqlite"));
        lab.save_copy(&database_file);
        let builder = RecordSnapshotBuilder::new();
        // Two batches, as an app supplies large data in parts. The phones get
        // the exact JSON text, so numbers are not written again.
        let items = current.as_array().unwrap();
        let half = items.len() / 2;
        let batches = [
            json::to_string(&Value::Array(items[..half].to_vec())),
            json::to_string(&Value::Array(items[half..].to_vec())),
        ];
        for batch in &batches {
            builder.add_records(batch.clone().into_bytes()).unwrap();
        }
        let snapshot = builder.finish().unwrap();
        let database = Database::open(
            database_file.display().to_string(),
            OpenDatabaseOptions { read_only: true, allow_outdated_schema: false, expected_database_id: None },
        )
        .unwrap();
        let mut phone_requests = Vec::new();
        for request in &requests {
            requests_run += 1;
            let (phone, desktop) = phone_request(&mut lab, request);
            let memory = calculation_outcome(
                &phone,
                |id, skill| snapshot.apply(id, skill),
                |id, skill, parameters| snapshot.apply_with(id, skill, parameters),
                |range| snapshot.calculate(range),
            );
            let file = calculation_outcome(
                &phone,
                |id, skill| database.apply(id, skill),
                |id, skill, parameters| database.apply_with(id, skill, parameters),
                |range| database.calculate(range),
            );
            // The snapshot gives the desktop outcome, or, for a calculation
            // that reads recordings, exactly the documented refusal.
            let refusal = memory_refusal(&phone);
            let expected_memory = match &memory {
                outcome if *outcome == desktop => None,
                Err(error) if refusal.as_ref() == Some(error) => refusal.clone(),
                _ => {
                    failures.push(format!("{name} / {request}:\n  desktop {desktop:?}\n  memory  {memory:?}"));
                    None
                }
            };
            if file != desktop {
                failures.push(format!("{name} / {request}:\n  desktop {desktop:?}\n  file    {file:?}"));
            }
            let mut item = match phone {
                Value::Object(map) => map,
                _ => unreachable!(),
            };
            item.insert("expected".into(), expected_outcome(desktop));
            if let Some(refusal) = expected_memory {
                memory_refusals += 1;
                item.insert("expected_memory".into(), expected_outcome(Err(refusal)));
            }
            phone_requests.push(Value::Object(item));
        }
        database.close().unwrap();
        let database_name = format!("calculations/case-{number}.ath.sqlite");
        if let Some(folder) = &export_folder {
            std::fs::copy(&database_file, folder.join(&database_name)).unwrap();
        }
        let mut case = Map::new();
        case.insert("name".into(), Value::String(name));
        case.insert("record_count".into(), Value::from(items.len() as u64));
        case.insert("record_batches".into(), Value::Array(batches.iter().cloned().map(Value::String).collect()));
        case.insert("database".into(), Value::String(database_name));
        case.insert("requests".into(), Value::Array(phone_requests));
        suite_cases.push(Value::Object(case));
    }
    assert!(failures.is_empty(), "{} requests differ:\n{}", failures.len(), failures.join("\n"));
    eprintln!(
        "calculations: {} cases ({examples} worked examples), {requests_run} requests, {memory_refusals} need a database",
        suite_cases.len()
    );
    let mut counts = Map::new();
    counts.insert("cases".into(), Value::from(suite_cases.len() as u64));
    counts.insert("worked_examples".into(), Value::from(examples as u64));
    counts.insert("requests".into(), Value::from(requests_run as u64));
    counts.insert("memory_refusals".into(), Value::from(memory_refusals as u64));
    let mut suite = Map::new();
    suite.insert("suite".into(), Value::String("calculations".into()));
    suite.insert("counts".into(), Value::Object(counts));
    suite.insert("cases".into(), Value::Array(suite_cases));
    export("calculations", Value::Object(suite));
}

/// Every `ath-record-example` block in a coaching skill: each record's data
/// checked against its record type's published data shape, and its
/// extensions against `RecordExtensions`. Written in the model-vector format,
/// so the phones run it with the same code.
#[test]
fn every_coaching_record_example_runs_through_the_binding() {
    use athleticstandard_core::model::RecordType;
    let skills = repository().join("skills");
    let mut files = Vec::new();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&skills).unwrap().map(|entry| entry.unwrap().path()).collect();
    dirs.sort();
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join("SKILL.md")) else { continue };
        if !text.contains("kind: coaching") {
            continue;
        }
        files.push(dir.join("SKILL.md"));
        if let Ok(entries) = std::fs::read_dir(dir.join("references")) {
            let mut references: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).collect();
            references.sort();
            files.extend(references.into_iter().filter(|file| file.extension().is_some_and(|ext| ext == "md")));
        }
    }
    let mut cases = Vec::new();
    let mut blocks = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let shown = file.strip_prefix(&skills).unwrap().display().to_string();
        let marker = "```json ath-record-example\n";
        let mut rest = text.as_str();
        while let Some(start) = rest.find(marker) {
            let body = &rest[start + marker.len()..];
            let end = body.find("\n```").unwrap();
            let items = json::parse(&body[..end]).unwrap();
            for (position, item) in items.as_array().unwrap().iter().enumerate() {
                let kind = RecordType::parse(item["record_type"].as_str().unwrap()).unwrap();
                let pascal: String =
                    kind.as_str().split('_').map(|part| part[..1].to_uppercase() + &part[1..]).collect();
                let mut checks = vec![(format!("{pascal}Data"), item["data"].clone())];
                if let Some(extensions) = item.get("extensions") {
                    checks.push(("RecordExtensions".to_string(), extensions.clone()));
                }
                for (schema, value) in checks {
                    let input_text = json::to_string(&value);
                    let output = validate(schema.clone(), input_text.clone().into_bytes())
                        .unwrap_or_else(|error| panic!("{shown} block {blocks} item {position}: {error:?}"));
                    let mut case = Map::new();
                    case.insert("schema".into(), Value::String(schema));
                    case.insert("name".into(), Value::String(format!("{shown} block {blocks} item {position}")));
                    case.insert("input_text".into(), Value::String(input_text));
                    case.insert("issues".into(), Value::Array(Vec::new()));
                    case.insert("output_text".into(), Value::String(String::from_utf8(output).unwrap()));
                    cases.push(Value::Object(case));
                }
            }
            blocks += 1;
            rest = &body[end..];
        }
    }
    assert!(blocks >= 20, "found {blocks} coaching record-example blocks");
    eprintln!("coaching records: {blocks} blocks, {} checks", cases.len());
    let mut counts = Map::new();
    counts.insert("blocks".into(), Value::from(blocks as u64));
    counts.insert("cases".into(), Value::from(cases.len() as u64));
    counts.insert("run".into(), Value::from(cases.len() as u64));
    counts.insert("skipped".into(), Value::from(0u64));
    let mut suite = Map::new();
    suite.insert("suite".into(), Value::String("coaching-records".into()));
    suite.insert("counts".into(), Value::Object(counts));
    suite.insert("cases".into(), Value::Array(cases));
    export("coaching-records", Value::Object(suite));
}
