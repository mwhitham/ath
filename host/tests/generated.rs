//! The host API description, generated from the operation table and the body shapes
//! (D266). `cargo test --test generated` runs this check with the library's
//! generated-file checks, and `ATH_WRITE_GENERATED=1 cargo test --test generated`
//! rewrites the committed copies: `schema/<version>/host-api.json`, and
//! `docs/api/host-api.json`, the copy the docs site builds its API pages from
//! (D365), because the site reads only files inside `docs/`. The docs copy has the
//! record schemas copied in, because the site follows only references inside one
//! file. The published description keeps pointing at the published schemas.

use std::fs;
use std::path::PathBuf;

use ath_host::description::{bundled, generate, generate_bundled, generated_path, record_schemas};
use serde_json::Value;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().expect("the repository folder").to_path_buf()
}

/// The docs site's copy of the API description.
const DOCS_COPY: &str = "docs/api/host-api.json";

/// Compare one generated file with its committed copy, or write it.
fn check_text(relative: &str, expected: &str) {
    let path = repository().join(relative);
    if std::env::var("ATH_WRITE_GENERATED").as_deref() == Ok("1") {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, expected).unwrap();
        return;
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    if committed != expected {
        let first = committed.lines().zip(expected.lines()).position(|(a, b)| a != b);
        panic!(
            "{relative} does not match its generator (first differing line {first:?}). \
             Run `ATH_WRITE_GENERATED=1 cargo test --test generated` and commit the result."
        );
    }
}

#[test]
fn the_api_description_matches_the_operations() {
    check_text(&generated_path(), &generate());
}

#[test]
fn the_docs_site_copy_matches_the_bundled_description() {
    check_text(DOCS_COPY, &generate_bundled());
}

/// Every `$ref` text in `value`, with where it is.
fn references(value: &Value, at: String, out: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                match (key.as_str(), child) {
                    ("$ref", Value::String(reference)) => out.push((at.clone(), reference.clone())),
                    _ => references(child, format!("{at}/{key}"), out),
                }
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                references(item, format!("{at}/{index}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn the_docs_site_copy_points_only_inside_itself() {
    let document = bundled();
    let mut found = Vec::new();
    references(&document, String::new(), &mut found);
    let mut problems = Vec::new();
    for (at, reference) in &found {
        if !reference.starts_with("#/") {
            problems.push(format!("{at}: {reference} does not start with #/"));
        } else if document.pointer(&reference[1..]).is_none() {
            problems.push(format!("{at}: {reference} points at nothing"));
        }
    }
    assert!(problems.is_empty(), "the docs copy has references it cannot follow:\n{}", problems.join("\n"));
    // The record schemas are copied in, not pointed at.
    let schemas = &document["components"]["schemas"];
    for name in ["CurrentRecord", "RecordRevision"] {
        let options = schemas[name]["anyOf"].as_array().unwrap();
        assert_eq!(options.len(), 2, "{name}");
        assert!(options.iter().all(|option| option.get("$ref").is_none()), "{name} still points elsewhere");
    }
    assert!(found.iter().any(|(_, reference)| reference.starts_with("#/components/schemas/athleticstandard.")));
}

/// The longest title an operation may have. The docs site shows each title as a page
/// title and a menu label, so a title must fit on one line of the menu.
const TITLE_LIMIT: usize = 40;

/// Every operation in a description, as (operationId, summary).
fn operations(document: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for item in document["paths"].as_object().unwrap().values() {
        for operation in item.as_object().unwrap().values() {
            let id = operation["operationId"].as_str().unwrap().to_string();
            found.push((id, operation["summary"].as_str().unwrap_or_default().to_string()));
        }
    }
    found
}

/// Each operation's title is a short verb phrase: two to five words, at most
/// [`TITLE_LIMIT`] characters, starting with a capital letter and ending without a full
/// stop. No two operations share a title, because the menu would show the same label
/// twice.
#[test]
fn every_operation_has_a_short_title_of_its_own() {
    let document = bundled();
    let found = operations(&document);
    assert_eq!(found.len(), ath_host::operations::routes().len());
    let mut problems = Vec::new();
    let mut seen = std::collections::BTreeMap::new();
    for (id, title) in &found {
        let words = title.split_whitespace().count();
        if title.chars().count() > TITLE_LIMIT {
            problems.push(format!("{id}: \"{title}\" is longer than {TITLE_LIMIT} characters"));
        }
        if title.ends_with('.') {
            problems.push(format!("{id}: \"{title}\" ends with a full stop"));
        }
        if !(2..=5).contains(&words) {
            problems.push(format!("{id}: \"{title}\" has {words} words, not two to five"));
        }
        if !title.starts_with(|c: char| c.is_ascii_uppercase()) {
            problems.push(format!("{id}: \"{title}\" does not start with a capital letter"));
        }
        if let Some(other) = seen.insert(title.clone(), id.clone()) {
            problems.push(format!("{id}: \"{title}\" is also the title of {other}"));
        }
    }
    assert!(problems.is_empty(), "these operation titles need changing:\n{}", problems.join("\n"));
}

/// Every text in a document, with where it is.
fn texts(value: &Value, at: String, out: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                texts(child, format!("{at}/{key}"), out);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                texts(item, format!("{at}/{index}"), out);
            }
        }
        Value::String(text) => out.push((at, text.clone())),
        _ => {}
    }
}

