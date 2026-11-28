//! Two copies of one record kept in step with partial packages (D313): new
//! records, corrections, deletions, erasures, recordings, a change still to be
//! sent, and a record changed on both copies. Every record is invented.

mod maintenance_support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use athleticstandard::json;
use athleticstandard::model::*;
use athleticstandard::package::sync::{merge_changes, records_changed_since, resolve_held, Keep, OnConflict};
use athleticstandard::package::{
    apply_package_import, erase_record, export_package, preview_erasure, preview_package_import, ExportOptions,
};
use athleticstandard::store::recording::RecordingReadings;
use athleticstandard::store::{Changes, Correction, Deletion, ExtensionsUpdate, NewRecord, Store};
use serde_json::json;

const FIRST: &str = "01890f3e-e7d3-7cc0-88c8-0000000000e1";
const SECOND: &str = "01890f3e-e7d3-7cc0-88c8-0000000000e2";
const THIRD: &str = "01890f3e-e7d3-7cc0-88c8-0000000000e3";
const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-0000000000e4";
const POWER: &str = "01890f3e-e7d3-7cc0-88c8-0000000000e5";
const START: &str = "2026-06-01T07:00:00.000Z";

fn decode(record_type: RecordType, value: serde_json::Value) -> RecordData {
    RecordData::decode(record_type, &json::parse(&value.to_string()).unwrap()).unwrap()
}

fn report(note: &str) -> RecordData {
    decode(
        RecordType::AthleteReport,
        json!({ "report_type": "note", "reported_at": "2026-11-21T08:00:00.000Z",
            "input_reported_at": { "timestamp_missing_reason": "not_applicable", "utc_offset_missing_reason": "not_applicable" },
            "reported_via": "text", "note": note }),
    )
}

fn create(store: &mut Store, record_id: &str, note: &str) {
    store
        .apply(Changes {
            creates: vec![NewRecord {
                record_id: Some(record_id.into()),
                ..NewRecord::new(report(note), RecordActor::Athlete)
            }],
            ..Changes::default()
        })
        .unwrap();
}

fn correct(store: &mut Store, record_id: &str, note: &str) {
    let current = store.get_record(record_id).unwrap().unwrap();
    store
        .apply(Changes {
            corrections: vec![Correction {
                record_id: record_id.into(),
                expected_revision: current.current_revision,
                data: report(note),
                extensions: ExtensionsUpdate::Keep,
                changed_by: RecordActor::Athlete,
                became_known_at: None,
                became_known_at_basis: BecameKnownAtBasis::LocalWrite,
                stale_style: athleticstandard::store::write::StaleStyle::Revision,
            }],
            ..Changes::default()
        })
        .unwrap();
}

fn note(store: &Store, record_id: &str) -> String {
    match store.get_record(record_id).unwrap().unwrap().data {
        RecordData::AthleteReport(data) => data.note.unwrap_or_default(),
        other => panic!("{other:?}"),
    }
}

fn history(store: &Store, record_id: &str) -> Vec<String> {
    store.revisions(record_id).unwrap().iter().map(|revision| json::to_string(&revision.to_value())).collect()
}

/// A package of `records` only, with their complete histories.
fn partial(store: &Store, folder: &Path, name: &str, records: BTreeSet<String>) -> PathBuf {
    let path = folder.join(name);
    let exported =
        export_package(store, &path, &ExportOptions { records: Some(records), ..Default::default() }).unwrap();
    assert_eq!(exported.manifest.partial, Some(true));
    path
}

/// A record on a host and its copy on a device, restored from a complete export.
fn two_copies(folder: &Path) -> (Store, Store) {
    let mut host = Store::create(folder.join("host").join("athlete.ath.sqlite"), Default::default()).unwrap();
    create(&mut host, FIRST, "First.");
    create(&mut host, SECOND, "Second.");
    export_package(&host, &folder.join("complete"), &Default::default()).unwrap();
    let mut device = Store::create(folder.join("device").join("athlete.ath.sqlite"), Default::default()).unwrap();
    let preview = preview_package_import(&device, &folder.join("complete")).unwrap();
    apply_package_import(&mut device, &preview, &[]).unwrap();
    (host, device)
}

