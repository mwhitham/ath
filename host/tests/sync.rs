//! Two devices keep local copies of one hosted record in step (3.0.0 spec section
//! 11, D313): each works offline, sends its changes, and receives the other's,
//! through the host. A record changed on both is held until the person chooses.
//! Directory mode, and remote mode with each device on its own host copy. Every
//! record is invented.

mod support;

use std::path::{Path, PathBuf};

use athleticstandard::model::*;
use athleticstandard::package::sync::Keep;
use athleticstandard::runtime::host_sync::{self, Host as Client};
use athleticstandard::store::recording::RecordingReadings;
use athleticstandard::store::{Changes, Correction, ExtensionsUpdate, NewRecord, OpenOptions, Store};
use serde_json::json;
use support::*;

const NOTE: &str = "01890f3e-e7d3-7cc0-88c8-0000000000f1";
const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-0000000000f2";
const POWER: &str = "01890f3e-e7d3-7cc0-88c8-0000000000f3";
const START: &str = "2026-06-01T07:00:00.000Z";

fn decode(record_type: RecordType, value: serde_json::Value) -> RecordData {
    RecordData::decode(record_type, &athleticstandard::json::parse(&value.to_string()).unwrap()).unwrap()
}

fn open(path: &Path) -> Store {
    Store::open(path, OpenOptions::default()).unwrap()
}

fn log(path: &Path, record_id: &str, note: &str) {
    open(path)
        .apply(Changes {
            creates: vec![NewRecord {
                record_id: Some(record_id.into()),
                ..NewRecord::new(decode(RecordType::AthleteReport, report(note)), RecordActor::Athlete)
            }],
            ..Changes::default()
        })
        .unwrap();
}

