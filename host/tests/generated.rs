//! The host API description, generated from the operation table and the body shapes
//! (D266). `cargo test --test generated` runs this check with the library's
//! generated-file checks, and `ATH_WRITE_GENERATED=1 cargo test --test generated`
//! rewrites the committed copies: `schema/<version>/host-api.json`, and
//! `docs/api/host-api.json`, the copy the docs site builds its API pages from
//! (D365), because the site reads only files inside `docs/`.

use std::fs;
use std::path::PathBuf;

use ath_host::description::{generate, generated_path};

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
fn the_docs_site_copy_matches_the_api_description() {
    check_text(DOCS_COPY, &generate());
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
