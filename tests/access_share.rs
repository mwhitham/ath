//! Shared copies and the protocol's access operations use the core filter
//! (D362).

mod common;

use std::path::{Path, PathBuf};

use athleticstandard::access::{coach_defaults, AccessDescription, RecipientKind};
use athleticstandard::json::{self, Value};
use athleticstandard::protocol::worker::run_in_process;
use athleticstandard::store::{OpenOptions, Store};
use common::{private_folder, Session};

/// The demo database, which holds every record type, copied into `folder`.
fn demo(folder: &Path) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
    let path = folder.join("athlete.ath.sqlite");
    std::fs::copy(source, &path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    path
}

fn coach() -> AccessDescription {
    AccessDescription {
        recipient_kind: RecipientKind::Person,
        permissions: coach_defaults(),
        ends_at: None,
        full: None,
        author_id: None,
    }
}

#[test]
fn ath_export_share_writes_only_what_the_access_file_allows() {
    let folder = private_folder();
    let database = demo(folder.path());
    std::fs::write(folder.path().join("coach.json"), json::to_string(&json::to_value(&coach()))).unwrap();
    let written = Session::piped(folder.path()).run(&[
        "export",
        "for-coach",
        "--share",
        "coach.json",
        "--exported-at",
        "2026-12-01T00:00:00.000Z",
        "--json",
    ]);
    assert_eq!(written.status, 0, "{}", written.stderr);
    let result = json::parse(&written.stdout).unwrap();
    let copy =
        json::parse(&std::fs::read_to_string(folder.path().join("for-coach/shared-copy.json")).unwrap()).unwrap();
    let records = copy["records"].as_array().unwrap();
    assert_eq!(result["record_count"].as_u64().unwrap() as usize, records.len());
    assert!(!records.is_empty());

    // Every record shown is one the owner has, and none carries free text.
    let store = Store::open(&database, OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap();
    let all = athleticstandard::package::shared_copy::shared_records(
        &store,
        &AccessDescription::full(),
        "2026-12-01T00:00:00.000Z",
    )
    .unwrap();
    assert!(all.len() > records.len(), "the coach sees less than the owner");
    for record in records {
        let data = &record["data"];
        let private: &[&str] = match record["record_type"].as_str().unwrap() {
            "workout_session" => &["name", "description", "text_result", "route"],
            "athlete_report" => &["note"],
            "nutrition_entry" => &["athlete_description"],
            "attachment" => &["file_name", "description"],
            "source_device" => &["name", "serial_number"],
            _ => &[],
        };
        for field in private {
            assert!(data.get(*field).is_none(), "{} kept {field}", record["record_type"]);
        }
    }

    // A shared copy is never imported as a record.
    let refused = Session::piped(folder.path()).run(&["import", "for-coach", "--yes"]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("shared copy"), "{}", refused.stderr);
    let refused_file = Session::piped(folder.path()).run(&["import", "for-coach/shared-copy.json", "--yes"]);
    assert_eq!(refused_file.status, 1);
    assert!(refused_file.stderr.contains("shared copy"), "{}", refused_file.stderr);
}

#[test]
fn an_access_file_that_breaks_a_rule_is_refused() {
    let folder = private_folder();
    demo(folder.path());
    let mut private = coach();
    private.permissions.push(athleticstandard::access::CategoryPermission {
        category: athleticstandard::access::Category::MenstrualCycle,
        detail: athleticstandard::access::DetailLevel::Summary,
        operations: vec![athleticstandard::access::AccessOperation::Read],
        window_start: None,
        window_end: None,
        ends_at: None,
    });
    std::fs::write(folder.path().join("bad.json"), json::to_string(&json::to_value(&private))).unwrap();
    let refused = Session::piped(folder.path()).run(&["export", "out", "--share", "bad.json"]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("needs an end date"), "{}", refused.stderr);
    assert!(!folder.path().join("out").exists());
}

#[test]
fn the_protocol_lists_classifies_and_filters() {
    let folder = private_folder();
    let database = demo(folder.path());
    let mut none = None;
    let categories = run_in_process("access.categories", serde_json::json!({}), &mut none).unwrap().output;
    assert_eq!(categories.as_array().unwrap().len(), athleticstandard::access::Category::ALL.len());

    let classified = run_in_process(
        "access.classify",
        serde_json::json!({ "record_type": "athlete_report", "data": { "report_type": "stress", "note": "x" } }),
        &mut none,
    )
    .unwrap()
    .output;
    assert_eq!(classified["category"], "personal_notes", "a report with only a note is personal notes");

    let mut store = Some(Store::open(&database, OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap());
    let filtered = run_in_process(
        "access.filter",
        serde_json::json!({ "access": json::to_value(&coach()), "now": "2026-12-01T00:00:00.000Z" }),
        &mut store,
    )
    .unwrap()
    .output;
    let shown = filtered["records"].as_array().unwrap();
    assert!(!shown.is_empty());
    let text = Value::Array(shown.clone()).to_string();
    assert!(!text.contains("\"serial_number\""), "account identity never leaves the record");
}
