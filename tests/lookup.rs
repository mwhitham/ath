//! `ath lookup` gives each of the six answers of D311. The demo database is
//! invented and holds a corrected and a deleted record.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn ath(directory: &Path, arguments: &[&str]) -> (i32, Value, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ath")).args(arguments).current_dir(directory).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    (
        output.status.code().unwrap_or(-1),
        serde_json::from_str(&stdout).unwrap_or(Value::Null),
        stdout + &String::from_utf8(output.stderr).unwrap(),
    )
}

fn one(connection: &rusqlite::Connection, sql: &str) -> String {
    connection.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn a_lookup_answers_available_changed_deleted_erased_not_found_and_another_database() {
    let directory = tempfile::tempdir().unwrap();
    let work = directory.path().join("work");
    std::fs::create_dir(&work).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&work, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let database = work.join("athlete.ath.sqlite");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/demo-athlete/athlete.ath.sqlite"), &database).unwrap();
    let connection = rusqlite::Connection::open(&database).unwrap();
    let database_id = one(&connection, "SELECT database_id FROM database_metadata");
    let corrected = one(
        &connection,
        "SELECT record_id FROM records WHERE current_revision > 1 AND is_deleted = 0 ORDER BY record_id LIMIT 1",
    );
    let deleted = one(&connection, "SELECT record_id FROM records WHERE is_deleted = 1 ORDER BY record_id LIMIT 1");
    let plain = one(
        &connection,
        "SELECT record_id FROM records WHERE current_revision = 1 AND is_deleted = 0 AND record_type = 'event' LIMIT 1",
    );
    drop(connection);
    let reference = |record: &str, revision: u64| format!("athleticstandard:{database_id}/{record}@{revision}");
    let answer = |text: &str| {
        let (status, value, output) = ath(&work, &["lookup", text, "--json"]);
        assert_eq!(status, 0, "{text}: {output}");
        value
    };

    // A bare record ID gives the reference to its current revision.
    let (status, value, output) = ath(&work, &["lookup", &plain, "--json"]);
    assert_eq!(status, 0, "{output}");
    assert_eq!(value["reference"], Value::String(reference(&plain, 1)));
    assert_eq!(value["answer"], "available");
    assert_eq!(value["record_type"], "event");

    let changed = answer(&reference(&corrected, 1));
    assert_eq!(changed["answer"], "changed_since");
    assert!(changed["current_revision"].as_u64().unwrap() > 1);
    assert!(changed["changed_at"].is_string());

    assert_eq!(answer(&reference(&deleted, 1))["answer"], "deleted");
    assert_eq!(answer(&reference(&plain, 9))["answer"], "not_found", "a revision that never existed");
    assert_eq!(answer(&reference("01890f3e-e7d3-7cc0-88c8-0000000fffff", 1))["answer"], "not_found");
    let other = answer(&format!("athleticstandard:01890f3e-e7d3-7cc0-88c8-0000000eeeee/{plain}@1"));
    assert_eq!(other["answer"], "wrong_database");
    assert_eq!(other["this_database_id"], Value::String(database_id.clone()));

    let (status, _, output) = ath(&work, &["erase", &plain, "--revision", "1", "--yes", "--confirm-erasure", &plain]);
    assert_eq!(status, 0, "{output}");
    let erased = answer(&reference(&plain, 1));
    assert_eq!(erased["answer"], "erased");
    assert!(erased.get("record_type").is_none(), "an erased record says nothing about its values");

    let (status, _, output) = ath(&work, &["lookup", "athleticstandard:not-a-reference"]);
    assert_eq!(status, 1);
    assert!(
        output.contains("a reference is written athleticstandard:<database_id>/<record_id>@<revision>"),
        "{output}"
    );
    let (_, _, text) = ath(&work, &["lookup", &reference(&corrected, 1)]);
    assert!(text.contains("changed since: revision 1 is kept"), "{text}");
}
