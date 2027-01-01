//! `ath erase --expect-erasure` and `ath repair --expect-revision-align`: the
//! list the athlete confirmed, as a fingerprint the MCP connector passes on
//! (D403). The command makes its list again and changes
//! nothing when the two differ. Every record is the invented demo record.

mod common;

use std::path::{Path, PathBuf};

use athleticstandard::store::fingerprint;
use serde_json::Value;

/// The demo's workout. Erasing it removes 9 records: the workout and the
/// records that depend on it.
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";
/// The demo's one point measurement and one sleep session.
const MEASUREMENT: &str = "01890f3e-e7d3-7cc0-88c8-000000000007";
const SLEEP: &str = "01890f3e-e7d3-7cc0-88c8-000000000009";

fn demo() -> (common::Folder, PathBuf) {
    let folder = common::private_folder();
    let path = folder.path().join("athlete.ath.sqlite");
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
    std::fs::copy(demo, &path).unwrap();
    (folder, path)
}

fn run(record: &Path, words: &[&str]) -> common::Output {
    let mut argv: Vec<&str> = words.to_vec();
    let file = record.display().to_string();
    argv.extend(["--file", file.as_str()]);
    common::Session::piped(record.parent().unwrap()).run(&argv)
}

fn json_of(record: &Path, words: &[&str]) -> Value {
    let output = run(record, words);
    assert_eq!(output.status, 0, "{words:?}: {}", output.stderr);
    serde_json::from_str(&output.stdout).unwrap()
}

/// The fingerprint of what `ath erase --json` lists.
fn erasure_list(preview: &Value) -> String {
    let records = preview["records"].as_array().unwrap();
    let files = preview["attachments"].as_array().unwrap();
    fingerprint::erasure(
        records
            .iter()
            .map(|record| (record["record_id"].as_str().unwrap(), record["current_revision"].as_u64().unwrap())),
        files.iter().map(|file| file["record_id"].as_str().unwrap()),
    )
}

fn ids_of(record: &Path, record_type: &str) -> Vec<String> {
    let list = json_of(record, &["records", "list", "--type", record_type, "--limit", "1000", "--json"]);
    list["records"].as_array().unwrap().iter().map(|item| item["record_id"].as_str().unwrap().to_string()).collect()
}

fn erase(record: &Path, list: &str) -> common::Output {
    run(record, &["erase", WORKOUT, "--revision", "1", "--yes", "--confirm-erasure", WORKOUT, "--expect-erasure", list])
}

#[test]
fn erase_with_the_list_the_athlete_confirmed_erases_only_that_list() {
    let (_folder, record) = demo();
    let preview = json_of(&record, &["erase", WORKOUT, "--revision", "1", "--json"]);
    assert_eq!(preview["records"].as_array().unwrap().len(), 9);
    let shown = erasure_list(&preview);

    // A result linked to the workout after the preview would be erased too.
    let logged = run(&record, &["log", "Fran 4:10", "--yes"]);
    assert_eq!(logged.status, 0, "{}", logged.stderr);
    let results = ids_of(&record, "benchmark_result");
    let new = results.iter().find(|id| !id.starts_with("01890f3e")).unwrap().clone();
    let linked = run(&record, &["link", &new, WORKOUT, "--revision", "1", "--yes"]);
    assert_eq!(linked.status, 0, "{}", linked.stderr);
    let before = common::database_revision(&record);
    let refused = erase(&record, &shown);
    assert_ne!(refused.status, 0, "{refused:?}");
    assert!(refused.stderr.contains("changed after the preview"), "{}", refused.stderr);
    assert!(refused.stderr.contains("10 records and no files"), "{}", refused.stderr);
    assert!(refused.stdout.is_empty(), "nothing is shown as if it would go: {}", refused.stdout);
    assert_eq!(common::database_revision(&record), before, "nothing was erased");
    assert_eq!(ids_of(&record, "workout_session"), [WORKOUT]);

    // The list as it is now erases, and an unrelated new report leaves it as it is.
    let now = erasure_list(&json_of(&record, &["erase", WORKOUT, "--revision", "1", "--json"]));
    let report = run(&record, &["log", "sore quads 4/5", "--yes"]);
    assert_eq!(report.status, 0, "{}", report.stderr);
    let erased = erase(&record, &now);
    assert_eq!(erased.status, 0, "{}", erased.stderr);
    assert!(erased.stdout.contains("erased 10 records"), "{}", erased.stdout);
    assert!(ids_of(&record, "workout_session").is_empty());
    assert_eq!(ids_of(&record, "athlete_report").len(), 1, "the new report stays");
}

/// Make the copy that commands read differ from the saved version, as a
/// direct edit of the database file would.
fn damage(record: &Path, table: &str, record_id: &str) {
    let connection = rusqlite::Connection::open(record).unwrap();
    connection.execute_batch("PRAGMA busy_timeout = 5000;").unwrap();
    let changed = connection
        .execute(&format!("UPDATE {table} SET data_json = '{{\"x\":1}}' WHERE record_id = ?1"), [record_id])
        .unwrap();
    assert_eq!(changed, 1);
}

fn data_json(record: &Path, table: &str, record_id: &str) -> String {
    let connection = rusqlite::Connection::open(record).unwrap();
    connection
        .query_row(&format!("SELECT data_json FROM {table} WHERE record_id = ?1"), [record_id], |row| row.get(0))
        .unwrap()
}

fn backups(record: &Path) -> usize {
    std::fs::read_dir(record.parent().unwrap())
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().file_name().to_string_lossy().contains("repair-backup"))
        .count()
}

#[test]
fn repair_with_the_list_the_athlete_confirmed_rebuilds_only_that_list() {
    let (_folder, record) = demo();
    damage(&record, "point_measurements", MEASUREMENT);
    let preview = json_of(&record, &["repair", "--json"]);
    assert_eq!(preview["revision_align_record_ids"], serde_json::json!([MEASUREMENT]));
    let shown = fingerprint::revision_align([MEASUREMENT]);
    let database_id = "01890f3e-e7d3-7cc0-88c8-000000000001";
    let repair = |list: &str| {
        run(
            &record,
            &[
                "repair",
                "--yes",
                "--from-revision",
                "--confirm-revision-align",
                database_id,
                "--expect-revision-align",
                list,
            ],
        )
    };

    // A second record to rebuild after the preview stops the repair.
    damage(&record, "sleep_sessions", SLEEP);
    let refused = repair(&shown);
    assert_ne!(refused.status, 0, "{refused:?}");
    assert!(refused.stderr.contains("changed after the preview"), "{}", refused.stderr);
    assert!(refused.stderr.contains("2 records"), "{}", refused.stderr);
    assert_eq!(data_json(&record, "point_measurements", MEASUREMENT), "{\"x\":1}", "nothing was rebuilt");
    assert_eq!(backups(&record), 0, "no backup is made for a repair that does not run");

    let now = fingerprint::revision_align([MEASUREMENT, SLEEP]);
    let repaired = repair(&now);
    assert_eq!(repaired.status, 0, "{}", repaired.stderr);
    assert!(repaired.stdout.contains("aligned 2 record(s) from revision"), "{}", repaired.stdout);
    assert_ne!(data_json(&record, "sleep_sessions", SLEEP), "{\"x\":1}");
}