fn correct(path: &Path, record_id: &str, note: &str) {
    let mut store = open(path);
    let current = store.get_record(record_id).unwrap().unwrap();
    store
        .apply(Changes {
            corrections: vec![Correction {
                record_id: record_id.into(),
                expected_revision: current.current_revision,
                data: decode(RecordType::AthleteReport, report(note)),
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

fn note_of(path: &Path, record_id: &str) -> String {
    match open(path).get_record(record_id).unwrap().unwrap().data {
        RecordData::AthleteReport(data) => data.note.unwrap_or_default(),
        other => panic!("{other:?}"),
    }
}

fn history(path: &Path, record_id: &str) -> Vec<String> {
    open(path)
        .revisions(record_id)
        .unwrap()
        .iter()
        .map(|revision| athleticstandard::json::to_string(&revision.to_value()))
        .collect()
}

/// The main package document of a database, without its database revision,
/// which each copy counts for itself.
fn main_document(path: &Path) -> serde_json::Value {
    let folder = temporary("ath-host-sync-export-").join("package");
    athleticstandard::package::export_package(&open(path), &folder, &Default::default()).unwrap();
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(folder.join("athlete.ath.json")).unwrap()).unwrap();
    value.as_object_mut().unwrap().remove("database_revision");
    value
}

fn host_document(host: &Host, owner: &str, id: &str) -> serde_json::Value {
    let zip = call("GET", &format!("{}/v1/athletes/{id}/export", host.url), owner, None, None);
    assert_eq!(zip.status, 200);
    let (path, _) = open_on_another_device(&zip.bytes);
    main_document(&path)
}

fn device(host: &Host, owner: &str, name: &str) -> PathBuf {
    let path = temporary(&format!("ath-host-sync-{name}-")).join("athlete.ath.sqlite");
    let connected = host_sync::connect(&Client::new(&host.url, owner), None, &path, None, None).unwrap();
    assert!(connected.record_count > 0);
    path
}

fn two_devices(phone_host: &Host, laptop_host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = {
        let reply = call("POST", &format!("{}/v1/athletes", phone_host.url), &owner, Some(json!({})), None);
        reply.json["athlete_id"].as_str().unwrap().to_string()
    };
    let loaded =
        send_bytes("PUT", &format!("{}/v1/athletes/{id}/package", phone_host.url), &owner, &demo_package_zip());
    assert_eq!(loaded.status, 200, "{}", loaded.json);
    let phone = device(phone_host, &owner, "phone");
    let laptop = device(laptop_host, &owner, "laptop");
    let phone_client = Client::new(&phone_host.url, &owner);
    let laptop_client = Client::new(&laptop_host.url, &owner);
    let connection = host_sync::read_connection(&phone).unwrap();
    assert_eq!(connection.athlete_id, id);

    // The phone logs offline, then syncs; the laptop receives it.
    log(&phone, NOTE, "Logged on the phone.");
    assert_eq!(host_sync::status(&phone).unwrap().unsent, 1);
    let sent = host_sync::sync(&phone_client, &phone).unwrap();
    assert_eq!((sent.sent, sent.received), (1, 0));
    assert_eq!(host_sync::status(&phone).unwrap().unsent, 0);
    let received = host_sync::sync(&laptop_client, &laptop).unwrap();
    assert_eq!(received.received, 1);
    assert_eq!(history(&laptop, NOTE), history(&phone, NOTE));

    // A ride with its readings goes the same way, through the bucket in remote mode.
    let receipt = json!({ "timestamp_text": START, "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" });
    let readings: Vec<Reading> = (0..10_800u64)
        .map(|second| Reading {
            offset_ms: second * 1000,
            value: ReadingValue::Number(180.0 + (second * 37 % 90) as f64),
            duration_ms: None,
        })
        .collect();
    open(&phone)
        .apply(Changes {
            creates: vec![
                NewRecord {
                    record_id: Some(SOURCE.into()),
                    ..NewRecord::new(
                        decode(RecordType::Source, json!({ "source_type": "wearable", "data_writer": "Example bike computer", "data_route": "fit_file" })),
                        RecordActor::Athlete,
                    )
                },
                NewRecord {
                    record_id: Some(POWER.into()),
                    ..NewRecord::new(
                        decode(
                            RecordType::DeviceRecording,
                            json!({ "source_id": SOURCE, "received_at": START, "received_at_basis": "import_time",
                                "quantity": "power", "unit": "W", "reading_kind": "instant", "start_at": START,
                                "end_at": START, "input_start_timestamp": receipt, "window_ms": 1, "reading_count": 0,
                                "blocks": [] }),
                        ),
                        RecordActor::Athlete,
                    )
                },
            ],
            recording_readings: vec![RecordingReadings { record_id: POWER.into(), readings: readings.clone() }],
            ..Changes::default()
        })
        .unwrap();
    assert_eq!(host_sync::sync(&phone_client, &phone).unwrap().sent, 2);
    host_sync::sync(&laptop_client, &laptop).unwrap();
    assert_eq!(open(&laptop).recording_readings(POWER, None).unwrap(), readings);

    // A change another app made on the host arrives too.
    let other = call(
        "POST",
        &format!("{}/v1/athletes/{id}/records", laptop_host.url),
        &owner,
        Some(json!({ "record_type": "athlete_report", "data": report("Written in a web app.") })),
        Some("web-1"),
    );
    assert_eq!(other.status, 201, "{}", other.json);
    let web_note = other.json["records"][0]["record_id"].as_str().unwrap().to_string();
    assert_eq!(host_sync::sync(&phone_client, &phone).unwrap().received, 1);
    assert_eq!(note_of(&phone, &web_note), "Written in a web app.");

    // Both devices correct one record offline. The phone sends first; the laptop
    // holds the record and keeps its own version until the person chooses.
    host_sync::sync(&laptop_client, &laptop).unwrap();
    correct(&phone, NOTE, "The phone's version.");
    correct(&laptop, NOTE, "The laptop's version.");
    host_sync::sync(&phone_client, &phone).unwrap();
    let held = host_sync::sync(&laptop_client, &laptop).unwrap();
    assert_eq!(held.held, vec![NOTE.to_string()]);
    assert_eq!(note_of(&laptop, NOTE), "The laptop's version.");
    assert_eq!(host_sync::status(&laptop).unwrap().held, vec![NOTE.to_string()]);
    // Syncing again changes nothing while the record waits.
    assert_eq!(host_sync::sync(&laptop_client, &laptop).unwrap().sent, 0);
    host_sync::resolve(&laptop, NOTE, Keep::Mine).unwrap();
    assert!(host_sync::status(&laptop).unwrap().held.is_empty());
    host_sync::sync(&laptop_client, &laptop).unwrap();
    host_sync::sync(&phone_client, &phone).unwrap();
    assert_eq!(note_of(&phone, NOTE), "The laptop's version.");
    let three = history(&phone, NOTE);
    assert_eq!(three.len(), 3, "both versions stay in the history");
    assert_eq!(history(&laptop, NOTE), three);

    // An erasure on the phone reaches the host and the laptop.
    {
        let mut store = open(&phone);
        let current = store.get_record(&web_note).unwrap().unwrap();
        let preview = athleticstandard::package::preview_erasure(&store, &web_note, current.current_revision).unwrap();
        athleticstandard::package::erase_record(&mut store, &preview, ErasureReasonCode::AthleteRequest, None).unwrap();
    }
    host_sync::sync(&phone_client, &phone).unwrap();
    let gone = call("GET", &format!("{}/v1/athletes/{id}/records/{web_note}", phone_host.url), &owner, None, None);
    assert_eq!(gone.status, 404);
    assert_eq!(host_sync::sync(&laptop_client, &laptop).unwrap().erased, vec![web_note.clone()]);

    // All three copies hold the same record.
    let on_host = host_document(phone_host, &owner, &id);
    assert_eq!(main_document(&phone), on_host);
    assert_eq!(main_document(&laptop), on_host);

    // An owner cannot write a coach's authorship through a sync.
    let forged = decode(
        RecordType::CoachingNote,
        json!({ "authorship": { "author": { "author_type": "coach", "coach": "Example Coach", "coach_id": "6f1c2e4a-3b5d-4c7e-9f80-1a2b3c4d5e6f" },
            "authored_at": "2026-11-21T08:00:00.000Z", "evidence": [], "content_version": 1, "status": "active" },
            "title": "Deload week", "note": "Not from the coach." }),
    );
    open(&laptop)
        .apply(Changes { creates: vec![NewRecord::new(forged, RecordActor::Athlete)], ..Changes::default() })
        .unwrap();
    let refused = host_sync::sync(&laptop_client, &laptop).unwrap_err();
    assert!(refused.to_string().contains("Only the host writes a coach's authorship"), "{refused}");
    assert_eq!(host_document(phone_host, &owner, &id), on_host);
}

#[test]
fn directory_mode_two_devices_stay_in_step() {
    let jwks = key_server();
    let host = host(config(&temporary("ath-host-sync-dir-"), Mode::Directory, &jwks));
    two_devices(&host, &host);
}

#[test]
fn remote_mode_two_devices_stay_in_step_through_two_host_copies() {
    let jwks = key_server();
    let (bucket_url, _bucket) = bucket_server();
    let server = temporary("ath-host-sync-server-");
    let hosts: Vec<Host> = (0..2)
        .map(|_| {
            host(config(
                &temporary("ath-host-sync-remote-"),
                Mode::LocalServer { server: &server, bucket: &bucket_url },
                &jwks,
            ))
        })
        .collect();
    two_devices(&hosts[0], &hosts[1]);
}

#[test]
fn the_owner_signs_in_through_the_browser_and_connects() {
    use athleticstandard::runtime::sign_in;
    let jwks = key_server();
    // A host at its own address, as a real one is: `ath` signs in only to a
    // host whose metadata names the address it read it from (RFC 9728).
    let host = host_at_its_address(config(&temporary("ath-host-sign-in-"), Mode::Directory, &jwks));
    let owner = token_for(&host.url, "athlete-1", ATHLETE_APP);
    let reply = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    assert_eq!(reply.status, 201);

    // The host names its own address for tokens.
    let (resource, issuer) = sign_in::host_resource(&host.url).unwrap();
    assert_eq!((resource.as_str(), issuer.as_str()), (host.url.as_str(), ISSUER));

    let provider = sign_in::discover(&sign_in_provider()).unwrap();
    // The "browser" follows the provider's redirect to the loopback address.
    let mut browser = |address: &str| -> athleticstandard::Result<()> {
        ureq::get(address).call().map_err(|error| athleticstandard::Error::other(error.to_string()))?;
        Ok(())
    };
    let tokens =
        sign_in::sign_in(&provider, ATHLETE_APP, &resource, &mut browser, std::time::Duration::from_secs(20)).unwrap();
    let refresh_token = tokens.refresh_token.clone().unwrap();

    let path = temporary("ath-host-sign-in-device-").join("athlete.ath.sqlite");
    host_sync::connect(
        &Client::new(&host.url, &tokens.access_token),
        None,
        &path,
        Some(&provider.issuer),
        Some(ATHLETE_APP),
    )
    .unwrap();
    let refreshed = sign_in::refresh(&provider, ATHLETE_APP, &resource, &refresh_token).unwrap();
    host_sync::sync(&Client::new(&host.url, &refreshed.access_token), &path).unwrap();

    // A browser answer for another sign-in is refused.
    let mut wrong = |address: &str| -> athleticstandard::Result<()> {
        let redirect = address.split("redirect_uri=").nth(1).unwrap().split('&').next().unwrap();
        let redirect = url::form_urlencoded::parse(format!("x={redirect}").as_bytes()).next().unwrap().1.into_owned();
        let _ = ureq::get(&format!("{redirect}?code=stolen&state=not-this-one")).call();
        Ok(())
    };
    let refused = sign_in::sign_in(&provider, ATHLETE_APP, &resource, &mut wrong, std::time::Duration::from_secs(20))
        .unwrap_err();
    assert!(refused.to_string().contains("did not match"), "{refused}");
}

/// Run `ath` in-process in `folder`, with an in-memory password store and a
/// "browser" that follows the sign-in provider's redirect.
fn ath(
    folder: &Path,
    store: &std::rc::Rc<athleticstandard::runtime::keyring::MemorySecretStore>,
    argv: &[&str],
) -> (i32, String, String) {
    use athleticstandard::cli::runtime::{Io, Services, Terminal};
    fn follow(address: &str) -> Result<(), String> {
        ureq::get(address).call().map(|_| ()).map_err(|error| error.to_string())
    }
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let mut stdin: &[u8] = b"";
    let mut open_terminal = || None;
    let io = Io {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdin: &mut stdin,
        terminal: Terminal::default(),
        open_terminal: &mut open_terminal,
        cwd: folder.to_path_buf(),
        env: Default::default(),
    };
    let secret_store: std::rc::Rc<dyn athleticstandard::runtime::keyring::SecretStore> = store.clone();
    let services = Services { secret_store: Some(secret_store), open_browser: follow, ..Services::default() };
    let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
    let status = athleticstandard::cli::run(&argv, io, services);
    (status, String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

#[test]
fn ath_host_connects_syncs_and_disconnects() {
    use athleticstandard::runtime::keyring::{MemorySecretStore, SecretStore};
    let jwks = key_server();
    let host = host_at_its_address(config(&temporary("ath-host-cli-"), Mode::Directory, &jwks));
    let owner = token_for(&host.url, "athlete-1", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let provider = sign_in_provider();
    let folder = temporary("ath-host-cli-device-");
    let store = std::rc::Rc::new(MemorySecretStore::new());

    let (status, stdout, stderr) =
        ath(&folder, &store, &["host", "connect", &host.url, "--client-id", ATHLETE_APP, "--issuer", &provider]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    assert!(stdout.contains(&format!("to record {id}")), "{stdout}");
    assert!(store.get(&athleticstandard::runtime::sign_in::account(&host.url, &id)).is_some());
    let database = folder.join("athlete.ath.sqlite");

    // Connecting again over the same file is refused.
    let (status, _, stderr) =
        ath(&folder, &store, &["host", "connect", &host.url, "--client-id", ATHLETE_APP, "--issuer", &provider]);
    assert_eq!(status, 1);
    assert!(stderr.contains("already exists"), "{stderr}");

    log(&database, NOTE, "Logged offline.");
    let (status, stdout, _) = ath(&folder, &store, &["host", "status", "--json"]);
    assert_eq!(status, 0);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&stdout).unwrap()["unsent"], 1);

    // The sync signs in with the saved refresh token, without the browser.
    let (status, stdout, stderr) = ath(&folder, &store, &["host", "sync"]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    assert!(stdout.contains("received 0 changed records; sent 1"), "{stdout}");
    let on_host = call("GET", &format!("{}/v1/athletes/{id}/records/{NOTE}", host.url), &owner, None, None);
    assert_eq!(on_host.status, 200);

    let (status, stdout, _) = ath(&folder, &store, &["host", "disconnect"]);
    assert_eq!(status, 0, "{stdout}");
    assert!(store.get(&athleticstandard::runtime::sign_in::account(&host.url, &id)).is_none());
    assert!(!host_sync::connection_file(&database).exists());
    assert!(database.exists(), "the local copy stays");
    let (status, _, stderr) = ath(&folder, &store, &["host", "sync"]);
    assert_eq!(status, 1);
    assert!(stderr.contains("not connected to a host"), "{stderr}");
}
