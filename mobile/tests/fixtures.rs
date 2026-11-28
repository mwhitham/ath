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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use athleticstandard_core::json::{self, Map, Value};
use athleticstandard_mobile::{validate, AthleticStandardError, PathSegment};

#[path = "../../tests/vector_rules/mod.rs"]
mod vector_rules;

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
}
