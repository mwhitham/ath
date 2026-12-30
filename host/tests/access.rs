//! Data categories on the host (3.2.0 spec section 4, D339–D348), with invented
//! records. Each of the seven gaps of issue 76 has a test here that failed on
//! 3.1.0.

mod support;

use athleticstandard::model::{Reading, ReadingValue, RecordActor, RecordData, RecordType};
use athleticstandard::store::recording::RecordingReadings;
use athleticstandard::store::{Changes, NewRecord};
use serde_json::{json, Value};
use support::*;

const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-00000000a001";
const WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000a002";
const WORKOUT_HEART: &str = "01890f3e-e7d3-7cc0-88c8-00000000a003";
const DAY_HEART: &str = "01890f3e-e7d3-7cc0-88c8-00000000a004";
const ROUTE: &str = "01890f3e-e7d3-7cc0-88c8-00000000a005";
const HRV: &str = "01890f3e-e7d3-7cc0-88c8-00000000a006";
const CALCULATION: &str = "01890f3e-e7d3-7cc0-88c8-00000000a007";
const JOURNAL: &str = "01890f3e-e7d3-7cc0-88c8-00000000a008";
const ILLNESS: &str = "01890f3e-e7d3-7cc0-88c8-00000000a009";
const TRAINING_APP: &str = "training-app";

fn directory_host() -> Host {
    host(config(&temporary("ath-host-access-"), Mode::Directory, &key_server()))
}

fn create_athlete(host: &Host, owner: &str) -> String {
    let reply = call("POST", &format!("{}/v1/athletes", host.url), owner, Some(json!({})), None);
    assert_eq!(reply.status, 201, "{}", reply.json);
    reply.json["athlete_id"].as_str().unwrap().to_string()
}

fn url(host: &Host, id: &str, rest: &str) -> String {
    format!("{}/v1/athletes/{id}{rest}", host.url)
}

fn receipt(at: &str) -> Value {
    json!({ "timestamp_text": at, "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" })
}

fn days_ago(days: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::days(days)).format("%Y-%m-%dT07:00:00.000Z").to_string()
}

fn data(record_type: RecordType, value: Value) -> RecordData {
    RecordData::decode(record_type, &athleticstandard::json::parse(&value.to_string()).unwrap())
        .unwrap_or_else(|error| panic!("{record_type}: {error}"))
}

fn create(record_id: &str, record_type: RecordType, value: Value) -> NewRecord {
    NewRecord {
        record_id: Some(record_id.to_string()),
        ..NewRecord::new(data(record_type, value), RecordActor::Athlete)
    }
}

fn heart_readings(record_id: &str) -> RecordingReadings {
    RecordingReadings {
        record_id: record_id.to_string(),
        readings: (0..10)
            .map(|second| Reading { offset_ms: second * 1000, value: ReadingValue::Number(120.0), duration_ms: None })
            .collect(),
    }
}

/// An athlete's record with a workout that carries location in free text,
/// supplied fields, and an extension; a workout heart-rate recording; an all-day
/// heart-rate recording; a route; an HRV value with a saved calculation; a
/// journal answer; and an illness report. Every value is invented.
fn seeded(host: &Host, owner: &str) -> String {
    let id = create_athlete(host, owner);
    let start = days_ago(3);
    let end = start.replace("T07:00", "T08:00");
    let recording = |record_id: &str, quantity: &str, unit: &str, workout: Option<&str>| {
        let mut value = json!({
            "source_id": SOURCE, "received_at": end, "received_at_basis": "import_time",
            "quantity": quantity, "unit": unit, "reading_kind": "instant", "start_at": start, "end_at": start,
            "input_start_timestamp": receipt(&start), "window_ms": 1, "reading_count": 0, "blocks": [] });
        if let Some(workout) = workout {
            value["workout_session_id"] = json!(workout);
        }
        create(record_id, RecordType::DeviceRecording, value)
    };
    let mut workout = create(
        WORKOUT,
        RecordType::WorkoutSession,
        json!({
            "source_id": SOURCE, "received_at": end, "received_at_basis": "import_time",
            "supplied_fields": { "start_place": "SECRET-SUPPLIED home street" },
            "start_at": start, "end_at": end,
            "input_start_timestamp": receipt(&start), "input_end_timestamp": receipt(&end),
            "activity_type": "Running", "description": "SECRET-TEXT easy loop past my house",
            "source_reported_summaries": [{ "standard_value": 10000, "standard_unit": "m", "input_value": 10, "input_unit": "km", "summary_type": "distance" }],
            "sport": "running", "machine": "none" }),
    );
    let mut extensions = athleticstandard::json::JsonObject::new();
    extensions.0.insert("com.example.tracker/home".into(), json!("SECRET-EXTENSION 46.1,7.1"));
    workout.extensions = Some(extensions);
    let creates = vec![
        create(
            SOURCE,
            RecordType::Source,
            json!({ "source_type": "wearable", "data_writer": "Invented Watch", "data_route": "invented_route" }),
        ),
        workout,
        recording(WORKOUT_HEART, "heart_rate", "bpm", Some(WORKOUT)),
        recording(DAY_HEART, "heart_rate", "bpm", None),
        recording(ROUTE, "position", "deg", Some(WORKOUT)),
        create(
            HRV,
            RecordType::PointMeasurement,
            json!({
            "source_id": SOURCE, "received_at": end, "received_at_basis": "import_time", "quantity": "hrv_rmssd",
            "recorded_at": start, "input_timestamp": receipt(&start),
            "value": { "standard_value": 61.5, "standard_unit": "ms", "input_value": 61.5, "input_unit": "ms" } }),
        ),
        create(
            CALCULATION,
            RecordType::CalculationResult,
            json!({
            "authorship": { "author": { "author_type": "tool", "tool": "ath", "tool_version": "3.2.0", "calculation_version": "baseline-v1" },
                "authored_at": end, "evidence": [{ "record_id": HRV, "revision": 1 }], "content_version": 1, "status": "active" },
            "calculation": "baseline", "method": "baseline-v1", "parameters": [], "period_start": &start[..10], "period_end": &start[..10],
            "results": [{ "name": "mean", "value": 61.5, "unit": "ms" }] }),
        ),
        create(
            JOURNAL,
            RecordType::AthleteReport,
            json!({
            "report_type": "stress", "reported_at": end, "input_reported_at": receipt(&end), "reported_via": "text",
            "note": "SECRET-JOURNAL Practice breathwork?: yes" }),
        ),
        create(
            ILLNESS,
            RecordType::AthleteReport,
            json!({
            "report_type": "illness", "reported_at": end, "input_reported_at": receipt(&end), "reported_via": "text",
            "note": "SECRET-JOURNAL Feeling sick or unwell?: yes" }),
        ),
    ];
    let recordings = vec![
        heart_readings(WORKOUT_HEART),
        heart_readings(DAY_HEART),
        RecordingReadings {
            record_id: ROUTE.into(),
            readings: (0..10)
                .map(|second| Reading {
                    offset_ms: second * 1000,
                    value: ReadingValue::Position(46.1, 7.1),
                    duration_ms: None,
                })
                .collect(),
        },
    ];
    runtime()
        .block_on(host.state.storage.write(&id, None, move |store, _| {
            store.apply(Changes {
                creates: creates.clone(),
                recording_readings: recordings.clone(),
                ..Changes::default()
            })
        }))
        .unwrap();
    id
}

/// Offer `body` to a coach and accept it; returns the coach's token and grant ID.
fn grant(host: &Host, id: &str, owner: &str, coach: &str, body: Value) -> (String, String) {
    let mut body = body;
    body["client_id"] = json!(COACH_APP);
    let offer = call("POST", &url(host, id, "/grant-offers"), owner, Some(body), None);
    assert_eq!(offer.status, 201, "{}", offer.json);
    let token = token(coach, COACH_APP);
    let accepted = call(
        "POST",
        &format!("{}/v1/grant-offers/accept", host.url),
        &token,
        Some(json!({ "code": offer.json["code"] })),
        None,
    );
    assert_eq!(accepted.status, 200, "{}", accepted.json);
    (token, accepted.json["grant"]["grant_id"].as_str().unwrap().to_string())
}

fn read(category: &str, detail: &str) -> Value {
    json!({ "category": category, "detail": detail, "operations": ["read"] })
}

// ---- The seven gaps --------------------------------------------------------------------

