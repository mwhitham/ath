//! The host API end to end, in directory mode and in remote mode with a stand-in
//! server and bucket (spec 2.1.3 build steps 5–7).

mod support;

use std::collections::BTreeSet;

use athleticstandard::model::RecordType;
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::{Changes, NewRecord};
use serde_json::json;
use support::*;

struct Setup {
    hosts: Vec<Host>,
    _bucket: Option<Bucket>,
}

fn directory_host() -> Setup {
    let jwks = key_server();
    Setup { hosts: vec![host(config(&temporary("ath-host-dir-"), Mode::Directory, &jwks))], _bucket: None }
}

/// `copies` host processes sharing one stand-in server and one bucket.
fn remote_hosts(copies: usize) -> Setup {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let server = temporary("ath-host-server-");
    let hosts = (0..copies)
        .map(|_| {
            host(config(
                &temporary("ath-host-remote-"),
                Mode::LocalServer { server: &server, bucket: &bucket_url },
                &jwks,
            ))
        })
        .collect();
    Setup { hosts, _bucket: Some(bucket) }
}

fn create_athlete(host: &Host, owner: &str) -> String {
    let reply = call("POST", &format!("{}/v1/athletes", host.url), owner, Some(json!({})), None);
    assert_eq!(reply.status, 201, "{}", reply.json);
    reply.json["athlete_id"].as_str().unwrap().to_string()
}

fn athlete_url(host: &Host, id: &str, rest: &str) -> String {
    format!("{}/v1/athletes/{id}{rest}", host.url)
}

// ---- Step 5: an owner saves a report with a photo and opens both elsewhere --------

fn report_with_photo(host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);

    let uploaded = send_bytes("POST", &athlete_url(host, &id, "/uploads"), &owner, &demo_photo());
    assert_eq!(uploaded.status, 201, "{}", uploaded.json);
    let upload_id = uploaded.json["upload_id"].as_str().unwrap().to_string();

    let request =
        json!({ "record_type": "athlete_report", "data": report("Felt strong."), "attachments": [upload_id] });
    let created = call("POST", &athlete_url(host, &id, "/records"), &owner, Some(request.clone()), Some("report-1"));
    assert_eq!(created.status, 201, "{}", created.json);
    assert_eq!(created.json["records"].as_array().unwrap().len(), 2, "the attachment and the report");

    // A retry after a lost reply returns the same result and writes nothing new.
    let again = call("POST", &athlete_url(host, &id, "/records"), &owner, Some(request), Some("report-1"));
    assert_eq!(again.json, created.json);
    // The same key with a different body is a conflict.
    let other = json!({ "record_type": "athlete_report", "data": report("Something else.") });
    let conflict = call("POST", &athlete_url(host, &id, "/records"), &owner, Some(other), Some("report-1"));
    assert_eq!((conflict.status, conflict.json["error"]["code"].as_str()), (409, Some("request_conflict")));
    // A write without a key is refused.
    let unkeyed = call(
        "POST",
        &athlete_url(host, &id, "/records"),
        &owner,
        Some(json!({ "record_type": "athlete_report", "data": report("x") })),
        None,
    );
    assert_eq!(unkeyed.status, 400);

    let exported = call("GET", &athlete_url(host, &id, "/export"), &owner, None, None);
    assert_eq!(exported.status, 200);
    assert_eq!(exported.headers.get("x-manifest-digest").map(String::len), Some(64));
    let (_, device) = open_on_another_device(&exported.bytes);
    let reports = device
        .list_records(&ListOptions { record_type: Some(RecordType::AthleteReport), include_deleted: false, limit: 100 })
        .unwrap();
    assert_eq!(reports.len(), 1);
    let attachments = device
        .list_records(&ListOptions { record_type: Some(RecordType::Attachment), include_deleted: false, limit: 100 })
        .unwrap();
    assert_eq!(attachments.len(), 1);
    let athleticstandard::model::RecordData::Attachment(data) = &attachments[0].data else { panic!() };
    let name = athleticstandard::files::attachments::stored_attachment_name(&attachments[0].record_id, data);
    let copied = std::fs::read(device.path().parent().unwrap().join("attachments").join(name)).unwrap();
    assert_eq!(copied, demo_photo(), "the photo arrived byte for byte");

    let download =
        call("GET", &athlete_url(host, &id, &format!("/attachments/{}", attachments[0].record_id)), &owner, None, None);
    assert_eq!((download.status, download.bytes.clone()), (200, demo_photo()));

    let changes = call("GET", &athlete_url(host, &id, "/changes?since=0"), &owner, None, None);
    assert_eq!(changes.json["complete"], json!(true));
    assert_eq!(changes.json["changes"].as_array().unwrap().len(), 2);

    // Someone else cannot tell the record exists.
    let stranger = token("athlete-2", ATHLETE_APP);
    for path in ["", "/export", "/records", "/changes?since=0"] {
        assert_eq!(call("GET", &athlete_url(host, &id, path), &stranger, None, None).status, 404, "{path}");
    }
}