fn ids(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn a_partial_package_holds_only_its_records_and_never_fills_an_empty_database() {
    let folder = maintenance_support::temporary_dir("ath-sync-partial-");
    let (mut host, _) = two_copies(&folder);
    let since = host.database_revision().unwrap();
    create(&mut host, THIRD, "Third.");
    assert_eq!(records_changed_since(&host, since).unwrap(), Some(ids(&[THIRD])));
    let package = partial(&host, &folder, "changes", ids(&[THIRD]));
    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(package.join("athlete.ath.json")).unwrap()).unwrap();
    assert_eq!(document["records"].as_array().unwrap().len(), 1);
    assert_eq!(document["records"][0]["record_id"], THIRD);

    let empty = Store::create(folder.join("empty").join("athlete.ath.sqlite"), Default::default()).unwrap();
    let refused = preview_package_import(&empty, &package).unwrap_err();
    assert!(refused.to_string().contains("cannot fill an empty database"), "{refused}");
}

#[test]
fn changes_move_both_ways_with_the_same_history() {
    let folder = maintenance_support::temporary_dir("ath-sync-both-");
    let (mut host, mut device) = two_copies(&folder);
    let host_since = host.database_revision().unwrap();
    let device_since = device.database_revision().unwrap();

    // The host gains a record and a correction; the device corrects another record.
    create(&mut host, THIRD, "Third.");
    correct(&mut host, FIRST, "First, corrected on the host.");
    correct(&mut device, SECOND, "Second, corrected on the device.");

    // The device takes the host's changes and keeps its own.
    let pulled = partial(&host, &folder, "pull", records_changed_since(&host, host_since).unwrap().unwrap());
    let merged = merge_changes(&mut device, &pulled, &OnConflict::Hold).unwrap();
    assert_eq!((merged.added, merged.changed), (1, 1));
    assert!(merged.conflicts.is_empty());
    assert_eq!(note(&device, FIRST), "First, corrected on the host.");
    assert_eq!(note(&device, SECOND), "Second, corrected on the device.");

    // The host takes the device's change.
    let unsent = records_changed_since(&device, device_since).unwrap().unwrap();
    assert!(unsent.contains(SECOND));
    let pushed = partial(&device, &folder, "push", ids(&[SECOND]));
    let merged = merge_changes(&mut host, &pushed, &OnConflict::Refuse).unwrap();
    assert_eq!(merged.changed, 1);
    for id in [FIRST, SECOND, THIRD] {
        assert_eq!(history(&host, id), history(&device, id), "{id}");
    }

    // The same package again changes nothing.
    let before = host.database_revision().unwrap();
    merge_changes(&mut host, &pushed, &OnConflict::Refuse).unwrap();
    assert_eq!(host.database_revision().unwrap(), before);
}

#[test]
fn a_record_changed_on_both_copies_is_refused_by_the_host_and_held_on_the_device() {
    for keep in [Keep::Theirs, Keep::Mine] {
        let folder = maintenance_support::temporary_dir("ath-sync-conflict-");
        let (mut host, mut device) = two_copies(&folder);
        correct(&mut host, FIRST, "The host's version.");
        correct(&mut device, FIRST, "The device's version.");
        correct(&mut host, SECOND, "Second, on the host.");

        // The host refuses and changes nothing.
        let pushed = partial(&device, &folder, "push", ids(&[FIRST]));
        let before = host.database_revision().unwrap();
        let refused = merge_changes(&mut host, &pushed, &OnConflict::Refuse).unwrap_err();
        assert!(refused.to_string().contains(FIRST), "{refused}");
        assert_eq!(host.database_revision().unwrap(), before);

        // The device takes everything else and holds the record as it is.
        let pulled = partial(&host, &folder, "pull", ids(&[FIRST, SECOND]));
        let merged = merge_changes(&mut device, &pulled, &OnConflict::Hold).unwrap();
        assert_eq!(merged.conflicts, vec![FIRST.to_string()]);
        assert_eq!(note(&device, FIRST), "The device's version.");
        assert_eq!(note(&device, SECOND), "Second, on the host.");

        // The person chooses.
        resolve_held(&mut device, &pulled, FIRST, keep).unwrap();
        assert!(!folder.join(format!("mine-{FIRST}.json")).exists());
        assert!(athleticstandard::store::check::check_database(&device).unwrap().valid);
        let host_history = history(&host, FIRST);
        let device_history = history(&device, FIRST);
        assert_eq!(device_history[..2], host_history[..]);
        match keep {
            Keep::Theirs => {
                assert_eq!(device_history.len(), 2);
                assert_eq!(note(&device, FIRST), "The host's version.");
            }
            Keep::Mine => {
                // Both versions stay in the history, and the host now takes the device's.
                assert_eq!(device_history.len(), 3);
                assert_eq!(note(&device, FIRST), "The device's version.");
                let pushed = partial(&device, &folder, "push-again", ids(&[FIRST]));
                merge_changes(&mut host, &pushed, &OnConflict::Refuse).unwrap();
                assert_eq!(history(&host, FIRST), history(&device, FIRST));
            }
        }
        // Resolving again is refused: the record is no longer held.
        assert!(resolve_held(&mut device, &pulled, FIRST, keep).is_err());
    }
}