/// Gap 1: `read_workout_details` read every device recording, not only those of a
/// workout.
#[test]
fn gap_1_workout_details_reach_only_workout_recordings() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let (coach, _) = grant(&host, &id, &owner, "coach-1", json!({ "permissions": ["read_workout_details"] }));
    let workout = call("GET", &url(&host, &id, &format!("/recordings/{WORKOUT_HEART}")), &coach, None, None);
    assert_eq!(workout.status, 200, "{}", workout.json);
    let all_day = call("GET", &url(&host, &id, &format!("/recordings/{DAY_HEART}")), &coach, None, None);
    assert_eq!(all_day.status, 403, "{}", all_day.json);
    let route = call("GET", &url(&host, &id, &format!("/recordings/{ROUTE}")), &coach, None, None);
    assert_eq!(route.status, 403, "a route needs location");
}

/// Gaps 2 and 3: location and other values in free text, supplied fields, and
/// extensions reached a coach without `read_gps_routes`.
#[test]
fn gaps_2_and_3_free_text_supplied_fields_and_extensions_stay_hidden() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let (coach, _) = grant(&host, &id, &owner, "coach-1", json!({ "permissions": ["read_workout_details"] }));
    let detail = call("GET", &url(&host, &id, &format!("/workouts/{WORKOUT}")), &coach, None, None);
    assert_eq!(detail.status, 200, "{}", detail.json);
    let text = detail.json.to_string();
    assert!(!text.contains("SECRET"), "{text}");
    assert_eq!(detail.json["record"]["data"]["source_reported_summaries"][0]["summary_type"], "distance");
    let shared = call("GET", &url(&host, &id, "/shared/records"), &coach, None, None);
    assert_eq!(shared.status, 200, "{}", shared.json);
    assert!(!shared.json.to_string().contains("SECRET"));
}

/// Gap 4: a saved calculation under `read_training_setup` carried results built
/// from HRV the coach had no permission for.
#[test]
fn gap_4_a_saved_calculation_needs_its_inputs() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let (coach, _) = grant(&host, &id, &owner, "coach-1", json!({ "permissions": ["read_training_setup"] }));
    let setup = call("GET", &url(&host, &id, "/training-setup"), &coach, None, None);
    assert_eq!(setup.status, 200, "{}", setup.json);
    assert!(!setup.json.to_string().contains(CALCULATION), "{}", setup.json);
    let (with_heart, _) = grant(
        &host,
        &id,
        &owner,
        "coach-2",
        json!({ "permissions": ["read_training_setup"], "access": [read("daily_heart", "summary")] }),
    );
    let setup = call("GET", &url(&host, &id, "/training-setup"), &with_heart, None, None);
    assert!(setup.json.to_string().contains(CALCULATION), "{}", setup.json);
}

/// Gap 5: journal answers were free text that any report permission reached.
#[test]
fn gap_5_journal_answers_are_personal_notes() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let (coach, _) = grant(
        &host,
        &id,
        &owner,
        "coach-1",
        json!({ "access": [read("mood_and_stress_reports", "summary"), read("injury_illness", "detail")] }),
    );
    let shared = call("GET", &url(&host, &id, "/shared/records?record_type=athlete_report"), &coach, None, None);
    assert_eq!(shared.status, 200, "{}", shared.json);
    let records = shared.json["records"].as_array().unwrap();
    let ids: Vec<&str> = records.iter().map(|record| record["record_id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec![ILLNESS], "the illness report shows; the journal answer does not");
    assert!(!shared.json.to_string().contains("SECRET-JOURNAL"));
}

/// Gap 6: a grant had no data window and no end date.
#[test]
fn gap_6_windows_and_end_dates() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let tomorrow = (chrono::Utc::now() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
    let mut future = read("completed_workouts", "summary");
    future["window_start"] = json!(tomorrow);
    let (late, _) = grant(&host, &id, &owner, "coach-1", json!({ "access": [future] }));
    let page = call("GET", &url(&host, &id, "/workouts"), &late, None, None);
    assert_eq!(page.status, 200, "{}", page.json);
    assert!(page.json["workouts"].as_array().unwrap().is_empty(), "the workout is before the window");

    let (now_coach, grant_id) =
        grant(&host, &id, &owner, "coach-2", json!({ "access": [read("completed_workouts", "summary")] }));
    let page = call("GET", &url(&host, &id, "/workouts"), &now_coach, None, None);
    assert_eq!(page.json["workouts"].as_array().unwrap().len(), 1, "the default window is the last 90 days");
    // The grant's end date passes: the next request finds nothing.
    let past = (chrono::Utc::now() - chrono::Duration::minutes(1)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let directory = host.state.directory.clone();
    let access = vec![serde_json::from_value(read("completed_workouts", "summary")).unwrap()];
    assert!(runtime().block_on(directory.set_access(&id, &grant_id, &access, Some(&past))).unwrap());
    assert_eq!(call("GET", &url(&host, &id, "/workouts"), &now_coach, None, None).status, 404);
    // An offer cannot end in the past.
    let ended = call(
        "POST",
        &url(&host, &id, "/grant-offers"),
        &owner,
        Some(json!({ "access": [read("completed_workouts", "summary")], "ends_at": past, "client_id": COACH_APP })),
        None,
    );
    assert_eq!(ended.status, 400, "{}", ended.json);
}

/// Gap 7: SPEC.md section 9 and the hosting guide described coach access
/// differently from the code. SPEC.md and the host pages now name the categories,
/// and the upgrade page gives the conversion of each 3.0.0 permission name.
#[test]
fn gap_7_the_documents_describe_the_categories() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let read = |path: &str| {
        std::fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
    };
    let spec = read("SPEC.md");
    assert!(
        spec.contains("ath.fit/docs/reference/format/data-categories"),
        "SPEC.md does not point to the category list"
    );
    let upgrade = read("docs/developers/host/upgrade-a-host.mdx");
    for (path, page) in [
        (
            "docs/developers/host/share-with-coaches-and-apps.mdx",
            read("docs/developers/host/share-with-coaches-and-apps.mdx"),
        ),
        ("docs/developers/host/review-access.mdx", read("docs/developers/host/review-access.mdx")),
        ("docs/developers/host/upgrade-a-host.mdx", upgrade.clone()),
    ] {
        assert!(page.contains("](/reference/format/data-categories)"), "{path} does not link to the category list");
    }
    // Each old name is an item such as "- `add_coach_notes`, add:", with one
    // nested item per converted category, such as "  - `coaching_notes` at `summary`".
    let lines: Vec<&str> = upgrade.lines().collect();
    for name in athleticstandard::access::LEGACY_PERMISSIONS {
        let converted = athleticstandard::access::legacy_permission(name).unwrap();
        let start = lines
            .iter()
            .position(|line| line.starts_with(&format!("- `{name}`, ")))
            .unwrap_or_else(|| panic!("docs/developers/host/upgrade-a-host.mdx has no conversion item for {name}"));
        let mut operations: Vec<String> =
            converted.iter().flat_map(|permission| permission.operations.iter().map(ToString::to_string)).collect();
        operations.dedup();
        assert_eq!(lines[start], format!("- `{name}`, {}:", operations.join(" and ")), "{name}");
        let nested: Vec<&str> =
            lines[start + 1..].iter().take_while(|line| line.starts_with("  - ")).copied().collect();
        assert_eq!(nested.len(), converted.len(), "{name}: {nested:?}");
        for permission in converted {
            let item = format!("  - `{}` at `{}`", permission.category, permission.detail);
            assert!(nested.iter().any(|line| line.starts_with(&item)), "{name}: no {item:?} in {nested:?}");
        }
    }
}

// ---- Conversion ----------------------------------------------------------------------

/// A directory written before 3.2.0 converts every grant with the same reach,
/// and every connected app becomes a main app (D339, D343).
#[test]
fn existing_grants_convert_with_the_same_reach() {
    let folder = temporary("ath-host-directory-");
    let path = folder.join("directory.sqlite");
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute_batch(include_str!("fixtures/directory-3-1-0.sql")).unwrap();
    }
    let db = ath_host::db::Db::open_local(&path).unwrap();
    let directory = runtime().block_on(ath_host::directory::Directory::open(db)).unwrap();
    assert_eq!(runtime().block_on(directory.step()).unwrap(), ath_host::directory::DIRECTORY_STEP);
    let resource = "ath_0123456789abcdef0123456789abcdef";
    let grants = runtime().block_on(directory.grants_for_athlete(resource)).unwrap();
    assert_eq!(grants.len(), 1);
    let names: Vec<&str> = grants[0].permissions.iter().map(|permission| permission.as_str()).collect();
    assert_eq!(names, ["read_workout_summaries", "read_workout_details", "read_gps_routes", "add_coach_notes"]);
    let expected = athleticstandard::access::convert_legacy(&names).unwrap();
    assert_eq!(grants[0].access, expected);
    assert!(grants[0].access.iter().all(|permission| permission.window_start.is_none()), "all history");
    let apps = runtime().block_on(directory.apps(resource)).unwrap();
    assert!(apps.iter().all(|app| app.main), "every connected app keeps the whole record");
    // Every app listed before step 3 made its row with its own request.
    assert!(!apps.is_empty());
    assert!(apps.iter().all(|app| app.first_used_at.as_deref() == Some(app.connected_at.as_str())), "{apps:?}");
    // Opening again changes nothing.
    drop(directory);
    let db = ath_host::db::Db::open_local(&path).unwrap();
    let directory = runtime().block_on(ath_host::directory::Directory::open(db)).unwrap();
    assert_eq!(runtime().block_on(directory.grants_for_athlete(resource)).unwrap()[0].access, expected);
}

