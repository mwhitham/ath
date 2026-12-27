//! Every MCP tool through a real MCP client, over standard input and output
//! (spec section 18). rmcp's own client starts the built `ath mcp serve` on a
//! copy of the demo record, as an AI app does, calls every tool and `preview`,
//! and checks what the record holds afterwards. The sweep is in `mcp_support`,
//! which `host/tests/mcp_https.rs` runs over HTTPS too.
//!
//! The connector gets only the environment `Computer::env` gives it: a new home
//! folder, stand-ins for the password store, a stand-in scheduler, and a
//! stand-in model gateway on 127.0.0.1.

mod mcp_support;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;

use mcp_support::*;
use rmcp::transport::TokioChildProcess;
use serde_json::json;

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap())
}

/// Start `ath mcp serve` on the computer's record, as an AI app starts it.
fn serve(computer: &Computer, protocol: Protocol) -> Client {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_ath"));
    command
        .args(["mcp", "serve", "--app", APP, "--file"])
        .arg(&computer.record)
        .current_dir(computer.training())
        .env_clear()
        .envs(computer.env());
    let _inside = runtime().enter();
    let (transport, _) = TokioChildProcess::builder(command).stderr(Stdio::null()).spawn().unwrap();
    Client::connect(runtime().handle(), transport, protocol).expect("the connector greets the client")
}

/// Run `ath` itself on the computer, for a step that is not under test.
fn ath(computer: &Computer, words: &[&str]) {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(words)
        .current_dir(computer.training())
        .env_clear()
        .envs(computer.env())
        .output()
        .unwrap();
    assert!(output.status.success(), "ath {words:?}: {}", String::from_utf8_lossy(&output.stderr));
}

/// A package of the demo record from another computer, where the athlete
/// renamed the profile.
fn conflicting_package(computer: &Computer) -> PathBuf {
    let other = computer.folder.path.join("other");
    copy_folder(&demo_folder(), &other);
    let record = other.join("athlete.ath.sqlite");
    let mut data = LocalRecord(record.clone()).record(PROFILE).unwrap()["data"].clone();
    data["name"] = json!("Imported Name");
    let file = record.display().to_string();
    ath(computer, &["correct", PROFILE, "--revision", "1", "--yes", "--data", &data.to_string(), "--file", &file]);
    let package = computer.folder.path.join("package");
    ath(computer, &["export", &package.display().to_string(), "--file", &file]);
    package
}

fn every_tool(protocol: Protocol) {
    let computer = Computer::new(false);
    let package = conflicting_package(&computer);
    let mut client = serve(&computer, protocol);
    let record = LocalRecord(computer.record.clone());
    let plan = Sweep { home: Home::Computer, computer: Some(&computer), conflicting_package: Some(package) };
    sweep(&mut client, &record, &plan);
}

#[test]
fn every_tool_on_mcp_2025_11_25() {
    every_tool(Protocol::Initialize);
}

#[test]
fn every_tool_on_mcp_2026_07_28() {
    every_tool(Protocol::Discover);
}

#[test]
fn init_makes_the_record_the_connector_was_set_up_for() {
    let computer = Computer::empty();
    let mut client = serve(&computer, Protocol::Initialize);
    refused("stats", &client.call("stats", json!({})), "file not found");
    let inputs =
        json!({ "name": "Invented Athlete", "birth_year": "1991", "sex": "female", "timezone": "Europe/Berlin" });
    let made = done("init", &client.call("init", inputs));
    assert_eq!(made["created"], computer.record.display().to_string(), "{made}");
    let record = LocalRecord(computer.record.clone());
    let profile = &record.records(Some("athlete_profile"))[0]["data"];
    assert_eq!(profile["name"], "Invented Athlete", "{profile}");
    assert_eq!(profile["birth_year"], 1991, "{profile}");
    assert_eq!(profile["default_time_zone"], "Europe/Berlin", "{profile}");
    let benchmarks = made["benchmark_record_ids"].as_array().unwrap();
    assert_eq!(record.records(Some("benchmark_definition")).len(), benchmarks.len());
    let stats = done("stats", &client.call("stats", json!({})));
    assert_eq!(stats["database_id"], record.database_id(), "{stats}");
}

/// The schema version a record file says it has.
fn schema_version(path: &Path) -> i64 {
    let connection = rusqlite::Connection::open(path).unwrap();
    connection.query_row("SELECT sql_schema_version FROM database_metadata", [], |row| row.get(0)).unwrap()
}

#[test]
fn migrate_updates_a_2_1_0_record_after_the_database_id_is_typed() {
    let computer = Computer::with_record(&repository().join("tests/fixtures/version-2-1-0"), false);
    let before = schema_version(&computer.record);
    let mut client = serve(&computer, Protocol::Discover);
    let preview = done("preview", &client.preview("migrate", json!({})));
    assert_eq!(preview["migration_needed"], true, "{preview}");
    let database = preview["database_id"].as_str().unwrap().to_string();
    client.types(Some("not the id"));
    let wrong = client.call("migrate", json!({}));
    assert!(text(&wrong).contains("did not match"), "{wrong}");
    assert_eq!(schema_version(&computer.record), before, "nothing changed");
    client.types(Some(&database));
    let migrated = done("migrate", &client.call("migrate", json!({})));
    assert_eq!(migrated["target_sql_schema_version"], preview["target_sql_schema_version"], "{migrated}");
    assert!(Path::new(migrated["backup_path"].as_str().unwrap()).is_file(), "{migrated}");
    assert!(schema_version(&computer.record) > before);
    let stats = done("stats", &client.call("stats", json!({})));
    assert_eq!(stats["athleticstandard_version"], athleticstandard::cli::runtime::VERSION, "{stats}");
    assert_eq!(done("check", &client.call("check", json!({})))["valid"], true);
    let asked = client.asked();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked.iter().all(|form| form["message"].as_str().unwrap().contains(&database)), "{asked:?}");
}

#[test]
#[ignore = "bug: `ath repair --from-revision --json` prints no database_id, so the connector cannot ask for it \
            and answers \"The preview named no ID to confirm, so nothing was changed.\" (src/mcp/confirm.rs)"]
fn repair_from_revision_asks_for_the_database_id() {
    let computer = Computer::new(false);
    let damage = rusqlite::Connection::open(&computer.record).unwrap();
    damage
        .execute(
            "UPDATE point_measurements SET data_json = '{\"x\":1}', standard_value = 999 WHERE record_id = ?1",
            [POINT_MEASUREMENT],
        )
        .unwrap();
    drop(damage);
    let mut client = serve(&computer, Protocol::Initialize);
    let inputs = json!({ "from_revision": true });
    let preview = done("preview", &client.preview("repair", inputs.clone()));
    assert_eq!(preview["revision_align_record_ids"], json!([POINT_MEASUREMENT]), "{preview}");
    let record = LocalRecord(computer.record.clone());
    client.types(Some(&record.database_id()));
    let repaired = done("repair", &client.call("repair", inputs));
    assert_eq!(repaired["revision_align_record_count"], 1, "{repaired}");
    assert_eq!(done("check", &client.call("check", json!({})))["valid"], true);
}