/// Readers of the docs site cannot follow decision numbers, so the docs copy has
/// none. The published description may keep them.
#[test]
fn the_docs_site_copy_has_no_decision_numbers() {
    let mut found = Vec::new();
    texts(&bundled(), String::new(), &mut found);
    let left: Vec<String> = found
        .iter()
        .filter_map(|(at, text)| {
            let numbers = athleticstandard::mdx::decision_numbers(text);
            (!numbers.is_empty()).then(|| format!("{at}: {}", numbers.join(", ")))
        })
        .collect();
    assert!(left.is_empty(), "the docs copy still holds decision numbers:\n{}", left.join("\n"));
}

/// Each tag an operation uses is listed, with a description and a label for its menu
/// group. The label is not the name, so the page addresses, which use the name, stay
/// the same when a label changes.
#[test]
fn every_tag_in_the_docs_site_copy_has_a_label() {
    let document = bundled();
    let tags = document["tags"].as_array().unwrap();
    for route in ath_host::operations::routes() {
        let tag = route.operation.tag;
        let listed = tags.iter().find(|listed| listed["name"] == tag);
        let listed = listed.unwrap_or_else(|| panic!("{}: the tag {tag} is not listed", route.operation.id));
        assert!(listed["x-group"].as_str().is_some_and(|label| !label.is_empty()), "{tag} has no label");
        assert!(listed["description"].as_str().is_some_and(|text| !text.is_empty()), "{tag} has no description");
    }
}

#[test]
fn the_docs_site_copy_uses_the_published_record_schemas() {
    let folder = repository().join(generated_path()).parent().unwrap().to_path_buf();
    for (file, document) in record_schemas() {
        let published = fs::read_to_string(folder.join(&file)).unwrap();
        let built = athleticstandard::json::to_pretty(&document) + "\n";
        assert!(published == built, "{file} differs from the record schema the docs copy is built from");
    }
}

#[test]
fn the_api_description_points_at_published_record_schemas() {
    let description: serde_json::Value = serde_json::from_str(&generate()).unwrap();
    let schemas = &description["components"]["schemas"];
    for name in ["CurrentRecord", "RecordRevision"] {
        for option in schemas[name]["anyOf"].as_array().unwrap() {
            let reference = option["$ref"].as_str().unwrap();
            let (file, pointer) = reference.split_once('#').unwrap();
            let target = repository().join(generated_path()).parent().unwrap().join(file);
            let schema: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&target).unwrap_or_else(|_| panic!("{reference}"))).unwrap();
            assert!(schema.pointer(pointer).is_some(), "{reference} points at nothing");
        }
    }
}