// ---- Coaches -------------------------------------------------------------------------

#[test]
fn a_coach_changes_and_withdraws_only_their_own_records_and_the_athlete_is_told() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let notes = json!({ "category": "coaching_notes", "detail": "summary", "operations": ["read", "add", "change"] });
    let (coach, _) = grant(&host, &id, &owner, "coach-1", json!({ "access": [notes.clone()] }));
    let (other, _) = grant(&host, &id, &owner, "coach-2", json!({ "access": [notes] }));
    let added = call(
        "POST",
        &url(&host, &id, "/shared/records"),
        &coach,
        Some(json!({ "record_type": "coaching_note", "data": { "note": "Easy week." } })),
        Some("n-1"),
    );
    assert_eq!(added.status, 201, "{}", added.json);
    let note_id = added.json["records"][0]["record_id"].as_str().unwrap().to_string();
    let changed = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{note_id}/corrections")),
        &coach,
        Some(json!({ "expected_revision": 1, "data": { "note": "Easy week, then a test." } })),
        Some("n-2"),
    );
    assert_eq!(changed.status, 200, "{}", changed.json);
    let theirs = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{note_id}/corrections")),
        &other,
        Some(json!({ "expected_revision": 2, "data": { "note": "Not mine." } })),
        Some("o-1"),
    );
    assert_eq!(theirs.status, 403, "{}", theirs.json);
    // The other coach sees the note without its author's name.
    let seen = call("GET", &url(&host, &id, &format!("/shared/records/{note_id}")), &other, None, None);
    assert_eq!(seen.status, 200, "{}", seen.json);
    assert!(seen.json["record"]["data"]["authorship"]["author"].get("coach").is_none(), "{}", seen.json);
    let withdrawn = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{note_id}/withdrawal")),
        &coach,
        Some(json!({ "expected_revision": 2 })),
        Some("n-3"),
    );
    assert_eq!(withdrawn.status, 200, "{}", withdrawn.json);
    let mine = call("GET", &url(&host, &id, &format!("/shared/records/{note_id}")), &coach, None, None);
    assert_eq!(mine.json["revisions"].as_array().unwrap().len(), 3, "every version is kept");
    assert_eq!(mine.json["record"]["data"]["authorship"]["status"], "cancelled");
    let notices = call("GET", &url(&host, &id, "/notices"), &owner, None, None);
    let kinds: Vec<&str> =
        notices.json["notices"].as_array().unwrap().iter().map(|notice| notice["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["coach_withdrew", "coach_changed"]);
    // A coach never touches measured data.
    let measured = call(
        "POST",
        &url(&host, &id, "/shared/records"),
        &coach,
        Some(json!({ "record_type": "athlete_report", "data": report("Not the coach's to write.") })),
        Some("n-4"),
    );
    assert_eq!(measured.status, 403, "{}", measured.json);
}

#[test]
fn reads_are_counted_in_the_access_log_and_the_review_removes_anyone() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let (coach, grant_id) = grant(&host, &id, &owner, "coach-1", json!({ "permissions": ["read_workout_summaries"] }));
    call("GET", &url(&host, &id, "/workouts"), &coach, None, None);
    call("GET", &url(&host, &id, "/workouts"), &coach, None, None);
    let log = call("GET", &url(&host, &id, "/access-log"), &owner, None, None);
    assert_eq!(log.status, 200, "{}", log.json);
    let entries = log.json["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{}", log.json);
    assert_eq!((entries[0]["category"].as_str(), entries[0]["reads"].as_u64()), (Some("completed_workouts"), Some(2)));
    assert_eq!(call("GET", &url(&host, &id, "/access-log"), &coach, None, None).status, 403);

    let review = call("GET", &url(&host, &id, "/access-review"), &owner, None, None);
    assert_eq!(review.status, 200, "{}", review.json);
    assert_eq!(review.json["grants"].as_array().unwrap().len(), 1);
    assert!(review.json["reviewed_at"].is_null());
    let summary = call("GET", &url(&host, &id, ""), &owner, None, None);
    assert_eq!(summary.json["access_review_due_at"], review.json["due_at"]);
    let done =
        call("POST", &url(&host, &id, "/access-review"), &owner, Some(json!({ "revoke_grants": [grant_id] })), None);
    assert_eq!(done.status, 200, "{}", done.json);
    assert!(done.json["grants"].as_array().unwrap().is_empty());
    assert!(done.json["due_at"].as_str().unwrap() > review.json["due_at"].as_str().unwrap());
    assert_eq!(call("GET", &url(&host, &id, "/workouts"), &coach, None, None).status, 404);
}

