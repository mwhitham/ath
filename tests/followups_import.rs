//! A chat import of a package that `ath` cannot read whole (spec section 12.4).
//! `ath import --yes` writes nothing when a package holds a field or a record
//! this version cannot read, and the chat's summary says "Nothing was saved",
//! not "Done". A package it can read still says "Done". Every value is
//! invented.

mod mcp_support;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;

use mcp_support::*;
use rmcp::transport::TokioChildProcess;
use serde_json::{json, Value};

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap())
}

/// Start `ath mcp serve` on the computer's record, as an AI app starts it.
fn serve(computer: &Computer) -> Client {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_ath"));
    command
        .args(["mcp", "serve", "--app", APP, "--file"])
        .arg(&computer.record)
        .current_dir(computer.training())
        .env_clear()
        .envs(computer.env());
    let _inside = runtime().enter();
    let (transport, _) = TokioChildProcess::builder(command).stderr(Stdio::null()).spawn().unwrap();
    Client::connect(runtime().handle(), transport, Protocol::Initialize).expect("the connector greets the client")
}

/// What `ath` printed when a script ran it.
fn ath(computer: &Computer, words: &[&str]) -> (i32, String) {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(words)
        .current_dir(computer.training())
        .env_clear()
        .envs(computer.env())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "ath {words:?}: {}", String::from_utf8_lossy(&output.stderr));
    (output.status.code().unwrap_or(-1), stdout)
}

/// A package of the demo record, made on another computer, in `name`.
fn package(computer: &Computer, name: &str) -> PathBuf {
    let other = computer.folder.path.join(format!("other-{name}"));
    copy_folder(&demo_folder(), &other);
    let package = computer.folder.path.join(name);
    let file = other.join("athlete.ath.sqlite").display().to_string();
    ath(computer, &["export", &package.display().to_string(), "--file", &file]);
    package
}

/// The same package with a top-level name this version does not know.
fn with_unknown_field(package: &Path) {
    let document = package.join("athlete.ath.json");
    let mut value: Value = serde_json::from_str(&std::fs::read_to_string(&document).unwrap()).unwrap();
    value["invented_future_field"] = json!({ "kept": true });
    std::fs::write(&document, serde_json::to_string_pretty(&value).unwrap()).unwrap();
}

/// Every record, with its revision, as the record holds it now.
fn held(computer: &Computer) -> Vec<(String, u64)> {
    LocalRecord(computer.record.clone())
        .records(None)
        .iter()
        .map(|record| (record["record_id"].as_str().unwrap().to_string(), record["current_revision"].as_u64().unwrap()))
        .collect()
}

#[test]
fn a_chat_import_that_writes_nothing_says_nothing_was_saved() {
    let computer = Computer::new(true);
    let unreadable = package(&computer, "unreadable");
    with_unknown_field(&unreadable);
    let path = unreadable.display().to_string();

    // A script reads the same thing it always did: the preview and a sentence,
    // and status 0.
    let file = computer.record.display().to_string();
    let (status, printed) = ath(&computer, &["import", &path, "--yes", "--file", &file]);
    assert_eq!(status, 0);
    assert!(printed.contains("nothing written; every unknown field"), "{printed}");

    let mut client = serve(&computer);
    let before = held(&computer);
    let preview = done("preview", &client.preview("import", json!({ "path": path })));
    assert_eq!(preview["unknown_fields"].as_array().map(Vec::len), Some(1), "{preview}");
    let saved = client.call("import", json!({ "path": path }));
    let result = done("import", &saved);
    let summary = text(&saved);
    assert!(summary.starts_with("Nothing was saved: ath import "), "{saved}");
    assert_eq!(result["write_confirmed"], false, "{saved}");
    assert_eq!(result["unknown_fields"], preview["unknown_fields"], "the result names what it could not read");
    assert_eq!(held(&computer), before, "nothing was written");

    // A package it can read is imported, and the chat says "Done".
    let readable = package(&computer, "readable").display().to_string();
    let imported = client.call("import", json!({ "path": readable }));
    let result = done("import", &imported);
    assert_eq!(result["restored"], false, "{imported}");
    assert!(text(&imported).starts_with("Done: ath import "), "{imported}");
}
