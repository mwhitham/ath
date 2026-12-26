//! The generated JSON Schema must match the published 3.2.0 files except for
//! the version list, the schema IDs, and the 3.3.0 additions that
//! `remove_3_3_0_additions` names (D370). The published 3.2.0 files must
//! match the 3.1.0 files except for those markers, because 3.2.0 changes no
//! record field (D337). The
//! 3.1.0 files must match the published 3.0.0 files except for those markers,
//! because 3.1.0 changes no record field (D334). The published 3.0.0 files
//! must match the published 2.1.3 files
//! except for those markers and the 3.0.0 additions that
//! `remove_3_0_0_additions` names. The published 2.1.3 files must match the
//! published 2.1.2 files except for those markers and the 2.1.3 coach author
//! (D255). The published 2.1.2 files must match the published 2.1.1 files except for
//! those markers and the optional 2.1.2 additions (D238, D239). The published
//! 2.1.1 files must still match the published 2.1.0 files except for their
//! version markers, because 2.1.1 changed no record field.

use athleticstandard::json::{self, Value};
use athleticstandard::model::{json_schema, package};

fn published(version: &str, name: &str) -> Value {
    let path = format!("{}/schema/{version}/{name}", env!("CARGO_MANIFEST_DIR"));
    json::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Drop `newer` from version lists and rewrite its schema IDs to `older`.
fn rewrite_versions(value: &mut Value, newer: &str, older: &str) {
    match value {
        Value::Array(items) => {
            let versions: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
            if versions.first() == Some(&"1.0.0") && versions.last() == Some(&newer) {
                items.pop();
            }
            items.iter_mut().for_each(|item| rewrite_versions(item, newer, older));
        }
        Value::Object(map) => {
            if let Some(Value::String(id)) = map.get_mut("$id") {
                *id = id.replace(&format!("/{newer}/"), &format!("/{older}/"));
            }
            map.values_mut().for_each(|item| rewrite_versions(item, newer, older));
        }
        _ => {}
    }
}

/// Remove exactly the optional fields and the enum value that 2.1.2 adds:
/// `session_effort`, `athlete_report.workout_session_id`, and the strength-set
/// `movement`, `load_basis`, and `implement_count`. Returns how many it removed.
fn remove_2_1_2_additions(value: &mut Value) -> usize {
    let mut removed = 0;
    match value {
        Value::Array(items) => {
            let report_types = items.iter().any(|item| item.as_str() == Some("sleep_quality"));
            if report_types {
                let before = items.len();
                items.retain(|item| item.as_str() != Some("session_effort"));
                removed += before - items.len();
            }
            for item in items.iter_mut() {
                removed += remove_2_1_2_additions(item);
            }
        }
        Value::Object(map) => {
            if let Some(Value::Object(properties)) = map.get_mut("properties") {
                let strength_set = ["reps", "weight", "weight_unit"].iter().all(|key| properties.contains_key(*key));
                if strength_set {
                    for key in ["movement", "load_basis", "implement_count"] {
                        removed += usize::from(properties.remove(key).is_some());
                    }
                }
                if properties.contains_key("report_type") && properties.contains_key("reported_via") {
                    removed += usize::from(properties.remove("workout_session_id").is_some());
                }
            }
            for item in map.values_mut() {
                removed += remove_2_1_2_additions(item);
            }
        }
        _ => {}
    }
    removed
}

/// Remove exactly the 2.1.3 addition: the coach option of every actor and
/// author union. Returns how many it removed.
fn remove_2_1_3_additions(value: &mut Value) -> usize {
    let mut removed = 0;
    match value {
        Value::Array(items) => {
            let before = items.len();
            items.retain(|item| item["properties"]["author_type"]["const"].as_str() != Some("coach"));
            removed += before - items.len();
            for item in items.iter_mut() {
                removed += remove_2_1_3_additions(item);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                removed += remove_2_1_3_additions(item);
            }
        }
        _ => {}
    }
    removed
}

/// The record types 3.0.0 adds (spec section 4).
const RECORD_TYPES_FROM_3_0_0: [&str; 5] =
    ["intensity_reference", "event", "approval", "calculation_result", "device_recording"];

/// Fields 3.0.0 adds to record types that existed before it (spec section 4).
const FIELDS_FROM_3_0_0: [&str; 28] = [
    "partial",
    "preferences",
    "sport",
    "machine",
    "machine_details",
    "environment",
    "original_file",
    "side",
    "onset",
    "onset_date",
    "problem_status",
    "training_impact",
    "first_report_id",
    "score_duration_s",
    "event_id",
    "power_w",
    "distance_m",
    "energy_kcal",
    "group_format",
    "round_count",
    "time_cap_s",
    "round_interval_s",
    "block_role",
    "reps_by_round",
    "planned_energy_kcal",
    "ends_by",
    "targets",
    "after",
];

/// Remove exactly the 3.0.0 additions: the record variants of the four new
/// record types and their names in the record-type lists, the fields 3.0.0
/// adds to earlier types, a planned block's `movement` and child `blocks`, and
/// the new report and score types. Returns how many it removed.
fn remove_3_0_0_additions(value: &mut Value) -> usize {
    let mut removed = 0;
    match value {
        Value::Array(items) => {
            let before = items.len();
            items.retain(|item| {
                let is_new_name = item.as_str().is_some_and(|name| RECORD_TYPES_FROM_3_0_0.contains(&name));
                let is_new_variant = item["properties"]["record_type"]["const"]
                    .as_str()
                    .is_some_and(|name| RECORD_TYPES_FROM_3_0_0.contains(&name));
                !(is_new_name || is_new_variant)
            });
            removed += before - items.len();
            for item in items.iter_mut() {
                removed += remove_3_0_0_additions(item);
            }
        }
        Value::Object(map) => {
            if let Some(Value::Object(properties)) = map.get_mut("properties") {
                let block = properties.contains_key("block_type");
                let before = properties.len();
                properties.retain(|name, _| {
                    !(FIELDS_FROM_3_0_0.contains(&name.as_str()) || (block && (name == "movement" || name == "blocks")))
                });
                removed += before - properties.len();
                for (property, list) in
                    [("report_type", &["injury", "illness"][..]), ("score_type", &["power", "distance", "energy"][..])]
                {
                    if let Some(Value::Array(values)) =
                        properties.get_mut(property).and_then(|schema| schema.get_mut("enum"))
                    {
                        let before = values.len();
                        values.retain(|item| !item.as_str().is_some_and(|text| list.contains(&text)));
                        removed += before - values.len();
                    }
                }
            }
            for item in map.values_mut() {
                removed += remove_3_0_0_additions(item);
            }
        }
        _ => {}
    }
    removed
}

/// Remove exactly the 3.3.0 additions: the `nutrition_target` record type and
/// its name in the record-type lists (D372), and the athlete profile's
/// `equipment`, `training_schedule`, and `nutrition` (D371). Returns how many
/// it removed.
fn remove_3_3_0_additions(value: &mut Value) -> usize {
    let mut removed = 0;
    match value {
        Value::Array(items) => {
            let before = items.len();
            items.retain(|item| {
                let is_new_name = item.as_str() == Some("nutrition_target");
                let is_new_variant = item["properties"]["record_type"]["const"].as_str() == Some("nutrition_target");
                !(is_new_name || is_new_variant)
            });
            removed += before - items.len();
            for item in items.iter_mut() {
                removed += remove_3_3_0_additions(item);
            }
        }
        Value::Object(map) => {
            if let Some(Value::Object(properties)) = map.get_mut("properties") {
                if properties.contains_key("display_units") && properties.contains_key("default_time_zone") {
                    for key in ["equipment", "training_schedule", "nutrition"] {
                        removed += usize::from(properties.remove(key).is_some());
                    }
                }
            }
            for item in map.values_mut() {
                removed += remove_3_3_0_additions(item);
            }
        }
        _ => {}
    }
    removed
}

fn first_difference(expected: &str, actual: &str, name: &str) {
    if expected != actual {
        let out = std::env::temp_dir().join(format!("generated-{name}"));
        std::fs::write(&out, actual).unwrap();
        let first = expected.lines().zip(actual.lines()).position(|(a, b)| a != b);
        panic!("{name} differs from the published schema at line {first:?}; wrote {}", out.display());
    }
}

/// Compare a generated document with the published 3.2.0 file, after
/// removing `additions` 3.3.0 additions.
fn compare(generated: Value, name: &str, additions: usize) {
    let mut generated = generated;
    rewrite_versions(&mut generated, package::ATHLETIC_STANDARD_VERSION, "3.2.0");
    assert_eq!(remove_3_3_0_additions(&mut generated), additions, "{name}: the 3.3.0 additions");
    first_difference(&json::to_pretty(&published("3.2.0", name)), &json::to_pretty(&generated), name);
}

#[test]
fn package_schema_matches_published_layout() {
    let id = format!(
        "https://athleticstandard.ai/schema/{}/athleticstandard.schema.json",
        package::ATHLETIC_STANDARD_VERSION
    );
    compare(
        json_schema::document(package::package_schema(), &id, "Athletic Standard portable package document"),
        "athleticstandard.schema.json",
        // The nutrition_target variants for current records and revisions, and
        // the profile's three new fields in each of those two places.
        2 + 2 * 3,
    );
}

#[test]
fn series_schema_matches_published_layout() {
    let id = format!(
        "https://athleticstandard.ai/schema/{}/measurement-series.schema.json",
        package::ATHLETIC_STANDARD_VERSION
    );
    compare(
        json_schema::document(
            package::measurement_series_file_schema(),
            &id,
            "Athletic Standard measurement-series file",
        ),
        "measurement-series.schema.json",
        0,
    );
}

#[test]
fn manifest_schema_matches_published_layout() {
    use athleticstandard::model::Shape;
    let id = format!(
        "https://athleticstandard.ai/schema/{}/export-manifest.schema.json",
        package::ATHLETIC_STANDARD_VERSION
    );
    compare(
        json_schema::document(package::ExportManifest::schema(), &id, "Athletic Standard export manifest"),
        "export-manifest.schema.json",
        // nutrition_target in the record-count type list.
        1,
    );
}

#[test]
fn the_published_3_0_0_files_match_2_1_3_except_versions_and_additions() {
    // In the package schema, each new record type has a variant for current
    // records and one for retained revisions (2 × 5). The rest are the new
    // fields and list values on earlier types, counted in every place their
    // shapes appear. In the series file, field_basis.machine on the sample
    // record and its revision. In the manifest, the five new names in the
    // record-count type list, and `partial` (D313).
    for (name, additions) in [
        ("athleticstandard.schema.json", 146),
        ("measurement-series.schema.json", 2),
        ("export-manifest.schema.json", 6),
    ] {
        let mut document = published("3.0.0", name);
        rewrite_versions(&mut document, "3.0.0", "2.1.3");
        assert_eq!(remove_3_0_0_additions(&mut document), additions, "{name}: the 3.0.0 additions");
        first_difference(&json::to_pretty(&published("2.1.3", name)), &json::to_pretty(&document), name);
    }
}

#[test]
fn the_published_2_1_3_files_match_2_1_2_except_versions_and_the_coach() {
    // Each record shape appears twice in the package schema, once for current
    // records and once for retained revisions. Each copy of the ten authored
    // types has a coach author, and each copy of the result link a coach
    // `created_by`. Each of the 23 revision shapes has a coach `changed_by`,
    // and the deletion shape a coach `deleted_by`. In the series file, the
    // sample revision's `changed_by` and the deletion's `deleted_by`.
    for (name, additions) in [
        ("athleticstandard.schema.json", 2 * (10 + 1) + 23 + 1),
        ("measurement-series.schema.json", 2),
        ("export-manifest.schema.json", 0),
    ] {
        let mut document = published("2.1.3", name);
        rewrite_versions(&mut document, "2.1.3", "2.1.2");
        assert_eq!(remove_2_1_3_additions(&mut document), additions, "{name}: the 2.1.3 additions");
        first_difference(&json::to_pretty(&published("2.1.2", name)), &json::to_pretty(&document), name);
    }
}

#[test]
fn the_published_2_1_2_files_match_2_1_1_except_versions_and_additions() {
    for (name, additions) in [
        ("athleticstandard.schema.json", 2 * (3 + 1 + 1)),
        ("measurement-series.schema.json", 0),
        ("export-manifest.schema.json", 0),
    ] {
        let mut document = published("2.1.2", name);
        rewrite_versions(&mut document, "2.1.2", "2.1.1");
        assert_eq!(remove_2_1_2_additions(&mut document), additions, "{name}: the 2.1.2 additions");
        first_difference(&json::to_pretty(&published("2.1.1", name)), &json::to_pretty(&document), name);
    }
}

#[test]
fn the_published_3_2_0_files_match_3_1_0_except_versions() {
    for name in ["athleticstandard.schema.json", "measurement-series.schema.json", "export-manifest.schema.json"] {
        let mut document = published("3.2.0", name);
        rewrite_versions(&mut document, "3.2.0", "3.1.0");
        first_difference(&json::to_pretty(&published("3.1.0", name)), &json::to_pretty(&document), name);
    }
}

#[test]
fn the_3_1_0_files_match_3_0_0_except_versions() {
    for name in ["athleticstandard.schema.json", "measurement-series.schema.json", "export-manifest.schema.json"] {
        let mut document = published("3.1.0", name);
        rewrite_versions(&mut document, "3.1.0", "3.0.0");
        first_difference(&json::to_pretty(&published("3.0.0", name)), &json::to_pretty(&document), name);
    }
}

#[test]
fn the_published_2_1_1_files_match_2_1_0_except_versions() {
    for name in ["athleticstandard.schema.json", "measurement-series.schema.json", "export-manifest.schema.json"] {
        let mut document = published("2.1.1", name);
        rewrite_versions(&mut document, "2.1.1", "2.1.0");
        first_difference(&json::to_pretty(&published("2.1.0", name)), &json::to_pretty(&document), name);
    }
}