#[test]
fn restricted_categories_need_confirmation_and_private_ones_an_end_and_a_person() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let offer = |body: Value| {
        let mut body = body;
        body["client_id"] = json!(COACH_APP);
        call("POST", &url(&host, &id, "/grant-offers"), &owner, Some(body), None)
    };
    let location = read("location", "detail");
    assert_eq!(offer(json!({ "access": [location.clone()] })).status, 422, "restricted needs a confirmation");
    assert_eq!(offer(json!({ "access": [location], "confirm_restricted": ["location"] })).status, 201);
    let menstrual = read("menstrual_cycle", "summary");
    assert_eq!(offer(json!({ "access": [menstrual.clone()] })).status, 422, "private needs an end");
    let mut ending = menstrual;
    ending["ends_at"] =
        json!((chrono::Utc::now() + chrono::Duration::days(30)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    assert_eq!(offer(json!({ "access": [ending.clone()] })).status, 201);
    assert_eq!(offer(json!({ "access": [read("account_identity", "summary")] })).status, 422);
    // Never offered to an app.
    let app = token("athlete-1", TRAINING_APP);
    call("GET", &url(&host, &id, "/access"), &app, None, None);
    let request = call("PUT", &url(&host, &id, "/app-request"), &app, Some(json!({ "access": [ending] })), None);
    assert_eq!(request.status, 422, "{}", request.json);
}

// ---- Apps -----------------------------------------------------------------------------

#[test]
fn an_app_reads_what_the_athlete_approved_and_a_main_app_has_everything() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let app = token("athlete-1", TRAINING_APP);
    let before = call("GET", &url(&host, &id, "/shared/records"), &app, None, None);
    assert_eq!(before.status, 200, "{}", before.json);
    assert!(before.json["records"].as_array().unwrap().is_empty(), "nothing before approval");
    assert_eq!(call("GET", &url(&host, &id, "/records"), &app, None, None).status, 403);
    let freshness = call("GET", &url(&host, &id, "/freshness"), &app, None, None);
    assert_eq!(freshness.status, 200, "{}", freshness.json);

    let asked = json!({ "access": [read("completed_workouts", "summary"), read("daily_heart", "summary")] });
    let request = call("PUT", &url(&host, &id, "/app-request"), &app, Some(asked), None);
    assert_eq!(request.status, 200, "{}", request.json);
    assert_eq!(request.json["requested"].as_array().unwrap().len(), 2);
    // The athlete trims the request to workouts.
    let approved = call(
        "PUT",
        &url(&host, &id, &format!("/apps/{TRAINING_APP}/access")),
        &owner,
        Some(json!({ "access": [read("completed_workouts", "summary")] })),
        None,
    );
    assert_eq!(approved.status, 200, "{}", approved.json);
    let after = call("GET", &url(&host, &id, "/shared/records"), &app, None, None);
    let types: Vec<&str> = after.json["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["record_type"].as_str().unwrap())
        .collect();
    assert_eq!(types, vec!["workout_session"], "{}", after.json);
    let freshness = call("GET", &url(&host, &id, "/freshness"), &app, None, None);
    let categories: Vec<&str> = freshness.json["categories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["category"].as_str().unwrap())
        .collect();
    assert_eq!(categories, vec!["completed_workouts"]);
    assert!(freshness.json["categories"][0]["last_arrived_at"].is_string());
    // An approved app writes only in its categories, with add.
    let note = call(
        "POST",
        &url(&host, &id, "/shared/records"),
        &app,
        Some(json!({ "record_type": "athlete_report", "data": report("From the app.") })),
        Some("a-1"),
    );
    assert_eq!(note.status, 403, "{}", note.json);
    // A main app has everything, and the last main app keeps the mark.
    assert_eq!(call("PUT", &url(&host, &id, &format!("/apps/{TRAINING_APP}/main")), &owner, None, None).status, 200);
    assert_eq!(call("GET", &url(&host, &id, "/records"), &app, None, None).status, 200);
    assert_eq!(call("DELETE", &url(&host, &id, &format!("/apps/{ATHLETE_APP}/main")), &app, None, None).status, 200);
    let last = call("DELETE", &url(&host, &id, &format!("/apps/{TRAINING_APP}/main")), &app, None, None);
    assert_eq!(last.status, 422, "{}", last.json);
}

// ---- Apps approved ahead ---------------------------------------------------------------

/// The entry for `client_id` in the record's app list, as `owner` sees it.
fn listed_app(host: &Host, id: &str, owner: &str, client_id: &str) -> Value {
    let apps = call("GET", &url(host, id, "/apps"), owner, None, None);
    assert_eq!(apps.status, 200, "{}", apps.json);
    apps.json["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|app| app["client_id"] == client_id)
        .cloned()
        .unwrap_or_else(|| panic!("{client_id} is not listed: {}", apps.json))
}

fn make_main(host: &Host, id: &str, caller: &str, client_id: &str) -> Reply {
    call("PUT", &url(host, id, &format!("/apps/{client_id}/main")), caller, None, None)
}

fn approve(host: &Host, id: &str, caller: &str, client_id: &str, access: Value) -> Reply {
    call("PUT", &url(host, id, &format!("/apps/{client_id}/access")), caller, Some(json!({ "access": access })), None)
}

fn code(reply: &Reply) -> (u16, Option<&str>) {
    (reply.status, reply.json["error"]["code"].as_str())
}

/// The athlete marks a new app as a main app from the app they already use,
/// before the new app first opens the record. Its first use gets the whole
/// record, and the list shows it as not used until then.
#[test]
fn an_app_approved_ahead_as_a_main_app_gets_the_whole_record_on_first_use() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let made = make_main(&host, &id, &owner, "phone-app");
    assert_eq!(made.status, 200, "{}", made.json);
    assert_eq!(
        (made.json["main"].as_bool(), made.json["this_app"].as_bool(), made.json["used"].as_bool()),
        (Some(true), Some(false), Some(false)),
        "{}",
        made.json
    );
    assert_eq!(made.json["state"], "connected");
    assert_eq!(made.json["last_used_at"], made.json["connected_at"], "an unused app's last use is when it joined");
    assert_eq!(made.json["connected_at"], made.json["approved_at"]);
    // A second approval moves the approval time and leaves the other two.
    std::thread::sleep(std::time::Duration::from_millis(5));
    let again = make_main(&host, &id, &owner, "phone-app");
    assert!(again.json["approved_at"].as_str() > made.json["approved_at"].as_str(), "{}", again.json);
    assert_eq!(
        (&again.json["connected_at"], &again.json["last_used_at"]),
        (&made.json["connected_at"], &made.json["connected_at"])
    );
    assert_eq!(listed_app(&host, &id, &owner, "phone-app")["used"], false);
    assert_eq!(listed_app(&host, &id, &owner, ATHLETE_APP)["used"], true);
    let review = call("GET", &url(&host, &id, "/access-review"), &owner, None, None);
    let reviewed: Vec<(&str, bool)> = review.json["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|app| (app["client_id"].as_str().unwrap(), app["used"].as_bool().unwrap()))
        .collect();
    assert_eq!(reviewed, vec![(ATHLETE_APP, true), ("phone-app", false)], "{}", review.json);

    // Connecting an unused app again moves its last use with its connection.
    assert_eq!(make_main(&host, &id, &owner, "tablet-app").status, 200);
    assert_eq!(call("DELETE", &url(&host, &id, "/apps/tablet-app"), &owner, None, None).status, 200);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let reconnected = call("PUT", &url(&host, &id, "/apps/tablet-app"), &owner, None, None);
    assert_eq!(reconnected.status, 200, "{}", reconnected.json);
    let tablet = &reconnected.json["app"];
    assert_eq!((tablet["used"].as_bool(), tablet["state"].as_str()), (Some(false), Some("connected")), "{tablet}");
    assert_eq!(tablet["last_used_at"], tablet["connected_at"], "{tablet}");
    assert!(tablet["connected_at"].as_str() > tablet["approved_at"].as_str(), "{tablet}");

    std::thread::sleep(std::time::Duration::from_millis(5));
    let phone = token("athlete-1", "phone-app");
    let export = call("GET", &url(&host, &id, "/export"), &phone, None, None);
    assert_eq!(export.status, 200, "the first use is not app_limited: {}", export.json);
    let summary = call("GET", &url(&host, &id, ""), &phone, None, None);
    assert_eq!(summary.json["role"], "owner", "{}", summary.json);
    let used = listed_app(&host, &id, &owner, "phone-app");
    assert_eq!((used["used"].as_bool(), used["main"].as_bool()), (Some(true), Some(true)), "{used}");
    assert!(used["last_used_at"].as_str() > used["approved_at"].as_str(), "{used}");
}

/// The athlete approves some categories for a new app ahead, and the app's first
/// use reads only those.
#[test]
fn an_app_approved_ahead_for_some_categories_reads_only_those() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let approved = approve(&host, &id, &owner, "rowing-app", json!([read("completed_workouts", "summary")]));
    assert_eq!(approved.status, 200, "{}", approved.json);
    assert_eq!((approved.json["main"].as_bool(), approved.json["used"].as_bool()), (Some(false), Some(false)));
    let rowing = token("athlete-1", "rowing-app");
    let shared = call("GET", &url(&host, &id, "/shared/records"), &rowing, None, None);
    assert_eq!(shared.status, 200, "{}", shared.json);
    let types: Vec<&str> = shared.json["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["record_type"].as_str().unwrap())
        .collect();
    assert_eq!(types, vec!["workout_session"], "{}", shared.json);
    assert_eq!(code(&call("GET", &url(&host, &id, "/export"), &rowing, None, None)), (403, Some("app_limited")));
    assert_eq!(listed_app(&host, &id, &owner, "rowing-app")["used"], true);
}

/// Only the athlete through a main app, or a guardian with control, approves an
/// app ahead.
#[test]
fn only_a_main_app_or_a_guardian_approves_an_app_ahead() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let limited = token("athlete-1", TRAINING_APP);
    assert_eq!(code(&make_main(&host, &id, &limited, "phone-app")), (403, Some("app_limited")));
    let access = json!([read("completed_workouts", "summary")]);
    assert_eq!(code(&approve(&host, &id, &limited, "phone-app", access.clone())), (403, Some("app_limited")));
    let stranger = token("athlete-2", ATHLETE_APP);
    assert_eq!(make_main(&host, &id, &stranger, "phone-app").status, 404);
    assert!(
        !call("GET", &url(&host, &id, "/apps"), &owner, None, None).json.to_string().contains("phone-app"),
        "nothing was listed"
    );

    // A guardian with control approves ahead for a young athlete.
    let birth = (chrono::Utc::now() - chrono::Duration::days(15 * 365)).format("%Y-%m-%d").to_string();
    let invited =
        call("POST", &url(&host, &id, "/guardian-invitations"), &owner, Some(json!({ "birth_date": birth })), None);
    assert_eq!(invited.status, 201, "{}", invited.json);
    let guardian = token("parent-1", ATHLETE_APP);
    let accepted = call(
        "POST",
        &format!("{}/v1/guardian-invitations/accept", host.url),
        &guardian,
        Some(json!({ "code": invited.json["code"] })),
        None,
    );
    assert_eq!(accepted.status, 200, "{}", accepted.json);
    let made = make_main(&host, &id, &guardian, "school-app");
    assert_eq!((made.status, made.json["main"].as_bool()), (200, Some(true)), "{}", made.json);
    assert_eq!(approve(&host, &id, &guardian, "club-app", access).status, 200);
    let school = token("athlete-1", "school-app");
    assert_eq!(call("GET", &url(&host, &id, "/export"), &school, None, None).status, 200);
}

/// The host refuses to approve ahead what it never treats as one of the
/// athlete's apps: a service, the host's own pages, and an app it does not
/// accept sign-ins from.
#[test]
fn approving_ahead_refuses_what_is_not_an_app() {
    let mut config = config(&temporary("ath-host-access-"), Mode::Directory, &key_server());
    config.sign_in.allowed_clients = vec![ATHLETE_APP.into(), "listed-app".into()];
    config.operator = Some(ath_host::config::Operator {
        name: "The test operator".into(),
        contact: "operator@example.org".into(),
        services: vec![ath_host::config::DataService {
            name: "This test machine".into(),
            purpose: "stores the records".into(),
        }],
    });
    config.connector = Some(ath_host::config::ConnectorConfig {
        pages_client_id: PAGES_APP.into(),
        pages_client_secret_env: None,
        computer_client_id: Some(COMPUTER_APP.into()),
        scopes: ath_host::config::ConnectorConfig::default_scopes(),
        test_photo_server: None,
    });
    let host = host(config);
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let access = json!([read("completed_workouts", "summary")]);
    let owned = |reply: Reply| (reply.status, reply.json["error"]["code"].as_str().unwrap_or_default().to_string());
    let both = |client: &str| {
        (owned(make_main(&host, &id, &owner, client)), owned(approve(&host, &id, &owner, client, access.clone())))
    };
    let refused = (422, "refused".to_string());
    let not_found = (404, "not_found".to_string());
    assert_eq!(both(SERVICE_APP), (refused.clone(), refused.clone()));
    let service = make_main(&host, &id, &owner, SERVICE_APP);
    assert!(service.json["error"]["message"].as_str().unwrap().contains("is a service"), "{}", service.json);
    assert_eq!(both(PAGES_APP), (refused.clone(), refused));
    assert_eq!(both("unlisted-app"), (not_found.clone(), not_found.clone()));
    let unlisted = make_main(&host, &id, &owner, "unlisted-app");
    assert!(unlisted.json["error"]["message"].as_str().unwrap().contains("does not accept"), "{}", unlisted.json);
    let listed = call("GET", &url(&host, &id, "/apps"), &owner, None, None);
    assert_eq!(listed.json["apps"].as_array().unwrap().len(), 1, "only the athlete's own app: {}", listed.json);
    // An app the host accepts is approved ahead.
    let made = make_main(&host, &id, &owner, "listed-app");
    assert_eq!((made.status, made.json["used"].as_bool()), (200, Some(false)), "{}", made.json);
}

/// Most hosts accept sign-ins from any app, so `allowed_clients` is empty. On
/// such a host the format check alone refuses text that cannot be a client ID:
/// too long, with a control character, or with a space at either end. An ID of
/// the longest length is still accepted.
#[test]
fn approving_ahead_refuses_text_that_cannot_be_a_client_id() {
    let host = directory_host();
    assert!(host.state.config.sign_in.allowed_clients.is_empty(), "this host accepts any app");
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let access = json!([read("completed_workouts", "summary")]);
    let limit = ath_host::directory::CLIENT_ID_LIMIT;
    let long = "a".repeat(limit + 1);
    for malformed in ["%20spaced-app", "spaced-app%20", "control%01app", "tab%09app", long.as_str()] {
        for reply in [make_main(&host, &id, &owner, malformed), approve(&host, &id, &owner, malformed, access.clone())]
        {
            assert_eq!(code(&reply), (404, Some("not_found")), "{malformed}: {}", reply.json);
            let message = reply.json["error"]["message"].as_str().unwrap();
            assert!(message.contains("No app can have this client ID"), "{malformed}: {message}");
        }
    }
    let listed = call("GET", &url(&host, &id, "/apps"), &owner, None, None);
    assert_eq!(listed.json["apps"].as_array().unwrap().len(), 1, "only the athlete's own app: {}", listed.json);

    let longest = "a".repeat(limit);
    let made = make_main(&host, &id, &owner, &longest);
    assert_eq!(made.status, 200, "{}", made.json);
    assert_eq!((made.json["client_id"].as_str(), made.json["used"].as_bool()), (Some(longest.as_str()), Some(false)));
}

/// A main app approved ahead may never sign in, for example when its client ID
/// was mistyped, so it never counts as the athlete's last way in (D270, D343).
#[test]
fn an_app_approved_ahead_never_counts_as_the_last_way_in() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    assert_eq!(make_main(&host, &id, &owner, "mistyped-app").status, 200);
    let unmark = call("DELETE", &url(&host, &id, &format!("/apps/{ATHLETE_APP}/main")), &owner, None, None);
    assert_eq!(code(&unmark), (422, Some("refused")), "{}", unmark.json);
    assert!(unmark.json["error"]["message"].as_str().unwrap().contains("has used this record"), "{}", unmark.json);
    let disconnect = call("DELETE", &url(&host, &id, &format!("/apps/{ATHLETE_APP}")), &owner, None, None);
    assert_eq!(code(&disconnect), (422, Some("refused")), "{}", disconnect.json);
    let message = disconnect.json["error"]["message"].as_str().unwrap();
    assert!(message.contains("has used this record") && message.contains("before disconnecting"), "{message}");
    let review = call(
        "POST",
        &url(&host, &id, "/access-review"),
        &owner,
        Some(json!({ "disconnect_apps": [ATHLETE_APP] })),
        None,
    );
    assert_eq!(code(&review), (422, Some("refused")), "{}", review.json);
    assert_eq!(call("GET", &url(&host, &id, "/export"), &owner, None, None).status, 200, "the athlete keeps a way in");

    // An unused main app's mark and connection go freely.
    assert_eq!(make_main(&host, &id, &owner, "spare-app").status, 200);
    let spare = call("DELETE", &url(&host, &id, "/apps/spare-app"), &owner, None, None);
    assert_eq!(spare.status, 200, "{}", spare.json);
    let unmarked = call("DELETE", &url(&host, &id, "/apps/mistyped-app/main"), &owner, None, None);
    assert_eq!((unmarked.status, unmarked.json["main"].as_bool()), (200, Some(false)), "{}", unmarked.json);
    let gone = call("DELETE", &url(&host, &id, "/apps/mistyped-app"), &owner, None, None);
    assert_eq!(gone.status, 200, "{}", gone.json);
    // A disconnected app that is not a main app is connected again first.
    let again = make_main(&host, &id, &owner, "mistyped-app");
    assert_eq!(code(&again), (422, Some("refused")), "{}", again.json);
    assert!(again.json["error"]["message"].as_str().unwrap().contains("disconnected"), "{}", again.json);
    // A disconnected main app is answered unchanged, and stays disconnected.
    let spare_again = make_main(&host, &id, &owner, "spare-app");
    assert_eq!(spare_again.status, 200, "{}", spare_again.json);
    assert_eq!(
        (spare_again.json["main"].as_bool(), spare_again.json["state"].as_str()),
        (Some(true), Some("disconnected")),
        "{}",
        spare_again.json
    );
    assert_eq!(spare_again.json["approved_at"], spare.json["app"]["approved_at"], "nothing changed");

    // Once a second main app has used the record, the first one's mark can go.
    assert_eq!(make_main(&host, &id, &owner, TRAINING_APP).status, 200);
    let still = call("DELETE", &url(&host, &id, &format!("/apps/{ATHLETE_APP}/main")), &owner, None, None);
    assert_eq!(still.status, 422, "{}", still.json);
    let training = token("athlete-1", TRAINING_APP);
    assert_eq!(call("GET", &url(&host, &id, ""), &training, None, None).status, 200);
    let removed = call("DELETE", &url(&host, &id, &format!("/apps/{ATHLETE_APP}/main")), &training, None, None);
    assert_eq!((removed.status, removed.json["main"].as_bool()), (200, Some(false)), "{}", removed.json);
}

/// A record lists at most a fixed number of apps that have never used it, so a
/// controller cannot fill the directory with client IDs no app signs in with.
#[test]
fn a_record_lists_a_limited_number_of_apps_that_have_not_used_it() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let limit = ath_host::directory::UNUSED_APPS_PER_RECORD;
    let access = json!([read("completed_workouts", "summary")]);
    for number in 0..limit {
        let client = format!("waiting-app-{number}");
        let reply = if number % 2 == 0 {
            make_main(&host, &id, &owner, &client)
        } else {
            approve(&host, &id, &owner, &client, access.clone())
        };
        assert_eq!(reply.status, 200, "{client}: {}", reply.json);
    }
    let over = make_main(&host, &id, &owner, "one-more-app");
    assert_eq!(code(&over), (422, Some("refused")), "{}", over.json);
    assert!(over.json["error"]["message"].as_str().unwrap().contains(&limit.to_string()), "{}", over.json);
    assert_eq!(code(&approve(&host, &id, &owner, "one-more-app", access.clone())), (422, Some("refused")));
    // A listed app can still be changed.
    assert_eq!(make_main(&host, &id, &owner, "waiting-app-1").status, 200);
    // A disconnected app that never used the record still counts.
    assert_eq!(call("DELETE", &url(&host, &id, "/apps/waiting-app-0"), &owner, None, None).status, 200);
    assert_eq!(make_main(&host, &id, &owner, "one-more-app").status, 422);
    // An app that uses the record no longer counts.
    let waiting = token("athlete-1", "waiting-app-2");
    assert_eq!(call("GET", &url(&host, &id, ""), &waiting, None, None).status, 200);
    let now_room = make_main(&host, &id, &owner, "one-more-app");
    assert_eq!(now_room.status, 200, "{}", now_room.json);
    // Apps that sign in themselves are never limited.
    let own = token("athlete-1", "another-own-app");
    assert_eq!(call("GET", &url(&host, &id, ""), &own, None, None).status, 200);
}