#[test]
fn directory_mode_saves_a_report_with_a_photo() {
    report_with_photo(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_saves_a_report_with_a_photo() {
    let setup = remote_hosts(1);
    report_with_photo(&setup.hosts[0]);
    let objects = setup._bucket.as_ref().unwrap().objects.lock().unwrap();
    assert_eq!(objects.len(), 1, "the photo is in the bucket");
}

// ---- Step 6: a coach sees and adds only what was granted --------------------------

fn coach_flow(host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    let restored = send_bytes("PUT", &athlete_url(host, &id, "/package"), &owner, &demo_package_zip());
    assert_eq!(restored.status, 200, "{}", restored.json);
    let other_owner = token("athlete-2", ATHLETE_APP);
    let other_id = create_athlete(host, &other_owner);

    let offer = call(
        "POST",
        &athlete_url(host, &id, "/grant-offers"),
        &owner,
        Some(
            json!({ "permissions": ["read_workout_summaries", "add_coach_notes"], "client_id": COACH_APP, "coach_label": "Coach Sam" }),
        ),
        None,
    );
    assert_eq!(offer.status, 201, "{}", offer.json);
    let code = offer.json["code"].as_str().unwrap();

    // The offer is for the coach app; another app cannot accept it.
    let coach_elsewhere = token("coach-1", ATHLETE_APP);
    assert_eq!(
        call(
            "POST",
            &format!("{}/v1/grant-offers/accept", host.url),
            &coach_elsewhere,
            Some(json!({ "code": code })),
            None
        )
        .status,
        404
    );
    let coach = token("coach-1", COACH_APP);
    let accepted =
        call("POST", &format!("{}/v1/grant-offers/accept", host.url), &coach, Some(json!({ "code": code })), None);
    assert_eq!(accepted.status, 200, "{}", accepted.json);
    // A code works once.
    assert_eq!(
        call("POST", &format!("{}/v1/grant-offers/accept", host.url), &coach, Some(json!({ "code": code })), None)
            .status,
        404
    );

    let roster = call("GET", &format!("{}/v1/roster", host.url), &coach, None, None);
    let listed: Vec<&str> =
        roster.json["athletes"].as_array().unwrap().iter().map(|a| a["athlete_id"].as_str().unwrap()).collect();
    assert_eq!(listed, vec![id.as_str()]);

    let workouts = call("GET", &athlete_url(host, &id, "/workouts"), &coach, None, None);
    assert_eq!(workouts.status, 200, "{}", workouts.json);
    let list = workouts.json["workouts"].as_array().unwrap();
    assert!(!list.is_empty());
    for summary in list {
        let keys: BTreeSet<&str> = summary.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, BTreeSet::from(["record_id", "revision", "start_at", "end_at", "activity_type"]));
    }
    let workout = &list[0];

    let note = json!({ "note": "Review pacing at the next session.", "evidence": [{ "record_id": workout["record_id"], "revision": workout["revision"] }] });
    let added = call("POST", &athlete_url(host, &id, "/notes"), &coach, Some(note.clone()), Some("note-1"));
    assert_eq!(added.status, 201, "{}", added.json);
    assert_eq!(call("POST", &athlete_url(host, &id, "/notes"), &coach, Some(note), Some("note-1")).json, added.json);
    let bad_evidence = json!({ "note": "x", "evidence": [{ "record_id": workout["record_id"], "revision": 99 }] });
    assert_eq!(call("POST", &athlete_url(host, &id, "/notes"), &coach, Some(bad_evidence), Some("note-2")).status, 422);

    // Not granted: programming, owner reads, the other athlete, the other app.
    let program = json!({ "plan": { "title": "Base block" }, "sessions": [] });
    assert_eq!(
        call("POST", &athlete_url(host, &id, "/programs"), &coach, Some(program), Some("program-1")).status,
        403
    );
    assert_eq!(call("GET", &athlete_url(host, &id, "/export"), &coach, None, None).status, 403);
    assert_eq!(call("GET", &athlete_url(host, &id, "/records"), &coach, None, None).status, 403);
    assert_eq!(call("GET", &athlete_url(host, &other_id, "/workouts"), &coach, None, None).status, 404);
    assert_eq!(call("GET", &athlete_url(host, &id, "/workouts"), &coach_elsewhere, None, None).status, 404);

    // The note keeps its coach author, with the host's coach ID.
    let me = call("GET", &format!("{}/v1/me", host.url), &coach, None, None);
    let note_id = added.json["records"][0]["record_id"].as_str().unwrap();
    let stored = call("GET", &athlete_url(host, &id, &format!("/records/{note_id}")), &owner, None, None);
    let author = &stored.json["record"]["data"]["authorship"]["author"];
    assert_eq!(author["author_type"], json!("coach"));
    assert_eq!(author["coach"], json!("Coach Sam"));
    assert_eq!(author["coach_id"], me.json["coach_id"]);
    assert_eq!(stored.json["revisions"][0]["changed_by"]["author_type"], json!("coach"));

    // Revoking stops the next request.
    let grants = call("GET", &athlete_url(host, &id, "/grants"), &owner, None, None);
    let grant_id = grants.json["grants"][0]["grant_id"].as_str().unwrap().to_string();
    let revoked = call("DELETE", &athlete_url(host, &id, &format!("/grants/{grant_id}")), &owner, None, None);
    assert_eq!(revoked.status, 200, "{}", revoked.json);
    assert_eq!(call("GET", &athlete_url(host, &id, "/workouts"), &coach, None, None).status, 404);
    assert_eq!(
        call("POST", &athlete_url(host, &id, "/notes"), &coach, Some(json!({ "note": "late" })), Some("note-3")).status,
        404
    );
    assert!(call("GET", &format!("{}/v1/roster", host.url), &coach, None, None).json["athletes"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn directory_mode_coach_sees_only_what_was_granted() {
    coach_flow(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_coach_sees_only_what_was_granted() {
    coach_flow(&remote_hosts(1).hosts[0]);
}

fn programming(host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    let offer = call(
        "POST",
        &athlete_url(host, &id, "/grant-offers"),
        &owner,
        Some(json!({ "permissions": ["add_programming"], "client_id": COACH_APP })),
        None,
    );
    let coach = token("coach-1", COACH_APP);
    call(
        "POST",
        &format!("{}/v1/grant-offers/accept", host.url),
        &coach,
        Some(json!({ "code": offer.json["code"] })),
        None,
    );
    let program = json!({
        "plan": { "title": "Base block", "objective": "Build an aerobic base" },
        "sessions": [
            { "title": "Easy row", "scheduled_date": "2026-12-01", "blocks": [{ "block_type": "main", "title": "30 minutes easy" }] },
            { "title": "Intervals", "scheduled_date": "2026-12-03", "blocks": [{ "block_type": "main", "title": "6 x 500 m" }] }
        ]
    });
    let added = call("POST", &athlete_url(host, &id, "/programs"), &coach, Some(program), Some("program-1"));
    assert_eq!(added.status, 201, "{}", added.json);
    assert_eq!(added.json["records"].as_array().unwrap().len(), 3);
    let forbidden = json!({ "plan": { "title": "x" }, "sessions": [{ "title": "Done", "scheduled_date": "2026-12-01", "blocks": [], "completion_status": "completed" }] });
    assert_eq!(
        call("POST", &athlete_url(host, &id, "/programs"), &coach, Some(forbidden), Some("program-2")).status,
        400
    );
    // The coach cannot write notes or read workouts with only programming.
    assert_eq!(
        call("POST", &athlete_url(host, &id, "/notes"), &coach, Some(json!({ "note": "x" })), Some("n")).status,
        403
    );
    assert_eq!(call("GET", &athlete_url(host, &id, "/workouts"), &coach, None, None).status, 403);
}

#[test]
fn directory_mode_coach_adds_a_program() {
    programming(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_coach_adds_a_program() {
    programming(&remote_hosts(1).hosts[0]);
}

/// A write that read the access epoch before a revocation and commits after it fails
/// (D262), in both modes.
fn revocation_blocks_a_waiting_write(host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    let storage = &host.state.storage;
    let epoch = runtime().block_on(storage.access_epoch(&id)).unwrap();
    runtime().block_on(storage.raise_access_epoch(&id)).unwrap();
    let note = athleticstandard::model::RecordData::decode(
        RecordType::AthleteReport,
        &athleticstandard::json::parse(&report("written under an old grant").to_string()).unwrap(),
    )
    .unwrap();
    let result = runtime().block_on(storage.write(&id, Some(epoch), move |store, epoch| {
        store.apply(Changes {
            expected_access_epoch: epoch,
            creates: vec![NewRecord::new(note.clone(), athleticstandard::model::RecordActor::Athlete)],
            ..Changes::default()
        })
    }));
    let error = result.expect_err("the write is refused");
    assert_eq!(error.code, "stale", "{error}");
    let count = runtime()
        .block_on(storage.read(&id, |store| {
            store.list_records(&ListOptions {
                record_type: Some(RecordType::AthleteReport),
                include_deleted: false,
                limit: 10,
            })
        }))
        .unwrap()
        .len();
    assert_eq!(count, 0, "nothing was written");
}

#[test]
fn directory_mode_revocation_blocks_a_waiting_write() {
    revocation_blocks_a_waiting_write(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_revocation_blocks_a_waiting_write() {
    revocation_blocks_a_waiting_write(&remote_hosts(1).hosts[0]);
}

// ---- One athlete, two apps: disconnecting either one (D270) ---------------------

const TRAINING_APP: &str = "training-app";

fn app_disconnection(host: &Host) {
    let phone = token("athlete-1", ATHLETE_APP);
    let watch = token("athlete-1", TRAINING_APP);
    let id = create_athlete(host, &phone);
    let note = |text: &str| json!({ "record_type": "athlete_report", "data": report(text) });

    // Two independently registered apps use the same record. The second app reads
    // only what the athlete approves until the athlete makes it a main app (D343).
    let limited = call("POST", &athlete_url(host, &id, "/records"), &watch, Some(note("From the watch.")), Some("w-0"));
    assert_eq!(
        (limited.status, limited.json["error"]["code"].as_str()),
        (403, Some("app_limited")),
        "{}",
        limited.json
    );
    let made_main = call("PUT", &athlete_url(host, &id, &format!("/apps/{TRAINING_APP}/main")), &phone, None, None);
    assert_eq!((made_main.status, made_main.json["main"].as_bool()), (200, Some(true)), "{}", made_main.json);
    let first = call("POST", &athlete_url(host, &id, "/records"), &watch, Some(note("From the watch.")), Some("w-1"));
    assert_eq!(first.status, 201, "{}", first.json);
    let apps = call("GET", &athlete_url(host, &id, "/apps"), &phone, None, None);
    assert_eq!(apps.status, 200, "{}", apps.json);
    let listed: Vec<(String, String, bool)> = apps.json["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|app| {
            (
                app["client_id"].as_str().unwrap().to_string(),
                app["state"].as_str().unwrap().to_string(),
                app["this_app"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        vec![
            (ATHLETE_APP.to_string(), "connected".to_string(), true),
            (TRAINING_APP.to_string(), "connected".to_string(), false),
        ]
    );

    // The athlete disconnects the training app from the phone app.
    let epoch_before = runtime().block_on(host.state.storage.access_epoch(&id)).unwrap();
    let disconnected = call("DELETE", &athlete_url(host, &id, &format!("/apps/{TRAINING_APP}")), &phone, None, None);
    assert_eq!(disconnected.status, 200, "{}", disconnected.json);
    assert_eq!(disconnected.json["app"]["state"], json!("disconnected"));
    let epoch_after = runtime().block_on(host.state.storage.access_epoch(&id)).unwrap();
    assert!(epoch_after > epoch_before, "a disconnection raises the access epoch, so a waiting write fails");

    // The next request from the training app fails, for reads and writes alike, and
    // its record list no longer shows the record.
    for (method, path, body) in [
        ("GET", "", None),
        ("GET", "/records", None),
        ("GET", "/export", None),
        ("POST", "/records", Some(note("After the disconnection."))),
    ] {
        let reply = call(method, &athlete_url(host, &id, path), &watch, body, Some("w-2"));
        assert_eq!(
            (reply.status, reply.json["error"]["code"].as_str()),
            (403, Some("app_disconnected")),
            "{method} {path}"
        );
    }
    // Other scenarios on the same host may have given this owner and app other
    // records, so the check is that this record is no longer listed.
    let listing = call("GET", &format!("{}/v1/athletes", host.url), &watch, None, None);
    assert!(listing.json["athletes"].is_array(), "{}", listing.json);
    assert!(!listing.json["athletes"].to_string().contains(&id), "{}", listing.json);
    let me = call("GET", &format!("{}/v1/me", host.url), &watch, None, None);
    assert!(me.json["athletes"].is_array(), "{}", me.json);
    assert!(!me.json["athletes"].to_string().contains(&id), "{}", me.json);
    // The training app cannot connect itself again.
    let itself = call("PUT", &athlete_url(host, &id, &format!("/apps/{TRAINING_APP}")), &watch, None, None);
    assert_eq!(itself.status, 403);

    // The phone app still works. It cannot disconnect itself while it is the only
    // connected main app, so the athlete is never locked out.
    let still = call("POST", &athlete_url(host, &id, "/records"), &phone, Some(note("From the phone.")), Some("p-1"));
    assert_eq!(still.status, 201, "{}", still.json);
    let last = call("DELETE", &athlete_url(host, &id, &format!("/apps/{ATHLETE_APP}")), &phone, None, None);
    assert_eq!((last.status, last.json["error"]["code"].as_str()), (422, Some("refused")));
    // Repeating the disconnection gives the same answer; an unknown app is not found.
    let again = call("DELETE", &athlete_url(host, &id, &format!("/apps/{TRAINING_APP}")), &phone, None, None);
    assert_eq!((again.status, again.json["app"]["state"].as_str()), (200, Some("disconnected")));
    let unknown = call("DELETE", &athlete_url(host, &id, "/apps/never-used"), &phone, None, None);
    assert_eq!(unknown.status, 404);

    // Connected again from the phone app, the training app works.
    let connected = call("PUT", &athlete_url(host, &id, &format!("/apps/{TRAINING_APP}")), &phone, None, None);
    assert_eq!((connected.status, connected.json["app"]["state"].as_str()), (200, Some("connected")));
    let back = call("POST", &athlete_url(host, &id, "/records"), &watch, Some(note("Back again.")), Some("w-3"));
    assert_eq!(back.status, 201, "{}", back.json);
    // Now the phone app can be disconnected from the training app.
    let phone_off = call("DELETE", &athlete_url(host, &id, &format!("/apps/{ATHLETE_APP}")), &watch, None, None);
    assert_eq!(phone_off.status, 200, "{}", phone_off.json);
    assert_eq!(call("GET", &athlete_url(host, &id, ""), &phone, None, None).status, 403);

    // Someone else cannot list or change this record's apps.
    let stranger = token("athlete-2", ATHLETE_APP);
    assert_eq!(call("GET", &athlete_url(host, &id, "/apps"), &stranger, None, None).status, 404);
    assert_eq!(
        call("PUT", &athlete_url(host, &id, &format!("/apps/{ATHLETE_APP}")), &stranger, None, None).status,
        404
    );
}

#[test]
fn directory_mode_an_athlete_disconnects_one_app() {
    app_disconnection(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_an_athlete_disconnects_one_app() {
    app_disconnection(&remote_hosts(1).hosts[0]);
}

// ---- One athlete, a second app approved ahead ---------------------------------------

/// The athlete marks a second app as a main app from the first one, before the
/// second app opens the record. The second app's first sync then gets the whole
/// record, with no refusal and no trip back to the first app.
fn app_approved_ahead(host: &Host) {
    let phone = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &phone);
    let note = json!({ "record_type": "athlete_report", "data": report("From the phone.") });
    assert_eq!(call("POST", &athlete_url(host, &id, "/records"), &phone, Some(note), Some("p-1")).status, 201);

    let made = call("PUT", &athlete_url(host, &id, &format!("/apps/{TRAINING_APP}/main")), &phone, None, None);
    assert_eq!(made.status, 200, "{}", made.json);
    assert_eq!(
        (made.json["main"].as_bool(), made.json["this_app"].as_bool(), made.json["used"].as_bool()),
        (Some(true), Some(false), Some(false)),
        "{}",
        made.json
    );
    let used = |client: &str| {
        let apps = call("GET", &athlete_url(host, &id, "/apps"), &phone, None, None);
        apps.json["apps"].as_array().unwrap().iter().find(|app| app["client_id"] == client).unwrap()["used"].clone()
    };
    assert_eq!((used(ATHLETE_APP), used(TRAINING_APP)), (json!(true), json!(false)));

    let watch = token("athlete-1", TRAINING_APP);
    let export = call("GET", &athlete_url(host, &id, "/export"), &watch, None, None);
    assert_eq!(export.status, 200, "not app_limited: {}", export.json);
    assert!(export.bytes.starts_with(b"PK"), "a zip of the whole record");
    assert_eq!(used(TRAINING_APP), json!(true));
}

#[test]
fn directory_mode_an_athlete_approves_a_second_app_ahead() {
    app_approved_ahead(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_an_athlete_approves_a_second_app_ahead() {
    app_approved_ahead(&remote_hosts(1).hosts[0]);
}

// ---- Step 7: several host copies share one record --------------------------------

#[test]
fn two_host_copies_share_a_record() {
    two_copies(&remote_hosts(2));
}

fn two_copies(setup: &Setup) {
    let (a, b) = (&setup.hosts[0], &setup.hosts[1]);
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(a, &owner);

    let first = call(
        "POST",
        &athlete_url(a, &id, "/records"),
        &owner,
        Some(json!({ "record_type": "athlete_report", "data": report("From host A.") })),
        Some("a-1"),
    );
    assert_eq!(first.status, 201, "{}", first.json);
    // B builds its working copy from the server and sees A's write.
    let listed = call("GET", &athlete_url(b, &id, "/records?record_type=athlete_report"), &owner, None, None);
    assert_eq!(listed.json["records"].as_array().unwrap().len(), 1);

    // B writes; A catches up from the replication log.
    let second = call(
        "POST",
        &athlete_url(b, &id, "/records"),
        &owner,
        Some(json!({ "record_type": "athlete_report", "data": report("From host B.") })),
        Some("b-1"),
    );
    assert_eq!(second.status, 201, "{}", second.json);
    let third = call(
        "POST",
        &athlete_url(a, &id, "/records"),
        &owner,
        Some(json!({ "record_type": "athlete_report", "data": report("A again.") })),
        Some("a-2"),
    );
    assert_eq!(third.status, 201, "{}", third.json);
    for host in [a, b] {
        let listed = call("GET", &athlete_url(host, &id, "/records?record_type=athlete_report"), &owner, None, None);
        assert_eq!(listed.json["records"].as_array().unwrap().len(), 3);
    }
    // A retry sent to the other copy returns the original result.
    let retried = call(
        "POST",
        &athlete_url(b, &id, "/records"),
        &owner,
        Some(json!({ "record_type": "athlete_report", "data": report("From host A.") })),
        Some("a-1"),
    );
    assert_eq!(retried.json, first.json);

    // A photo saved through A downloads through B.
    let uploaded = send_bytes("POST", &athlete_url(a, &id, "/uploads"), &owner, &demo_photo());
    let with_photo = json!({ "record_type": "athlete_report", "data": report("Photo."), "attachments": [uploaded.json["upload_id"]] });
    let created = call("POST", &athlete_url(a, &id, "/records"), &owner, Some(with_photo), Some("a-3"));
    assert_eq!(created.status, 201, "{}", created.json);
    let attachment_id = created.json["records"][0]["record_id"].as_str().unwrap();
    let download = call("GET", &athlete_url(b, &id, &format!("/attachments/{attachment_id}")), &owner, None, None);
    assert_eq!((download.status, download.bytes), (200, demo_photo()));

    // Exports from both copies are identical.
    let export_a = call("GET", &athlete_url(a, &id, "/export"), &owner, None, None);
    let export_b = call("GET", &athlete_url(b, &id, "/export"), &owner, None, None);
    assert_eq!(export_a.headers.get("x-manifest-digest"), export_b.headers.get("x-manifest-digest"));

    // An erasure through B clears the log; A rebuilds and no longer has the report.
    let report_id = first.json["records"][0]["record_id"].as_str().unwrap();
    let erased = call(
        "POST",
        &athlete_url(b, &id, &format!("/records/{report_id}/erasure")),
        &owner,
        Some(json!({ "expected_revision": 1, "reason_code": "athlete_request" })),
        None,
    );
    assert_eq!(erased.status, 200, "{}", erased.json);
    let after = call("GET", &athlete_url(a, &id, &format!("/records/{report_id}")), &owner, None, None);
    assert_eq!(after.status, 404);
    let listed = call("GET", &athlete_url(a, &id, "/records?record_type=athlete_report"), &owner, None, None);
    assert_eq!(listed.json["records"].as_array().unwrap().len(), 3);
}

// ---- The qualification suite against a real libSQL server (D258) -------------------

/// Run every host scenario against a real libSQL server with two host copies, and time
/// the common operations. Set `ATH_QUALIFY_LIBSQL_URL_TEMPLATE` (with `{database}`),
/// `ATH_QUALIFY_LIBSQL_DIRECTORY_URL`, `ATH_QUALIFY_LIBSQL_TOKEN`, and
/// `ATH_QUALIFY_PROVISION` (`existing`, `sqld-admin:<admin URL>`, or
/// `turso:<organization>:<group>` with `ATH_QUALIFY_TURSO_PLATFORM_TOKEN`), then run
/// `cargo test -p athleticstandard-host --test host_api -- --ignored --nocapture`.
#[test]
#[ignore = "needs a libSQL server; see the comment above"]
fn qualification_against_a_libsql_server() {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let hosts: Vec<Host> = (0..2)
        .map(|_| host(config(&temporary("ath-host-qualify-"), Mode::Libsql { bucket: &bucket_url }, &jwks)))
        .collect();
    let setup = Setup { hosts, _bucket: Some(bucket) };
    let started = std::time::Instant::now();
    report_with_photo(&setup.hosts[0]);
    coach_flow(&setup.hosts[0]);
    programming(&setup.hosts[0]);
    revocation_blocks_a_waiting_write(&setup.hosts[0]);
    app_disconnection(&setup.hosts[0]);
    two_copies(&setup);
    println!("qualification scenarios passed in {:?}", started.elapsed());

    // Timings on one athlete: a report save, a full read, and a 28-day evidence read.
    let host = &setup.hosts[0];
    let owner = token("timing", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    let mut saves = Vec::new();
    for index in 0..20 {
        let begun = std::time::Instant::now();
        let reply = call(
            "POST",
            &athlete_url(host, &id, "/records"),
            &owner,
            Some(json!({ "record_type": "athlete_report", "data": report(&format!("Timing {index}.")) })),
            Some(&format!("t-{index}")),
        );
        assert_eq!(reply.status, 201);
        saves.push(begun.elapsed());
    }
    saves.sort();
    println!("report save: median {:?}, slowest {:?}", saves[saves.len() / 2], saves[saves.len() - 1]);
    let begun = std::time::Instant::now();
    let restored =
        send_bytes("PUT", &athlete_url(host, &create_athlete(host, &owner), "/package"), &owner, &demo_package_zip());
    assert_eq!(restored.status, 200, "{}", restored.json);
    println!("demo package restore: {:?}", begun.elapsed());
}

// ---- IDs, retries, and sign-in challenges (review fixes) -------------------------

fn forged_ids_look_like_missing_records(host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    let unshared_owner = token("athlete-2", ATHLETE_APP);
    let unshared = create_athlete(host, &unshared_owner);
    let offer = call(
        "POST",
        &athlete_url(host, &id, "/grant-offers"),
        &owner,
        Some(json!({ "permissions": ["read_workout_summaries", "add_coach_notes"], "client_id": COACH_APP })),
        None,
    );
    let coach = token("coach-1", COACH_APP);
    call(
        "POST",
        &format!("{}/v1/grant-offers/accept", host.url),
        &coach,
        Some(json!({ "code": offer.json["code"] })),
        None,
    );

    let missing = format!("ath_{}", "0".repeat(32));
    let reference = call("GET", &athlete_url(host, &unshared, "/workouts"), &coach, None, None);
    assert_eq!(reference.status, 404);
    for forged in [missing.as_str(), "..%2F..%2Fetc", "ath_..%2F..", "ATH_0123456789ABCDEF0123456789ABCDEF", "x"] {
        for (method, path, body) in [
            ("GET", "/workouts", None),
            ("POST", "/notes", Some(json!({ "note": "x" }))),
            ("POST", "/programs", Some(json!({ "plan": { "title": "x" } }))),
            ("GET", "/export", None),
            ("GET", "", None),
        ] {
            let reply = call(method, &athlete_url(host, forged, path), &coach, body, Some("forged"));
            assert_eq!(reply.status, 404, "{method} {forged}{path}: {}", reply.json);
            assert_eq!(reply.json, reference.json, "{method} {forged}{path} looks like any unshared record");
        }
    }
}

#[test]
fn directory_mode_forged_ids_look_like_missing_records() {
    forged_ids_look_like_missing_records(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_forged_ids_look_like_missing_records() {
    forged_ids_look_like_missing_records(&remote_hosts(1).hosts[0]);
}

#[test]
fn a_missing_token_names_the_sign_in_metadata() {
    let setup = directory_host();
    let reply = ureq::get(&format!("{}/v1/me", setup.hosts[0].url)).call();
    let Err(ureq::Error::Status(401, response)) = reply else { panic!("expected 401") };
    assert_eq!(
        response.header("www-authenticate"),
        Some("Bearer resource_metadata=\"https://host.test/.well-known/oauth-protected-resource\"")
    );
    let unknown = call("GET", &format!("{}/v1/nothing-here", setup.hosts[0].url), &token("a", ATHLETE_APP), None, None);
    assert_eq!((unknown.status, unknown.json["error"]["code"].as_str()), (404, Some("not_found")));
}

#[test]
fn directory_writes_with_a_key_answer_a_retry_the_same_way() {
    let setup = directory_host();
    let host = &setup.hosts[0];
    let owner = token("athlete-1", ATHLETE_APP);
    let first = call(
        "POST",
        &format!("{}/v1/athletes", host.url),
        &owner,
        Some(json!({ "display_name": "One" })),
        Some("create-1"),
    );
    let again = call(
        "POST",
        &format!("{}/v1/athletes", host.url),
        &owner,
        Some(json!({ "display_name": "One" })),
        Some("create-1"),
    );
    assert_eq!((first.status, again.status), (201, 201));
    assert_eq!(first.json, again.json, "a retry creates no second record");
    let listed = call("GET", &format!("{}/v1/athletes", host.url), &owner, None, None);
    assert_eq!(listed.json["athletes"].as_array().unwrap().len(), 1);
    let other = call(
        "POST",
        &format!("{}/v1/athletes", host.url),
        &owner,
        Some(json!({ "display_name": "Two" })),
        Some("create-1"),
    );
    assert_eq!((other.status, other.json["error"]["code"].as_str()), (409, Some("request_conflict")));

    // A package upload retried after it worked gives the first answer.
    let id = first.json["athlete_id"].as_str().unwrap();
    let zip = demo_package_zip();
    let put = |key: &str| {
        reply_of(
            ureq::put(&athlete_url(host, id, "/package"))
                .set("Authorization", &format!("Bearer {owner}"))
                .set("Idempotency-Key", key)
                .send_bytes(&zip),
        )
    };
    let (status, body) = put("package-1");
    assert_eq!(status, 200, "{body}");
    assert_eq!(put("package-1"), (200, body));

    // Pending offers can be listed and cancelled; a cancelled code does not work.
    let offer = call(
        "POST",
        &athlete_url(host, id, "/grant-offers"),
        &owner,
        Some(json!({ "permissions": ["add_coach_notes"], "client_id": COACH_APP })),
        None,
    );
    let pending = call("GET", &athlete_url(host, id, "/grant-offers/pending"), &owner, None, None);
    let offer_id = pending.json["offers"][0]["offer_id"].as_str().unwrap().to_string();
    assert_eq!(
        call("DELETE", &athlete_url(host, id, &format!("/grant-offers/{offer_id}")), &owner, None, None).status,
        200
    );
    let coach = token("coach-1", COACH_APP);
    assert_eq!(
        call(
            "POST",
            &format!("{}/v1/grant-offers/accept", host.url),
            &coach,
            Some(json!({ "code": offer.json["code"] })),
            None
        )
        .status,
        404
    );
}

fn reply_of(response: Result<ureq::Response, ureq::Error>) -> (u16, serde_json::Value) {
    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(error) => panic!("{error}"),
    };
    (response.status(), response.into_json().unwrap_or_default())
}

#[test]
fn retries_compare_the_request_not_its_spelling() {
    let setup = directory_host();
    let host = &setup.hosts[0];
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    let url = athlete_url(host, &id, "/records");
    let send = |text: &str| {
        reply_of(
            ureq::post(&url)
                .set("authorization", &format!("bearer {owner}"))
                .set("Idempotency-Key", "same-1")
                .set("Content-Type", "application/json")
                .send_string(text),
        )
    };
    let report = serde_json::to_string(&report("Spelling.")).unwrap();
    let (first, body) = send(&format!(r#"{{"record_type":"athlete_report","data":{report}}}"#));
    assert_eq!(first, 201, "a lowercase scheme name works: {body}");
    let (again, same) = send(&format!(r#"{{ "data": {report},   "record_type": "athlete_report" }}"#));
    assert_eq!((again, same), (201, body), "the same request with keys in another order is a retry");

    let bad = call("GET", &athlete_url(host, &id, "/records?limit=abc"), &owner, None, None);
    assert_eq!(
        (bad.status, bad.json["error"]["code"].as_str()),
        (400, Some("invalid")),
        "{}",
        String::from_utf8_lossy(&bad.bytes)
    );
}

#[test]
fn a_workout_page_cursor_is_checked() {
    let setup = directory_host();
    let host = &setup.hosts[0];
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    send_bytes("PUT", &athlete_url(host, &id, "/package"), &owner, &demo_package_zip());
    let offer = call(
        "POST",
        &athlete_url(host, &id, "/grant-offers"),
        &owner,
        Some(json!({ "permissions": ["read_workout_summaries"], "client_id": COACH_APP })),
        None,
    );
    let coach = token("coach-1", COACH_APP);
    call(
        "POST",
        &format!("{}/v1/grant-offers/accept", host.url),
        &coach,
        Some(json!({ "code": offer.json["code"] })),
        None,
    );
    let all = call("GET", &athlete_url(host, &id, "/workouts"), &coach, None, None);
    let count = all.json["workouts"].as_array().unwrap().len();
    let mut seen = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let path = match &after {
            Some(after) => format!("/workouts?limit=1&after={after}"),
            None => "/workouts?limit=1".to_string(),
        };
        let page = call("GET", &athlete_url(host, &id, &path), &coach, None, None);
        assert_eq!(page.status, 200, "{}", page.json);
        seen.extend(page.json["workouts"].as_array().unwrap().iter().map(|w| w["record_id"].clone()));
        match page.json["next"].as_str() {
            Some(next) => after = Some(next.to_string()),
            None => break,
        }
    }
    assert_eq!(seen.len(), count, "paging one at a time shows every workout once");
    assert_eq!(call("GET", &athlete_url(host, &id, "/workouts?after=not-a-cursor"), &coach, None, None).status, 400);
}

// ---- 3.0.0: the seven coach permissions (D315) -------------------------------------

const DEMO_WORKOUT: &str = "01890f3e-e7d3-7cc0-88c8-00000000000a";
const DEMO_POWER: &str = "01890f3e-e7d3-7cc0-88c8-000000000024";

fn seven_permissions(host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(host, &owner);
    let loaded = send_bytes("PUT", &athlete_url(host, &id, "/package"), &owner, &demo_package_zip());
    assert_eq!(loaded.status, 200, "{}", loaded.json);
    let mut injury = report("left knee pain");
    injury["report_type"] = json!("injury");
    injury["body_region"] = json!("knee");
    injury["side"] = json!("left");
    let written = call(
        "POST",
        &athlete_url(host, &id, "/records"),
        &owner,
        Some(json!({ "record_type": "athlete_report", "data": injury })),
        Some("injury-1"),
    );
    assert_eq!(written.status, 201, "{}", written.json);

    let permissions = [
        "read_workout_summaries",
        "read_workout_details",
        "read_injury_illness_reports",
        "read_training_setup",
        "add_programming",
    ];
    let offer = call(
        "POST",
        &athlete_url(host, &id, "/grant-offers"),
        &owner,
        Some(json!({ "permissions": permissions, "client_id": COACH_APP })),
        None,
    );
    assert_eq!(offer.status, 201, "{}", offer.json);
    let coach = token("coach-1", COACH_APP);
    let accepted = call(
        "POST",
        &format!("{}/v1/grant-offers/accept", host.url),
        &coach,
        Some(json!({ "code": offer.json["code"] })),
        None,
    );
    let grant_id = accepted.json["grant"]["grant_id"].as_str().unwrap().to_string();

    // Details, without GPS: no route, and the power recording with its readings.
    let detail = call("GET", &athlete_url(host, &id, &format!("/workouts/{DEMO_WORKOUT}")), &coach, None, None);
    assert_eq!(detail.status, 200, "{}", detail.json);
    assert!(detail.json["record"]["data"].get("route").is_none());
    let recordings = detail.json["recordings"].as_array().unwrap();
    assert!(recordings
        .iter()
        .any(|recording| recording["record_id"] == DEMO_POWER && recording["quantity"] == "power"));
    let readings = call("GET", &athlete_url(host, &id, &format!("/recordings/{DEMO_POWER}")), &coach, None, None);
    assert_eq!(readings.status, 200, "{}", readings.json);
    assert_eq!(
        readings.json["offsets_ms"].as_array().unwrap().len(),
        readings.json["values"].as_array().unwrap().len()
    );
    assert!(!readings.json["values"].as_array().unwrap().is_empty());

    // Problem reports are injuries and illnesses only.
    let problems = call("GET", &athlete_url(host, &id, "/problem-reports"), &coach, None, None);
    assert_eq!(problems.status, 200, "{}", problems.json);
    let types: BTreeSet<String> = problems.json["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["data"]["report_type"].as_str().unwrap().to_string())
        .collect();
    assert!(types.contains("injury") && types.iter().all(|kind| kind == "injury" || kind == "illness"), "{types:?}");

    // The training setup, then programming: a threshold, and approvals.
    let setup = call("GET", &athlete_url(host, &id, "/training-setup"), &coach, None, None);
    assert_eq!(setup.status, 200, "{}", setup.json);
    let records = setup.json["records"].as_array().unwrap();
    let of_type = |kind: &str| records.iter().find(|record| record["record_type"] == kind).cloned();
    assert!(of_type("intensity_reference").is_some() && of_type("event").is_some());
    let threshold = json!({ "record_type": "intensity_reference", "data": {
        "quantity": "threshold_power", "value": 255, "unit": "W", "sport": "cycling", "machine": "none",
        "effective_date": "2026-12-01", "basis": "set", "method": "coach_statement" } });
    assert_eq!(call("POST", &athlete_url(host, &id, "/programming"), &coach, Some(threshold), Some("t-1")).status, 201);
    let event = of_type("event").unwrap();
    let not_a_plan = json!({ "record_type": "approval", "data": { "subjects": [{ "record_id": event["record_id"], "revision": event["current_revision"] }] } });
    assert_eq!(
        call("POST", &athlete_url(host, &id, "/programming"), &coach, Some(not_a_plan), Some("a-1")).status,
        422
    );
    let plan = of_type("training_plan").unwrap();
    let approval = json!({ "record_type": "approval", "data": { "subjects": [{ "record_id": plan["record_id"], "revision": plan["current_revision"] }] } });
    let approved = call("POST", &athlete_url(host, &id, "/programming"), &coach, Some(approval), Some("a-2"));
    assert_eq!(approved.status, 201, "{}", approved.json);

    // The athlete switches permissions off; adding one needs a new offer.
    let grants_url = athlete_url(host, &id, &format!("/grants/{grant_id}/permissions"));
    let widen = call("PUT", &grants_url, &owner, Some(json!({ "permissions": ["read_gps_routes"] })), None);
    assert_eq!(widen.status, 422, "{}", widen.json);
    let narrowed = call("PUT", &grants_url, &owner, Some(json!({ "permissions": ["read_workout_summaries"] })), None);
    assert_eq!(narrowed.status, 200, "{}", narrowed.json);
    assert_eq!(narrowed.json["grant"]["permissions"], json!(["read_workout_summaries"]));
    assert_eq!(call("GET", &athlete_url(host, &id, "/training-setup"), &coach, None, None).status, 403);
    assert_eq!(call("GET", &athlete_url(host, &id, "/workouts"), &coach, None, None).status, 200);
    assert_eq!(call("GET", &grants_url, &coach, None, None).status, 405);
}

#[test]
fn directory_mode_a_coach_sees_and_adds_only_what_the_seven_permissions_allow() {
    seven_permissions(&directory_host().hosts[0]);
}

#[test]
fn remote_mode_a_coach_sees_and_adds_only_what_the_seven_permissions_allow() {
    seven_permissions(&remote_hosts(1).hosts[0]);
}
