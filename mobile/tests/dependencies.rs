//! The calculation-only build reaches no storage, network, or command line
//! (D312, D327).
//!
//! Without the `sqlite` feature, the phone library's dependency tree must hold
//! no SQLite, HTTP, terminal, or command-line crate, and the core's source must
//! name no file, network, or process API.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Once;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Download every platform's crates once. A machine that never built for
/// Android lacks some of the Android build's crates, and the tree below also
/// reads the host's own, such as Windows-only crates on Windows. It reads them
/// offline.
fn fetch_every_platform_crate() {
    static FETCH: Once = Once::new();
    FETCH.call_once(|| {
        let output = Command::new(env!("CARGO"))
            .current_dir(repository())
            .args(["fetch", "--locked"])
            .output()
            .expect("run cargo fetch");
        assert!(output.status.success(), "cargo fetch failed: {}", String::from_utf8_lossy(&output.stderr));
    });
}

/// The normal dependencies of the phone library for an Android phone.
fn dependency_names(features: &[&str]) -> Vec<String> {
    fetch_every_platform_crate();
    let mut command = Command::new(env!("CARGO"));
    command
        .current_dir(repository())
        .args(["tree", "--locked", "--offline", "-p", "athleticstandard-mobile", "-e", "normal"])
        .args(["--target", "aarch64-linux-android", "--prefix", "none", "--format", "{p}"])
        .arg("--no-default-features");
    if !features.is_empty() {
        command.arg("--features").arg(features.join(","));
    }
    let output = command.output().expect("run cargo tree");
    assert!(output.status.success(), "cargo tree failed: {}", String::from_utf8_lossy(&output.stderr));
    let mut names: Vec<String> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Crates that a phone build must not contain without storage.
const STORAGE_OR_NETWORK: &[&str] = &[
    "rusqlite",
    "libsqlite3-sys",
    "libsql",
    "ureq",
    "reqwest",
    "hyper",
    "tokio",
    "axum",
    "clap",
    "terminal_size",
    "zip",
    "quick-xml",
    "athleticstandard",
];

#[test]
fn the_calculation_only_build_has_no_storage_network_or_command_line() {
    let names = dependency_names(&[]);
    assert!(names.contains(&"athleticstandard-core".to_string()), "the core is a dependency: {names:?}");
    let found: Vec<&String> = names.iter().filter(|name| STORAGE_OR_NETWORK.contains(&name.as_str())).collect();
    assert!(found.is_empty(), "the calculation-only build depends on {found:?}");
}

/// Crates that a phone build must not contain even with storage: the command
/// line, terminal handling, import readers, and every network client.
const COMMAND_LINE_OR_NETWORK: &[&str] =
    &["libsql", "ureq", "reqwest", "hyper", "tokio", "axum", "clap", "terminal_size", "zip", "quick-xml"];

#[test]
fn the_storage_build_has_sqlite_and_no_command_line_or_network() {
    let names = dependency_names(&["sqlite"]);
    assert!(names.contains(&"rusqlite".to_string()), "the store is a dependency: {names:?}");
    assert!(names.contains(&"athleticstandard".to_string()), "the store is a dependency: {names:?}");
    let found: Vec<&String> = names.iter().filter(|name| COMMAND_LINE_OR_NETWORK.contains(&name.as_str())).collect();
    assert!(found.is_empty(), "the storage build depends on {found:?}");
}

#[test]
fn the_core_names_no_file_network_or_process_api() {
    let mut files = Vec::new();
    let mut folders = vec![repository().join("core/src")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    assert!(files.len() > 10, "found the core's source files");
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for forbidden in ["std::fs", "std::net", "std::process", "std::env::var", "File::open", "File::create"] {
            assert!(!text.contains(forbidden), "{} names {forbidden}", file.display());
        }
    }
}