/// An approval ahead and the app's own first request can make the app's row at
/// the same moment. In either order, the app ends as a main app that has used
/// the record.
#[test]
fn an_approval_ahead_at_the_moment_of_the_apps_first_use_ends_main_and_used() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let directory = &host.state.directory;
    // The app's own request makes the row first, as a limited app.
    let standing = runtime().block_on(directory.app_standing(&id, "first-app")).unwrap();
    assert!(matches!(standing, ath_host::directory::AppStanding::Limited(_)));
    let changed = runtime().block_on(directory.set_app_main(&id, "first-app", true)).unwrap();
    let ath_host::directory::MainChange::Done(app) = changed else { panic!("not marked") };
    assert!(app.main && app.used(), "{app:?}");
    // The approval makes the row first.
    let changed = runtime().block_on(directory.set_app_main(&id, "second-app", true)).unwrap();
    let ath_host::directory::MainChange::Done(app) = changed else { panic!("not marked") };
    assert!(app.main && !app.used(), "{app:?}");
    let standing = runtime().block_on(directory.app_standing(&id, "second-app")).unwrap();
    let ath_host::directory::AppStanding::Main(app) = standing else { panic!("not a main app") };
    assert!(app.used(), "{app:?}");
    assert!(runtime().block_on(directory.app(&id, "second-app")).unwrap().unwrap().used());

    // Both at once, over the API, several times.
    for round in 0..8 {
        let client = format!("racing-app-{round}");
        let app_token = token("athlete-1", &client);
        let (approval_url, record_url) = (url(&host, &id, &format!("/apps/{client}/main")), url(&host, &id, ""));
        let approval = {
            let owner = owner.clone();
            std::thread::spawn(move || call("PUT", &approval_url, &owner, None, None).status)
        };
        let first_use = std::thread::spawn(move || call("GET", &record_url, &app_token, None, None).status);
        assert_eq!((approval.join().unwrap(), first_use.join().unwrap()), (200, 200), "{client}");
        let app = listed_app(&host, &id, &owner, &client);
        assert_eq!((app["main"].as_bool(), app["used"].as_bool()), (Some(true), Some(true)), "{app}");
    }
}

