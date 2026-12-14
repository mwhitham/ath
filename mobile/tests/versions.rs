//! Every build file names the software version the library reports (D152,
//! D325). A patch release changes that version and leaves the record format
//! version alone (D366).

use std::path::PathBuf;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn value_after(file: &str, prefix: &str) -> String {
    let text = std::fs::read_to_string(repository().join(file)).unwrap();
    let line = text.lines().find(|line| line.starts_with(prefix)).unwrap_or_else(|| panic!("{file} has no {prefix}"));
    line[prefix.len()..].trim_matches('"').to_string()
}

#[test]
fn the_phone_builds_name_the_library_version() {
    let version = athleticstandard_mobile::library_version();
    for (file, prefix) in [
        ("Cargo.toml", "version = "),
        ("core/Cargo.toml", "version = "),
        ("mobile/Cargo.toml", "version = "),
        ("mobile/bindgen/Cargo.toml", "version = "),
        ("connect/Cargo.toml", "version = "),
        ("host/Cargo.toml", "version = "),
        ("wasm/Cargo.toml", "version = "),
        ("mobile/android/gradle.properties", "athleticstandard.version="),
        ("mobile/android/example/gradle.properties", "athleticstandard.version="),
        ("packages/npm/package.json", "  \"version\": "),
    ] {
        let found = value_after(file, prefix);
        let found = found.trim_end_matches(',').trim_matches('"');
        assert_eq!(found, version, "{file} names {found}");
    }
    assert_eq!(version, athleticstandard_core::model::package::SOFTWARE_VERSION);
}