#[test]
fn a_change_still_to_be_sent_is_kept_when_an_older_copy_arrives() {
    let folder = maintenance_support::temporary_dir("ath-sync-ahead-");
    let (host, mut device) = two_copies(&folder);
    correct(&mut device, FIRST, "Not sent yet.");
    let older = partial(&host, &folder, "older", ids(&[FIRST]));
    let merged = merge_changes(&mut device, &older, &OnConflict::Hold).unwrap();
    assert_eq!(merged.kept_here, vec![FIRST.to_string()]);
    assert_eq!(note(&device, FIRST), "Not sent yet.");
}

#[test]
fn deletions_and_erasures_arrive_as_the_other_copy_made_them() {
    let folder = maintenance_support::temporary_dir("ath-sync-gone-");
    let (mut host, mut device) = two_copies(&folder);
    let since = host.database_revision().unwrap();
    host.apply(Changes {
        deletions: vec![Deletion {
            record_id: FIRST.into(),
            expected_revision: 1,
            deleted_by: RecordActor::Athlete,
            deleted_at: None,
        }],
        ..Changes::default()
    })
    .unwrap();
    let preview = preview_erasure(&host, SECOND, 1).unwrap();
    erase_record(&mut host, &preview, ErasureReasonCode::AthleteRequest, None).unwrap();

    let pulled = partial(&host, &folder, "pull", records_changed_since(&host, since).unwrap().unwrap());
    let merged = merge_changes(&mut device, &pulled, &OnConflict::Hold).unwrap();
    assert_eq!(merged.deleted, vec![FIRST.to_string()]);
    assert_eq!(merged.erased, vec![SECOND.to_string()]);
    assert!(device.get_record(FIRST).unwrap().unwrap().is_deleted);
    assert!(device.get_record(SECOND).unwrap().is_none());
    // Both copies now export the same record.
    let left = folder.join("host-after");
    let right = folder.join("device-after");
    export_package(&host, &left, &Default::default()).unwrap();
    export_package(&device, &right, &Default::default()).unwrap();
    let main = |path: &Path| {
        let mut value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path.join("athlete.ath.json")).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("database_revision");
        value
    };
    assert_eq!(main(&left), main(&right));
}

#[test]
fn a_recording_arrives_with_every_reading() {
    let folder = maintenance_support::temporary_dir("ath-sync-recording-");
    let (mut host, mut device) = two_copies(&folder);
    let since = host.database_revision().unwrap();
    let receipt = json!({ "timestamp_text": START, "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" });
    let source = decode(
        RecordType::Source,
        json!({ "source_type": "wearable", "data_writer": "Example bike computer", "data_route": "fit_file" }),
    );
    let recording = decode(
        RecordType::DeviceRecording,
        json!({ "source_id": SOURCE, "received_at": START, "received_at_basis": "import_time", "quantity": "power",
            "unit": "W", "reading_kind": "instant", "start_at": START, "end_at": START, "input_start_timestamp": receipt,
            "window_ms": 1, "reading_count": 0, "blocks": [] }),
    );
    let readings: Vec<Reading> = (0..7_200u64)
        .map(|second| Reading {
            offset_ms: second * 1000,
            value: ReadingValue::Number(200.0 + (second % 50) as f64),
            duration_ms: None,
        })
        .collect();
    host.apply(Changes {
        creates: vec![
            NewRecord { record_id: Some(SOURCE.into()), ..NewRecord::new(source, RecordActor::Athlete) },
            NewRecord { record_id: Some(POWER.into()), ..NewRecord::new(recording, RecordActor::Athlete) },
        ],
        recording_readings: vec![RecordingReadings { record_id: POWER.into(), readings: readings.clone() }],
        ..Changes::default()
    })
    .unwrap();
    let pulled = partial(&host, &folder, "pull", records_changed_since(&host, since).unwrap().unwrap());
    merge_changes(&mut device, &pulled, &OnConflict::Hold).unwrap();
    assert_eq!(device.recording_readings(POWER, None).unwrap(), readings);
}