/// An app that cannot read a part of the profile keeps it when it changes the
/// profile, and cannot change it (D374).
#[test]
fn an_apps_change_keeps_the_profile_parts_it_cannot_read() {
    const PROFILE: &str = "01890f3e-e7d3-7cc0-88c8-00000000a0f1";
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let profile = json!({
        "display_units": "metric",
        "equipment": [{ "name": "dumbbells", "place": "home" }],
        "training_schedule": { "days_per_week": 4, "note": "SECRET-NOTE mornings" },
        "nutrition": { "foods_avoided": ["mushrooms"], "food_allergies": ["SECRET-ALLERGY peanuts"] }
    });
    let creates = vec![create(PROFILE, RecordType::AthleteProfile, profile)];
    runtime()
        .block_on(
            host.state.storage.write(&id, None, move |store, _| {
                store.apply(Changes { creates: creates.clone(), ..Changes::default() })
            }),
        )
        .unwrap();

    let app = token("athlete-1", TRAINING_APP);
    let basics = json!({ "category": "profile_basics", "detail": "summary", "operations": ["read", "change"] });
    let access = json!({ "access": [basics, read("nutrition", "summary")] });
    assert_eq!(call("PUT", &url(&host, &id, "/app-request"), &app, Some(access.clone()), None).status, 200);
    let approved = call("PUT", &url(&host, &id, &format!("/apps/{TRAINING_APP}/access")), &owner, Some(access), None);
    assert_eq!(approved.status, 200, "{}", approved.json);

    let seen = call("GET", &url(&host, &id, &format!("/shared/records/{PROFILE}")), &app, None, None);
    assert_eq!(seen.status, 200, "{}", seen.json);
    assert!(!seen.json.to_string().contains("SECRET"), "{}", seen.json);
    let mut data = seen.json["record"]["data"].clone();
    assert!(data["nutrition"].get("food_allergies").is_none(), "{data}");
    data["display_units"] = json!("imperial");
    let changed = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{PROFILE}/corrections")),
        &app,
        Some(json!({ "expected_revision": 1, "data": data.clone() })),
        Some("c-1"),
    );
    assert_eq!(changed.status, 200, "{}", changed.json);
    let full = call("GET", &url(&host, &id, &format!("/records/{PROFILE}")), &owner, None, None);
    let text = full.json.to_string();
    assert!(text.contains("imperial") && text.contains("SECRET-ALLERGY") && text.contains("SECRET-NOTE"), "{text}");

    let mut allergy = data;
    allergy["nutrition"]["food_allergies"] = json!(["shellfish"]);
    let refused = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{PROFILE}/corrections")),
        &app,
        Some(json!({ "expected_revision": 2, "data": allergy })),
        Some("c-2"),
    );
    assert_eq!(refused.status, 403, "{}", refused.json);
}

/// An app's correction with a misspelled field, or a value of the wrong kind
/// where an object or a list belongs, is invalid data, not a permission problem.
/// The host says so and changes nothing.
#[test]
fn an_apps_correction_with_a_misspelled_field_is_invalid() {
    const PROFILE: &str = "01890f3e-e7d3-7cc0-88c8-00000000a0f4";
    const MEAL: &str = "01890f3e-e7d3-7cc0-88c8-00000000a0f5";
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let at = days_ago(1);
    let profile = json!({
        "display_units": "metric",
        "training_schedule": { "days_per_week": 4 },
        "nutrition": { "foods_avoided": ["mushrooms"] }
    });
    let meal = json!({
        "reported_at": at, "input_reported_at": receipt(&at), "reported_via": "text",
        "athlete_description": "two eggs", "reported_items": [{ "food_description": "eggs", "amount": 2, "amount_unit": "count" }] });
    let creates =
        vec![create(PROFILE, RecordType::AthleteProfile, profile), create(MEAL, RecordType::NutritionEntry, meal)];
    runtime()
        .block_on(
            host.state.storage.write(&id, None, move |store, _| {
                store.apply(Changes { creates: creates.clone(), ..Changes::default() })
            }),
        )
        .unwrap();

    let app = token("athlete-1", TRAINING_APP);
    let change =
        |category: &str| json!({ "category": category, "detail": "summary", "operations": ["read", "change"] });
    let access = json!({ "access": [change("profile_basics"), change("nutrition")] });
    assert_eq!(call("PUT", &url(&host, &id, "/app-request"), &app, Some(access.clone()), None).status, 200);
    let approved = call("PUT", &url(&host, &id, &format!("/apps/{TRAINING_APP}/access")), &owner, Some(access), None);
    assert_eq!(approved.status, 200, "{}", approved.json);

    let shown = |record: &str| {
        let seen = call("GET", &url(&host, &id, &format!("/shared/records/{record}")), &app, None, None);
        assert_eq!(seen.status, 200, "{}", seen.json);
        seen.json["record"]["data"].clone()
    };
    let (profile, meal) = (shown(PROFILE), shown(MEAL));
    let with = |data: &Value, change: &dyn Fn(&mut Value)| {
        let mut data = data.clone();
        change(&mut data);
        data
    };
    let cases = [
        (
            PROFILE,
            with(&profile, &|data| data["nutrtion"] = json!({ "foods_avoided": [] })),
            "record: Unrecognized key: \"nutrtion\"",
        ),
        (
            PROFILE,
            with(&profile, &|data| data["nutrition"]["alergies"] = json!(["peanuts"])),
            "nutrition: Unrecognized key: \"alergies\"",
        ),
        (
            PROFILE,
            with(&profile, &|data| data["training_schedule"] = json!("four days")),
            "training_schedule: Invalid input: expected object, received string",
        ),
        (
            MEAL,
            with(&meal, &|data| data["attachment_ids"] = json!("photo")),
            "attachment_ids: Invalid input: expected array, received string",
        ),
    ];
    for (record, data, message) in cases {
        let corrections = url(&host, &id, &format!("/shared/records/{record}/corrections"));
        let refused = call("POST", &corrections, &app, Some(json!({ "expected_revision": 1, "data": data })), None);
        assert_eq!(refused.status, 400, "{}", refused.json);
        assert_eq!(refused.json["error"]["code"], "invalid", "{}", refused.json);
        assert_eq!(refused.json["error"]["message"], message, "{}", refused.json);
    }
    for record in [PROFILE, MEAL] {
        let after = call("GET", &url(&host, &id, &format!("/records/{record}")), &owner, None, None);
        assert_eq!(after.json["record"]["current_revision"], 1, "nothing changed: {}", after.json);
    }
}

/// An app that cannot see a linked workout keeps the link when it changes a
/// report, and cannot point the report at another record (D374).
#[test]
fn an_apps_change_keeps_a_link_it_cannot_see() {
    const SORENESS: &str = "01890f3e-e7d3-7cc0-88c8-00000000a0f2";
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let at = days_ago(2);
    let report = json!({
        "report_type": "soreness", "reported_at": at, "input_reported_at": receipt(&at), "reported_via": "text",
        "rating": 3, "rating_scale": "1-5", "workout_session_id": WORKOUT });
    let creates = vec![create(SORENESS, RecordType::AthleteReport, report)];
    runtime()
        .block_on(
            host.state.storage.write(&id, None, move |store, _| {
                store.apply(Changes { creates: creates.clone(), ..Changes::default() })
            }),
        )
        .unwrap();

    let app = token("athlete-1", TRAINING_APP);
    let feedback = json!({ "category": "session_feedback", "detail": "summary", "operations": ["read", "change"] });
    let access = json!({ "access": [feedback] });
    assert_eq!(call("PUT", &url(&host, &id, "/app-request"), &app, Some(access.clone()), None).status, 200);
    let approved = call("PUT", &url(&host, &id, &format!("/apps/{TRAINING_APP}/access")), &owner, Some(access), None);
    assert_eq!(approved.status, 200, "{}", approved.json);

    let seen = call("GET", &url(&host, &id, &format!("/shared/records/{SORENESS}")), &app, None, None);
    assert_eq!(seen.status, 200, "{}", seen.json);
    let mut data = seen.json["record"]["data"].clone();
    assert!(data.get("workout_session_id").is_none(), "the app cannot see workouts: {data}");
    data["rating"] = json!(4);
    let changed = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{SORENESS}/corrections")),
        &app,
        Some(json!({ "expected_revision": 1, "data": data.clone() })),
        Some("l-1"),
    );
    assert_eq!(changed.status, 200, "{}", changed.json);
    let full = call("GET", &url(&host, &id, &format!("/records/{SORENESS}")), &owner, None, None);
    assert_eq!(full.json["record"]["data"]["rating"], 4, "{}", full.json);
    assert_eq!(full.json["record"]["data"]["workout_session_id"], WORKOUT, "{}", full.json);

    let mut relinked = data;
    relinked["workout_session_id"] = json!(SORENESS);
    let refused = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{SORENESS}/corrections")),
        &app,
        Some(json!({ "expected_revision": 2, "data": relinked })),
        Some("l-2"),
    );
    assert_eq!(refused.status, 403, "{}", refused.json);
}

/// An app that cannot read a meal's description corrects one item's amount. The
/// description is required free text, so the host puts it back before it reads
/// the app's data (D374).
#[test]
fn an_apps_correction_keeps_a_required_part_it_cannot_read() {
    const MEAL: &str = "01890f3e-e7d3-7cc0-88c8-00000000a0f3";
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(&host, &owner);
    let at = days_ago(1);
    let meal = json!({
        "reported_at": at, "input_reported_at": receipt(&at), "reported_via": "text",
        "athlete_description": "SECRET-MEAL two eggs and toast at the cafe by work",
        "reported_items": [
            { "food_description": "eggs", "amount": 2.0, "amount_unit": "count" },
            { "food_description": "toast", "amount": 1.5, "amount_unit": "slice" }
        ] });
    let creates = vec![create(MEAL, RecordType::NutritionEntry, meal)];
    runtime()
        .block_on(
            host.state.storage.write(&id, None, move |store, _| {
                store.apply(Changes { creates: creates.clone(), ..Changes::default() })
            }),
        )
        .unwrap();

    let app = token("athlete-1", TRAINING_APP);
    let nutrition = json!({ "category": "nutrition", "detail": "summary", "operations": ["read", "change"] });
    let access = json!({ "access": [nutrition] });
    assert_eq!(call("PUT", &url(&host, &id, "/app-request"), &app, Some(access.clone()), None).status, 200);
    let approved = call("PUT", &url(&host, &id, &format!("/apps/{TRAINING_APP}/access")), &owner, Some(access), None);
    assert_eq!(approved.status, 200, "{}", approved.json);

    let seen = call("GET", &url(&host, &id, &format!("/shared/records/{MEAL}")), &app, None, None);
    assert_eq!(seen.status, 200, "{}", seen.json);
    let mut data = seen.json["record"]["data"].clone();
    assert!(data.get("athlete_description").is_none(), "the description is personal notes: {data}");
    data["reported_items"][0]["amount"] = json!(3);
    let corrections = url(&host, &id, &format!("/shared/records/{MEAL}/corrections"));
    let changed =
        call("POST", &corrections, &app, Some(json!({ "expected_revision": 1, "data": data.clone() })), Some("m-1"));
    assert_eq!(changed.status, 200, "{}", changed.json);
    let full = call("GET", &url(&host, &id, &format!("/records/{MEAL}")), &owner, None, None);
    let stored = &full.json["record"]["data"];
    assert_eq!(stored["athlete_description"], "SECRET-MEAL two eggs and toast at the cafe by work", "{stored}");
    assert_eq!(
        (stored["reported_items"][0]["amount"].as_f64(), stored["reported_items"][1]["amount"].as_f64()),
        (Some(3.0), Some(1.5))
    );
    assert_eq!(full.json["record"]["current_revision"], 2, "{}", full.json);

    // Data that is not an object would erase every part the app can see.
    for wrong in [json!("eggs"), json!([data.clone()]), Value::Null] {
        let refused = call("POST", &corrections, &app, Some(json!({ "expected_revision": 2, "data": wrong })), None);
        assert_eq!(refused.status, 400, "{}", refused.json);
    }
    let after = call("GET", &url(&host, &id, &format!("/records/{MEAL}")), &owner, None, None);
    assert_eq!(after.json["record"]["current_revision"], 2, "nothing changed: {}", after.json);
}

/// An app adds a workout only with add access to the category of each part it
/// holds: a route needs `location` too (D405).
#[test]
fn an_apps_add_needs_add_access_to_each_parts_category() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let app = token("athlete-1", TRAINING_APP);
    let workouts = json!({ "category": "completed_workouts", "detail": "summary", "operations": ["read", "add"] });
    // The app asks, and the athlete approves, confirming a restricted category.
    let ask = |access: Value, confirm: Value| {
        let asked = json!({ "access": access });
        let request = call("PUT", &url(&host, &id, "/app-request"), &app, Some(asked), None);
        assert_eq!(request.status, 200, "{}", request.json);
        let approval = json!({ "access": access, "confirm_restricted": confirm });
        let approved =
            call("PUT", &url(&host, &id, &format!("/apps/{TRAINING_APP}/access")), &owner, Some(approval), None);
        assert_eq!(approved.status, 200, "{}", approved.json);
    };
    ask(json!([workouts.clone()]), json!([]));
    let start = days_ago(1);
    let end = start.replace("T07:00", "T08:00");
    let workout = json!({
        "source_id": SOURCE, "received_at": end, "received_at_basis": "import_time",
        "start_at": start, "end_at": end,
        "input_start_timestamp": receipt(&start), "input_end_timestamp": receipt(&end),
        "activity_type": "Running", "sport": "running", "machine": "none", "source_reported_summaries": [],
        "route": [{ "recorded_at": start, "latitude_deg": 46.1, "longitude_deg": 7.1 }] });
    let add = |data: &Value, key: &str| {
        call(
            "POST",
            &url(&host, &id, "/shared/records"),
            &app,
            Some(json!({ "record_type": "workout_session", "data": data })),
            Some(key),
        )
    };
    let refused = add(&workout, "w-1");
    assert_eq!(refused.status, 403, "{}", refused.json);
    assert_eq!(refused.json["error"]["message"], "this app may not add location, so it cannot add route");
    let mut plain = workout.clone();
    plain.as_object_mut().unwrap().remove("route");
    assert_eq!(add(&plain, "w-2").status, 201);

    let location = json!({ "category": "location", "detail": "detail", "operations": ["read", "add"] });
    ask(json!([workouts, location]), json!(["location"]));
    let added = add(&workout, "w-3");
    assert_eq!(added.status, 201, "{}", added.json);
}

// ---- Services -------------------------------------------------------------------------

#[test]
fn a_service_adds_measured_data_in_its_categories_and_reads_only_freshness() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let add = json!({ "category": "daily_heart", "detail": "summary", "operations": ["add", "change", "delete"] });
    let devices = json!({ "category": "devices_and_connections", "detail": "summary", "operations": ["add"] });
    let refused = call(
        "POST",
        &url(&host, &id, "/service-grants"),
        &owner,
        Some(json!({ "client_id": SERVICE_APP, "access": [add.clone()], "providers": ["garmin"] })),
        None,
    );
    assert_eq!(refused.status, 422, "Garmin needs a single-athlete service: {}", refused.json);
    let granted = call(
        "POST",
        &url(&host, &id, "/service-grants"),
        &owner,
        Some(json!({ "client_id": SERVICE_APP, "access": [add, devices], "providers": ["polar"] })),
        None,
    );
    assert_eq!(granted.status, 201, "{}", granted.json);
    let listed = call("GET", &url(&host, &id, "/service-grants"), &owner, None, None);
    assert_eq!(listed.json["grants"][0]["providers"], json!(["polar"]));
    // `ath sync on` reads this same answer to refuse a provider a service fetches (D356).
    let now = chrono::Utc::now().timestamp();
    assert_eq!(athleticstandard::runtime::connect::providers_from_grants(&listed.json, now), ["polar"]);

    let service = token(SERVICE_APP, SERVICE_APP);
    let at = days_ago(1);
    let hrv = json!({ "record_type": "point_measurement", "tool_version": "1.0.0", "data": {
        "source_id": SOURCE, "received_at": at, "received_at_basis": "connector_received_time", "quantity": "hrv_rmssd",
        "recorded_at": at, "input_timestamp": receipt(&at), "value": { "standard_value": 58.0, "standard_unit": "ms", "input_value": 58.0, "input_unit": "ms" } } });
    let added = call("POST", &url(&host, &id, "/shared/records"), &service, Some(hrv), Some("s-1"));
    assert_eq!(added.status, 201, "{}", added.json);
    let added_id = added.json["records"][0]["record_id"].as_str().unwrap().to_string();
    let weight = json!({ "record_type": "point_measurement", "tool_version": "1.0.0", "data": {
        "source_id": SOURCE, "received_at": at, "received_at_basis": "connector_received_time", "quantity": "body_weight",
        "recorded_at": at, "input_timestamp": receipt(&at), "value": { "standard_value": 70.0, "standard_unit": "kg", "input_value": 70.0, "input_unit": "kg" } } });
    assert_eq!(call("POST", &url(&host, &id, "/shared/records"), &service, Some(weight), Some("s-2")).status, 403);
    // It reads nothing but freshness.
    let read_back = call("GET", &url(&host, &id, "/shared/records"), &service, None, None);
    assert!(read_back.json["records"].as_array().unwrap().is_empty(), "{}", read_back.json);
    let status = call(
        "PUT",
        &url(&host, &id, "/connections/polar"),
        &service,
        Some(json!({ "state": "needs_reconnecting", "reason": "The provider refused the refresh token" })),
        None,
    );
    assert_eq!(status.status, 200, "{}", status.json);
    let freshness = call("GET", &url(&host, &id, "/freshness"), &service, None, None);
    assert_eq!(freshness.json["connections"][0]["state"], "needs_reconnecting");
    assert!(freshness.json["categories"].as_array().unwrap().iter().any(|entry| entry["category"] == "daily_heart"));
    // It deletes only what it added.
    let own = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{added_id}/deletion")),
        &service,
        Some(json!({ "expected_revision": 1, "tool_version": "1.0.0" })),
        Some("s-3"),
    );
    assert_eq!(own.status, 200, "{}", own.json);
    let not_own = call(
        "POST",
        &url(&host, &id, &format!("/shared/records/{HRV}/deletion")),
        &service,
        Some(json!({ "expected_revision": 1, "tool_version": "1.0.0" })),
        Some("s-4"),
    );
    assert_eq!(not_own.status, 403, "{}", not_own.json);
    // A service is never an owner.
    assert_eq!(call("POST", &format!("{}/v1/athletes", host.url), &service, Some(json!({})), None).status, 403);
}

// ---- Guardians ------------------------------------------------------------------------

#[test]
fn a_guardian_decides_until_control_passes_to_the_athlete() {
    let host = directory_host();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = seeded(&host, &owner);
    let birth = (chrono::Utc::now() - chrono::Duration::days(15 * 365)).format("%Y-%m-%d").to_string();
    let invited =
        call("POST", &url(&host, &id, "/guardian-invitations"), &owner, Some(json!({ "birth_date": birth })), None);
    assert_eq!(invited.status, 201, "{}", invited.json);
    let guardian = token("parent-1", ATHLETE_APP);
    let accepted = call(
        "POST",
        &format!("{}/v1/guardian-invitations/accept", host.url),
        &guardian,
        Some(json!({ "code": invited.json["code"] })),
        None,
    );
    assert_eq!(accepted.status, 200, "{}", accepted.json);
    // The athlete's own offer is refused; the guardian's works.
    let body = json!({ "permissions": ["read_workout_summaries"], "client_id": COACH_APP });
    let mine = call("POST", &url(&host, &id, "/grant-offers"), &owner, Some(body.clone()), None);
    assert_eq!((mine.status, mine.json["error"]["code"].as_str()), (403, Some("guardian_control")), "{}", mine.json);
    let theirs = call("POST", &url(&host, &id, "/grant-offers"), &guardian, Some(body), None);
    assert_eq!(theirs.status, 201, "{}", theirs.json);
    let coach = token("coach-1", COACH_APP);
    call(
        "POST",
        &format!("{}/v1/grant-offers/accept", host.url),
        &coach,
        Some(json!({ "code": theirs.json["code"] })),
        None,
    );
    // A guardian reads no records.
    assert_eq!(call("GET", &url(&host, &id, "/shared/records"), &guardian, None, None).status, 200);
    assert!(call("GET", &url(&host, &id, "/shared/records"), &guardian, None, None).json["records"]
        .as_array()
        .unwrap()
        .is_empty());
    // Control passes: the athlete decides, and is told what was set up.
    let db = host.state.directory.db().clone();
    runtime()
        .block_on(db.execute(
            "UPDATE guardians SET control_passes_on = '2000-01-01' WHERE resource_id = ?1",
            vec![athleticstandard::store::replica::SqlValue::Text(id.clone())],
        ))
        .unwrap();
    let now_mine = call(
        "POST",
        &url(&host, &id, "/grant-offers"),
        &owner,
        Some(json!({ "permissions": ["read_workout_summaries"], "client_id": COACH_APP })),
        None,
    );
    assert_eq!(now_mine.status, 201, "{}", now_mine.json);
    let notices = call("GET", &url(&host, &id, "/notices"), &owner, None, None);
    let passed = notices.json["notices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|notice| notice["kind"] == "guardian_control_passed")
        .cloned();
    let passed = passed.unwrap_or_else(|| panic!("{}", notices.json));
    assert!(passed["detail"].as_str().unwrap().contains("completed_workouts"), "{passed}");
    assert_eq!(
        call(
            "POST",
            &url(&host, &id, "/grant-offers"),
            &guardian,
            Some(json!({ "permissions": ["read_workout_summaries"], "client_id": COACH_APP })),
            None
        )
        .status,
        404
    );
}
