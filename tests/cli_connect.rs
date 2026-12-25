//! `ath connect`, `ath disconnect`, `ath pull`, and `ath sync` in process,
//! against fake providers on 127.0.0.1 (spec 3.2.0 sections 6.4 and 8).
//!
//! No test touches the real password store or the real scheduler: logins
//! live in a `MemorySecretStore`, and `ATH_SCHEDULER_FOLDER` points the
//! scheduler at a temporary folder. Waits are recorded, not slept. Every
//! key, token, and value is invented.

mod common;
mod connect_support;
#[path = "../connect/tests/support/fake_server.rs"]
mod fake_server;

use std::io::BufRead;
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;

use athleticstandard::cli::{self, Io, Services, Terminal};
use athleticstandard::runtime::keyring::{MemorySecretStore, SecretStore};
use athleticstandard_connect::login::Login;
use athleticstandard_connect::pace::RecordingWaiter;
use common::{private_folder, Output, Session};
use fake_server::{Answer, FakeServer, Seen};
use serde_json::{json, Value};

const SECRET: &str = "invented-client-secret-77";
const TOKEN: &str = "invented-access-token-55";
const GARMIN_KEY: &str = "invented-garmin-key-31";
/// 2026-08-12T00:00:00Z: the invented pages fall within every history limit.
const NOW: i64 = 1_786_492_800;

/// A folder with a new database, and a session whose services point every
/// provider at `root`.
fn setup(root: &str, store: Rc<MemorySecretStore>) -> (common::Folder, Session) {
    let folder = private_folder();
    let init = Session::piped(folder.path()).run(&["init", "-y", "--no-skill"]);
    assert_eq!(init.status, 0, "{}", init.stderr);
    let mut session = Session::piped(folder.path());
    session.services = Services {
        secret_store: Some(store),
        connect_root: Some(root.to_string()),
        connect_waiter: Some(Rc::new(RecordingWaiter::new())),
        connect_callback_port: Some(0),
        connect_now: Some(NOW),
        prompt_secret: |_, _| Ok(SECRET.to_string()),
        open_browser: follow_redirects,
        ..Services::default()
    };
    session.env.insert("ATH_SCHEDULER_FOLDER".into(), folder.path().join("scheduler").display().to_string());
    (folder, session)
}

/// The browser: follow the provider's redirect back to `ath`.
fn follow_redirects(address: &str) -> Result<(), String> {
    ureq::get(address).call().map(|_| ()).map_err(|error| error.to_string())
}

fn saved_login(store: &MemorySecretStore, account: &str) -> Login {
    serde_json::from_str(&store.get(account).unwrap()).unwrap()
}

fn signed_in(store: &MemorySecretStore, account: &str) {
    let login = Login {
        client_id: Some("invented-client".into()),
        client_secret: Some(SECRET.into()),
        access_token: Some(TOKEN.into()),
        user_id: Some("4242".into()),
        ..Login::default()
    };
    store.set(account, &serde_json::to_string(&login).unwrap()).unwrap();
}

fn count(folder: &Path, record_type: &str) -> i64 {
    let connection = rusqlite::Connection::open(folder.join("athlete.ath.sqlite")).unwrap();
    connection
        .query_row("SELECT COUNT(*) FROM records WHERE record_type = ?1 AND is_deleted = 0", [record_type], |row| {
            row.get(0)
        })
        .unwrap()
}

fn assert_no_secret(output: &Output) {
    for secret in [SECRET, TOKEN, GARMIN_KEY, "aaaa.bbbbbbbb.cccc"] {
        assert!(!output.stdout.contains(secret) && !output.stderr.contains(secret), "{secret} was printed");
    }
}

/// The items of an invented page.
fn items(provider: &str, kind: &str) -> Vec<Value> {
    connect_support::page(provider, kind).items
}

fn polar_server() -> FakeServer {
    FakeServer::start(|seen: &Seen| {
        let path = seen.path();
        match (seen.method.as_str(), path) {
            ("GET", "/oauth2/authorization") => {
                let redirect = seen.param("redirect_uri").unwrap();
                let state = seen.param("state").unwrap();
                Answer::text(302, "").header("Location", &format!("{redirect}?code=code-1&state={state}"))
            }
            ("POST", "/v2/oauth2/token") => Answer::json(200, json!({"access_token": TOKEN, "x_user_id": 4242})),
            ("POST", "/v3/users") => Answer::json(200, json!({})),
            ("DELETE", "/v3/users/4242") => Answer::text(204, ""),
            ("GET", "/v3/exercises") => Answer::json(200, Value::Array(items("polar", "exercises"))),
            ("GET", "/v3/users/sleep/available") => {
                Answer::json(200, json!({"available": [{"date": "2026-08-09"}, {"date": "2026-08-10"}]}))
            }
            ("GET", path) if path.starts_with("/v3/users/sleep/") => {
                let date = path.trim_start_matches("/v3/users/sleep/");
                match items("polar", "sleep").into_iter().find(|night| night["date"] == date) {
                    Some(night) => Answer::json(200, night),
                    None => Answer::text(404, ""),
                }
            }
            ("GET", "/v3/users/nightly-recharge") => {
                Answer::json(200, json!({"recharges": items("polar", "nightly_recharge")}))
            }
            ("GET", "/v3/users/activities") => Answer::json(200, Value::Array(items("polar", "activity"))),
            ("GET", "/v3/users/cardio-load/date") => Answer::json(200, Value::Array(items("polar", "cardio_load"))),
            ("GET", "/v3/users/physical-info") => Answer::json(200, items("polar", "physical_info")[0].clone()),
            _ => Answer::text(404, ""),
        }
    })
}

#[test]
fn connect_list_prints_the_sync_table() {
    let (_folder, session) = setup("http://127.0.0.1:9", Rc::new(MemorySecretStore::new()));
    let text = session.run(&["connect", "list"]);
    assert_eq!(text.status, 0, "{}", text.stderr);
    assert!(text.stdout.contains("ath connect polar"));
    assert!(text.stdout.contains("why not: Its API agreement from 1 June 2026"));
    let rows: Value = serde_json::from_str(&session.run(&["connect", "list", "--json"]).stdout).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), athleticstandard_connect::providers::SYNC_TABLE.len());
    assert_eq!(rows[6]["provider"], "Strava");
    assert_eq!(rows[6]["who_decided"], "The provider's terms");
}

#[test]
fn connect_polar_signs_in_through_the_browser_and_saves_the_login() {
    let server = polar_server();
    let store = Rc::new(MemorySecretStore::new());
    let (_folder, session) = setup(&server.root, store.clone());
    let output = session.run(&["connect", "polar", "--client-id", "invented-client"]);
    assert_eq!(output.status, 0, "{}", output.stderr);
    assert!(output.stdout.contains("connected Polar. Nothing was read yet"), "{}", output.stdout);
    assert_no_secret(&output);
    let login = saved_login(&store, "connect:polar");
    assert_eq!(login.client_id.as_deref(), Some("invented-client"));
    assert_eq!(login.client_secret.as_deref(), Some(SECRET));
    assert_eq!(login.access_token.as_deref(), Some(TOKEN));
    assert_eq!(login.user_id.as_deref(), Some("4242"));
    let token = &server.seen_at("/v2/oauth2/token")[0];
    assert!(token.header("authorization").unwrap().starts_with("Basic "));
    assert_eq!(token.param("code").as_deref(), Some("code-1"));
    assert_eq!(server.seen_at("/v3/users").len(), 1, "the athlete is registered with the app");
    // Connecting switches no scheduled pull on (D356).
    let status = session.run(&["sync", "status"]);
    assert!(status.stdout.contains("No scheduled pulls"), "{}", status.stdout);
}

/// Answers the terminal's question with the address the browser lands on,
/// after following the authorize address the command opened.
struct PastedAddress {
    line: Option<std::io::Cursor<Vec<u8>>>,
}

static OPENED: Mutex<Option<String>> = Mutex::new(None);

fn remember(address: &str) -> Result<(), String> {
    *OPENED.lock().unwrap() = Some(address.to_string());
    Ok(())
}

impl std::io::Read for PastedAddress {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let line = self.line.get_or_insert_with(|| {
            let address = OPENED.lock().unwrap().clone().unwrap();
            let agent = ureq::AgentBuilder::new().redirects(0).build();
            let response = agent.get(&address).call().unwrap();
            std::io::Cursor::new(format!("{}\n", response.header("location").unwrap()).into_bytes())
        });
        std::io::Read::read(line, buffer)
    }
}

impl BufRead for PastedAddress {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.line.is_none() {
            let mut probe = [0u8; 0];
            std::io::Read::read(self, &mut probe)?;
        }
        self.line.as_mut().unwrap().fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        if let Some(line) = &mut self.line {
            line.consume(amount);
        }
    }
}

#[test]
fn connect_withings_asks_for_the_address_the_browser_lands_on() {
    let server = FakeServer::start(|seen: &Seen| match seen.path() {
        "/oauth2_user/authorize2" => {
            let redirect = seen.param("redirect_uri").unwrap();
            let state = seen.param("state").unwrap();
            Answer::text(302, "").header("Location", &format!("{redirect}?code=code-7&state={state}"))
        }
        "/v2/oauth2" => {
            assert_eq!(seen.param("action").as_deref(), Some("requesttoken"));
            assert_eq!(seen.param("client_secret").as_deref(), Some(SECRET));
            Answer::json(
                200,
                json!({"status": 0, "body": {"access_token": TOKEN, "refresh_token": "refresh-1", "expires_in": 10800, "userid": 77}}),
            )
        }
        _ => Answer::text(404, ""),
    });
    let store = Rc::new(MemorySecretStore::new());
    let (folder, mut session) = setup(&server.root, store.clone());
    session.services.open_browser = remember;
    session.terminal = Terminal { stdin: true, stdout: true, stderr: true, stdout_columns: None, stderr_columns: None };
    let argv: Vec<String> =
        ["connect", "withings", "--client-id", "invented-client", "--redirect-uri", "https://example.org/back"]
            .iter()
            .map(ToString::to_string)
            .collect();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut stdin = PastedAddress { line: None };
    let mut open_terminal = || -> Option<Box<dyn BufRead>> { None };
    let io = Io {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdin: &mut stdin,
        terminal: session.terminal,
        open_terminal: &mut open_terminal,
        cwd: folder.path().to_path_buf(),
        env: session.env.clone(),
    };
    let status = cli::run(&argv, io, session.services.clone());
    let (stdout, stderr) = (String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap());
    assert_eq!(status, 0, "{stderr}");
    assert!(stdout.contains("Paste the address the browser landed on"), "{stdout}");
    assert!(!stdout.contains(SECRET) && !stdout.contains(TOKEN) && !stderr.contains(TOKEN));
    let login = saved_login(&store, "connect:withings");
    assert_eq!(login.refresh_token.as_deref(), Some("refresh-1"));
    assert_eq!(login.redirect_uri.as_deref(), Some("https://example.org/back"));
    assert_eq!(login.connected_at, Some(NOW));
    assert_eq!(login.expires_at, Some(NOW + 10800));
}

#[test]
fn connect_garmin_checks_the_key_before_saving_it() {
    let server = FakeServer::start(|seen: &Seen| {
        if seen.header("authorization") == Some(&format!("ApiKey {GARMIN_KEY}")) {
            Answer::text(200, "aaaa.bbbbbbbb.cccc")
        } else {
            Answer::text(401, "no")
        }
    });
    let store = Rc::new(MemorySecretStore::new());
    let (_folder, mut session) = setup(&server.root, store.clone());
    session.services.prompt_secret = |_, _| Ok("a-wrong-key".to_string());
    let refused = session.run(&["connect", "garmin"]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("Garmin did not accept the key, so nothing was saved"), "{}", refused.stderr);
    assert!(!refused.stderr.contains("a-wrong-key"));
    assert!(store.get("garmin").is_none());
    session.services.prompt_secret = |_, _| Ok(GARMIN_KEY.to_string());
    let output = session.run(&["connect", "garmin"]);
    assert_eq!(output.status, 0, "{}", output.stderr);
    assert_eq!(store.get("garmin").as_deref(), Some(GARMIN_KEY));
    assert!(saved_login(&store, "connect:garmin").api_key.is_none(), "the key is kept only under its own account");
    assert_no_secret(&output);
}

#[test]
fn pull_polar_previews_then_writes_records_and_a_route() {
    let server = polar_server();
    let store = Rc::new(MemorySecretStore::new());
    signed_in(&store, "connect:polar");
    let (folder, session) = setup(&server.root, store);
    let range = ["--from", "2026-08-01", "--to", "2026-08-11"];
    let preview = session.run(&[&["pull", "polar"][..], &range].concat());
    assert_eq!(preview.status, 0, "{}", preview.stderr);
    assert!(preview.stdout.contains("exercises 2026-08-01 to 2026-08-11: 8 new, 0 changed"), "{}", preview.stdout);
    assert!(preview.stdout.ends_with("nothing written; pass --yes after reviewing this preview\n"));
    assert_eq!(count(folder.path(), "workout_session"), 0);
    let written = session.run(&[&["pull", "polar", "--yes", "--json"][..], &range].concat());
    assert_eq!(written.status, 0, "{}", written.stderr);
    assert_no_secret(&written);
    let report: Value = serde_json::from_str(&written.stdout).unwrap();
    assert_eq!(report["write_confirmed"], true);
    assert_eq!(report["providers"][0]["provider"], "polar");
    assert_eq!(count(folder.path(), "workout_session"), 2);
    assert_eq!(count(folder.path(), "sleep_session"), 2);
    let connection = rusqlite::Connection::open(folder.path().join("athlete.ath.sqlite")).unwrap();
    let positions: i64 = connection
        .query_row("SELECT COUNT(*) FROM device_recordings WHERE quantity = 'position'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(positions, 1, "the pulled workout has its route as a position recording");
    // Pulling again stores nothing twice.
    let again = session.run(&[&["pull", "polar", "--yes", "--json"][..], &range].concat());
    let report: Value = serde_json::from_str(&again.stdout).unwrap();
    let new: u64 =
        report["providers"][0]["kinds"].as_array().unwrap().iter().map(|kind| kind["new"].as_u64().unwrap()).sum();
    assert_eq!(new, 0);
    // A later pull without --from starts 3 days before the newest stored
    // record of each kind; no position is saved between runs.
    let later = session.run(&["pull", "polar", "--json"]);
    let report: Value = serde_json::from_str(&later.stdout).unwrap();
    let kinds = report["providers"][0]["kinds"].as_array().unwrap();
    let from =
        |name: &str| kinds.iter().find(|kind| kind["kind"] == name).unwrap()["from"].as_str().unwrap().to_string();
    assert_eq!(from("exercises"), "2026-08-07", "the newest workout started on 2026-08-10");
    assert_eq!(from("sleep"), "2026-08-06", "the newest sleep started on 2026-08-09 in UTC");
    assert_eq!(report["write_confirmed"], false);
}

#[test]
fn a_test_root_must_be_on_this_computer() {
    let (_folder, mut session) = setup("http://127.0.0.1:9", Rc::new(MemorySecretStore::new()));
    session.services.connect_root = None;
    session.env.insert("ATH_CONNECT_BASE_URL".into(), "https://example.org".into());
    let refused = session.run(&["pull", "polar"]);
    assert_eq!(refused.status, 1);
    assert_eq!(
        refused.stderr,
        "ath: ATH_CONNECT_BASE_URL must name a test server on this computer, such as http://127.0.0.1:8080; nothing was sent\n"
    );
}

fn garmin_server() -> FakeServer {
    FakeServer::start(|seen: &Seen| {
        let path = seen.path().to_string();
        let item = |kind: &str, field: &str, value: &str| {
            items("garmin", kind).into_iter().find(|item| {
                item.pointer(field).map(|found| found.as_str().map(str::to_string).unwrap_or_else(|| found.to_string()))
                    == Some(value.to_string())
            })
        };
        let answer = |found: Option<Value>| match found {
            Some(value) => Answer::json(200, value),
            None => Answer::text(404, ""),
        };
        match path.as_str() {
            "/personalapitoken-service/personal-api/personal-api-key/token" => Answer::text(200, "aaaa.bbbbbbbb.cccc"),
            "/usersummary-service/usersummary/daily" => {
                answer(item("daily", "/calendarDate", &seen.param("calendarDate").unwrap()))
            }
            "/wellness-service/wellness/dailySleepData" => {
                answer(item("sleep", "/dailySleepDTO/calendarDate", &seen.param("date").unwrap()))
            }
            path if path.starts_with("/wellness-service/wellness/dailyStress/") => {
                answer(item("stress", "/calendarDate", path.rsplit('/').next().unwrap()))
            }
            path if path.starts_with("/hrv-service/hrv/") => {
                answer(item("hrv", "/hrvSummary/calendarDate", path.rsplit('/').next().unwrap()))
            }
            "/activitylist-service/activities/search/activities" => {
                if seen.param("start").as_deref() == Some("0") {
                    Answer::json(200, Value::Array(items("garmin", "activities")))
                } else {
                    Answer::json(200, json!([]))
                }
            }
            "/download-service/files/activity/70001" => Answer::text(302, "").header("Location", "/files/70001.zip"),
            "/files/70001.zip" => {
                Answer::bytes(connect_support::zipped("70001_ACTIVITY.fit", &connect_support::invented_ride()))
            }
            _ => Answer::text(404, ""),
        }
    })
}

#[test]
fn pull_garmin_reads_every_kind_and_the_fit_route() {
    let server = garmin_server();
    let store = Rc::new(MemorySecretStore::new());
    store.set("garmin", GARMIN_KEY).unwrap();
    let (folder, session) = setup(&server.root, store);
    let output = session.run(&["pull", "garmin", "--from", "2026-08-09", "--to", "2026-08-10", "--yes"]);
    assert_eq!(output.status, 0, "{}", output.stderr);
    assert_no_secret(&output);
    assert!(output.stdout.ends_with("written\n"), "{}", output.stdout);
    assert_eq!(count(folder.path(), "workout_session"), 2);
    assert!(count(folder.path(), "provider_summary") > 10);
    let connection = rusqlite::Connection::open(folder.path().join("athlete.ath.sqlite")).unwrap();
    let positions: i64 = connection
        .query_row("SELECT COUNT(*) FROM device_recordings WHERE quantity = 'position'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(positions, 1, "the pulled workout has its route as a position recording");
    // The key went only to the token request.
    for seen in server.seen() {
        let authorization = seen.header("authorization").unwrap_or_default().to_string();
        if seen.path().ends_with("/token") {
            assert_eq!(authorization, format!("ApiKey {GARMIN_KEY}"));
        } else {
            assert!(!authorization.contains(GARMIN_KEY), "{}", seen.path());
        }
    }
}

#[test]
fn pull_all_carries_on_when_one_provider_stops() {
    // Polar keeps asking to slow down; WHOOP answers.
    let server = FakeServer::start(|seen: &Seen| {
        let records = |kind: &str| Answer::json(200, json!({"records": items("whoop", kind), "next_token": null}));
        match seen.path() {
            "/developer/v2/cycle" => records("cycles"),
            "/developer/v2/recovery" => records("recovery"),
            "/developer/v2/activity/sleep" => records("sleep"),
            "/developer/v2/activity/workout" => records("workouts"),
            "/developer/v2/user/measurement/body" => Answer::json(200, items("whoop", "body")[0].clone()),
            _ => Answer::json(429, json!({})),
        }
    });
    let store = Rc::new(MemorySecretStore::new());
    signed_in(&store, "connect:polar");
    signed_in(&store, "connect:whoop");
    let (folder, session) = setup(&server.root, store);
    let output = session.run(&["pull", "--all", "--from", "2026-08-01", "--to", "2026-08-11", "--yes", "--json"]);
    assert_eq!(output.status, 1, "{}", output.stderr);
    let report: Value = serde_json::from_str(&output.stdout).unwrap();
    assert_eq!(report["providers"][0]["provider"], "polar");
    assert_eq!(
        report["providers"][0]["stopped"],
        "Polar asked ath to slow down three times, so Polar stops for this run. Try again later"
    );
    assert_eq!(report["providers"][1]["provider"], "whoop");
    assert!(report["providers"][1]["stopped"].is_null());
    assert_eq!(count(folder.path(), "workout_session"), 1, "WHOOP was written after Polar stopped");
}

#[test]
fn disconnect_cancels_the_login_then_deletes_it_and_switches_sync_off() {
    let server = polar_server();
    let store = Rc::new(MemorySecretStore::new());
    signed_in(&store, "connect:polar");
    let (_folder, session) = setup(&server.root, store.clone());
    let on = session.run(&["sync", "on", "polar", "--yes"]);
    assert_eq!(on.status, 0, "{}", on.stderr);
    let output = session.run(&["disconnect", "polar"]);
    assert_eq!(output.status, 0, "{}", output.stderr);
    assert!(output.stdout.contains("cancelled the Polar login at Polar"), "{}", output.stdout);
    assert!(output.stdout.contains("Records already pulled stay"));
    assert!(output.stdout.contains("switched off 1 scheduled pull(s) of Polar"));
    assert_eq!(server.seen_at("/v3/users/4242")[0].method, "DELETE");
    assert!(store.get("connect:polar").is_none());
    assert!(session.run(&["sync", "status"]).stdout.contains("No scheduled pulls"));
}

#[test]
fn sync_is_off_until_confirmed_and_lists_each_provider_with_its_off_switch() {
    let store = Rc::new(MemorySecretStore::new());
    let (folder, session) = setup("http://127.0.0.1:9", store.clone());
    let unconnected = session.run(&["sync", "on", "polar", "--yes"]);
    assert_eq!(unconnected.status, 1);
    assert!(unconnected.stderr.contains("Polar is not connected"), "{}", unconnected.stderr);
    signed_in(&store, "connect:polar");
    let no_terminal = session.run(&["sync", "on", "polar"]);
    assert_eq!(no_terminal.status, 1);
    assert!(no_terminal.stdout.contains("Every 6 hours it runs:"), "{}", no_terminal.stdout);
    assert!(no_terminal.stderr.contains("there is no terminal to ask on"), "{}", no_terminal.stderr);
    let declined = Session {
        terminal: Terminal { stdout: true, stdin: true, ..Terminal::default() },
        stdin: b"n\n".to_vec(),
        ..session.clone()
    };
    assert!(declined.run(&["sync", "on", "polar"]).stdout.contains("nothing changed"));
    assert!(std::fs::read_dir(folder.path().join("scheduler")).map_or(true, |mut entries| entries.next().is_none()));
    let accepted = Session { stdin: b"yes\n".to_vec(), ..declined.clone() };
    let on = accepted.run(&["sync", "on", "polar"]);
    assert_eq!(on.status, 0, "{}", on.stderr);
    assert!(on.stdout.contains("scheduled pulls of Polar are on, every 6 hours"), "{}", on.stdout);
    let entry: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::fs::read_dir(folder.path().join("scheduler")).unwrap().next().unwrap().unwrap().path(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        entry["arguments"].as_array().unwrap()[0..4],
        [json!("pull"), json!("polar"), json!("--yes"), json!("--file")]
    );
    let status = session.run(&["sync", "status"]);
    assert!(status.stdout.contains("polar every 6 hours into"), "{}", status.stdout);
    assert!(status.stdout.contains("Off: ath sync off polar"));
    let connect_status = session.run(&["connect", "status", "--json"]);
    let rows: Value = serde_json::from_str(&connect_status.stdout).unwrap();
    assert_eq!(rows[1]["state"], "connected");
    assert_eq!(rows[1]["scheduled_pulls"].as_array().unwrap().len(), 1);
    let off = session.run(&["sync", "off", "polar"]);
    assert!(off.stdout.contains("switched off scheduled pulls of Polar"), "{}", off.stdout);
    assert!(session.run(&["sync", "status"]).stdout.contains("No scheduled pulls"));
}

#[test]
fn sync_is_refused_while_a_sync_service_fetches_the_provider() {
    let host = FakeServer::start(|seen: &Seen| match seen.path() {
        "/v1/athletes/athlete-1/service-grants" => Answer::json(
            200,
            json!({"grants": [{"client_id": "invented-sync", "revoked_at": null, "providers": ["polar"]}]}),
        ),
        _ => Answer::text(404, ""),
    });
    let store = Rc::new(MemorySecretStore::new());
    signed_in(&store, "connect:polar");
    signed_in(&store, "connect:whoop");
    let (folder, mut session) = setup("http://127.0.0.1:9", store);
    let database = folder.path().join("athlete.ath.sqlite");
    let connection = json!({
        "host_url": host.root,
        "athlete_id": "athlete-1",
        "database_id": "invented",
        "received_revision": 0,
        "local_revision": 0,
    });
    std::fs::write(format!("{}.host.json", database.display()), connection.to_string()).unwrap();
    session.env.insert("ATH_HOST_TOKEN".into(), "invented-host-token".into());
    let refused = session.run(&["sync", "on", "polar", "--yes"]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("a sync service already fetches Polar for this record"), "{}", refused.stderr);
    let allowed = session.run(&["sync", "on", "whoop", "--yes"]);
    assert_eq!(allowed.status, 0, "{}", allowed.stderr);
    assert_eq!(
        host.seen_at("/v1/athletes/athlete-1/service-grants")[0].header("authorization"),
        Some("Bearer invented-host-token")
    );
}

#[test]
fn paired_polar_accounts_only_write_reviewed_pages_to_the_approved_file() {
    use athleticstandard::runtime::{
        record_sync::{Run, Slot, Target},
        scheduler::Scheduler,
    };
    use athleticstandard::store::{OpenOptions, Store};
    use athleticstandard_connect::ProviderId;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let epoch = Arc::new(AtomicUsize::new(0));
    let change = epoch.clone();
    let server = FakeServer::start(move |seen| {
        if seen.path() != "/v3/exercises" {
            return Answer::text(404, "");
        }
        let account = match seen.header("authorization") {
            Some("Bearer invented-polar-A") => 1,
            Some("Bearer invented-polar-B") => 2,
            _ => return Answer::text(403, ""),
        };
        let mut item = items("polar", "exercises").remove(0);
        item["distance"] = json!(1000 * account + change.load(Ordering::SeqCst));
        for point in item["route"].as_array_mut().unwrap() {
            point["latitude"] = json!(point["latitude"].as_f64().unwrap() + account as f64);
        }
        if change.load(Ordering::SeqCst) > 1 {
            item["id"] = json!(format!("later-account-{account}"));
            item["start_time"] = json!("2026-08-10T08:00:00");
            for point in item["route"].as_array_mut().unwrap() {
                point["time"] = json!(point["time"].as_str().unwrap().replace("2026-08-09", "2026-08-10"));
            }
            item["distance"] = json!(3000 * account + 2);
        }
        Answer::json(200, json!([item]))
    });
    let secrets = Rc::new(MemorySecretStore::new());
    signed_in(&secrets, "connect:polar");
    let (a, _) = setup(&server.root, secrets.clone());
    let (b, _) = setup(&server.root, secrets.clone());
    let scheduler = Scheduler::Folder(a.path().join("jobs"));
    let db_a = a.path().join("athlete.ath.sqlite").canonicalize().unwrap();
    let db_b = b.path().join("athlete.ath.sqlite").canonicalize().unwrap();
    let provider = ProviderId::Polar;
    let left = Target { path: &db_a, provider, secrets: secrets.clone(), scheduler: &scheduler };
    let right = Target { path: &db_b, provider, secrets: secrets.clone(), scheduler: &scheduler };
    let mut one = Store::open(&db_a, OpenOptions::default()).unwrap();
    let mut two = Store::open(&db_b, OpenOptions::default()).unwrap();
    let waiter = RecordingWaiter::new();
    let run = || Run {
        scheduled: false,
        approved: None,
        waiter: &waiter,
        now: chrono::DateTime::from_timestamp(NOW, 0).unwrap(),
        from: Some("2026-08-01".parse().unwrap()),
        to: Some("2026-08-11".parse().unwrap()),
        garmin_date: None,
        root: Some(&server.root),
    };
    let account = |name: &str| {
        let slot = Slot::new(secrets.clone());
        let login = Login {
            user_id: Some(name.into()),
            access_token: Some(format!("invented-polar-{name}")),
            ..Default::default()
        };
        slot.set("connect:polar", &serde_json::to_string(&login).unwrap()).unwrap();
        slot
    };
    let key_a = account("A");
    let key_b = account("B");
    right.link(&two, &key_b, None).unwrap();
    assert!(left.pull(&mut one, run()).is_err());
    assert!(server.seen().is_empty());
    left.link(&one, &key_a, None).unwrap();
    let pages = |preview: Value| serde_json::from_value::<Vec<String>>(preview["pages"].clone()).unwrap();
    let before = pages(left.pull(&mut one, run()).unwrap());
    assert!(!before.is_empty());
    epoch.store(1, Ordering::SeqCst);
    assert!(left.pull(&mut one, Run { approved: Some(&before), ..run() }).is_err());
    assert_eq!(count(a.path(), "workout_session"), 0);
    for (target, store, distance) in [(&left, &mut one, "1001"), (&right, &mut two, "2001")] {
        let preview = pages(target.pull(store, run()).unwrap());
        target.pull(store, Run { approved: Some(&preview), ..run() }).unwrap();
        let db = rusqlite::Connection::open(target.path).unwrap();
        let workout:String=db.query_row("SELECT record_json FROM record_revisions JOIN records USING(record_id) WHERE records.record_type='workout_session'",[],|r|r.get(0)).unwrap();
        assert!(workout.contains(distance), "{workout}");
        let routes: i64 =
            db.query_row("SELECT count(*) FROM device_recordings WHERE quantity='position'", [], |r| r.get(0)).unwrap();
        assert_eq!(routes, 1);
    }
    let until = chrono::Utc::now().timestamp() + 3600;
    let program = Path::new(env!("CARGO_BIN_EXE_ath-bridge"));
    right.enable(&two, until, program).unwrap();
    left.stop(&one, false).unwrap();
    assert_eq!(scheduler.list().unwrap(), vec![right.entry()]);
    left.enable(&one, until, program).unwrap();
    assert_eq!(scheduler.list().unwrap().len(), 2);
    epoch.store(2, Ordering::SeqCst);
    for entry in scheduler.checked_entries().unwrap() {
        let job: Value = serde_json::from_str(
            &std::fs::read_to_string(a.path().join("jobs").join(format!("{}.json", entry.label))).unwrap(),
        )
        .unwrap();
        let args: Vec<String> = serde_json::from_value(job["arguments"].clone()).unwrap();
        assert_eq!(job["program"], program.to_str().unwrap());
        athleticstandard::runtime::record_sync::run_job(
            &args,
            &scheduler,
            secrets.clone(),
            &waiter,
            run().now,
            Some(&server.root),
        )
        .unwrap();
        let db = rusqlite::Connection::open(&entry.database).unwrap();
        let history:String=db.query_row("SELECT group_concat(record_json) FROM record_revisions JOIN records USING(record_id) WHERE records.record_type='workout_session'",[],|r|r.get(0)).unwrap();
        let (own, other) = if entry == left.entry() {
            ("later-account-1", "later-account-2")
        } else {
            ("later-account-2", "later-account-1")
        };
        assert!(history.contains(own) && !history.contains(other), "the job stored the wrong provider IDs");
        let routes: i64 =
            db.query_row("SELECT count(*) FROM device_recordings WHERE quantity='position'", [], |r| r.get(0)).unwrap();
        assert_eq!(routes, 2);
    }
    assert_eq!(count(a.path(), "workout_session"), 2);
    assert_eq!(count(b.path(), "workout_session"), 2);
    left.stop(&one, true).unwrap();
    assert_eq!(scheduler.list().unwrap(), vec![right.entry()]);
    assert!(left.pull(&mut one, Run { scheduled: true, ..run() }).is_err());
    right.pull(&mut two, Run { scheduled: true, ..run() }).unwrap();
    let calls = server.seen().len();
    key_b.set("connect:polar", &account("A").get("connect:polar").unwrap()).unwrap();
    assert!(right.pull(&mut two, Run { scheduled: true, ..run() }).is_err());
    assert_eq!(server.seen().len(), calls);
    key_b.delete("connect:polar");
    assert!(right.checked(&two).is_err());
    right.stop(&two, true).unwrap();
    let shared = Slot::computer(secrets.clone());
    left.link(&one, &shared, None).unwrap();
    right.link(&two, &shared, None).unwrap();
    left.stop(&one, true).unwrap();
    assert!(right.checked(&two).is_ok());
    let mut login = saved_login(&secrets, "connect:polar");
    login.user_id = Some("replacement".into());
    secrets.set("connect:polar", &serde_json::to_string(&login).unwrap()).unwrap();
    assert!(right.checked(&two).is_err());
}

#[test]
fn the_scheduled_command_stops_before_fetch_if_a_host_grant_conflicts_or_cannot_be_checked() {
    use athleticstandard::runtime::{
        host_sync,
        record_sync::{run_job, Slot, Target},
        scheduler::Scheduler,
    };
    use athleticstandard::store::Store;
    use athleticstandard_connect::ProviderId;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let mode = Arc::new(AtomicUsize::new(0));
    let response = mode.clone();
    let host = FakeServer::start(move |seen| {
        assert_eq!(seen.path(), "/v1/athletes/test-athlete/service-grants");
        match response.load(Ordering::SeqCst) {
            0 => Answer::json(200, json!({"grants":[]})),
            1 => Answer::json(200, json!({"grants":[{"providers":["polar"]}]})),
            2 => Answer::json(200, json!({"grants":[{}]})),
            _ => Answer::text(503, "unavailable"),
        }
    });
    let provider = polar_server();
    let secrets = Rc::new(MemorySecretStore::new());
    let (folder, _) = setup(&provider.root, secrets.clone());
    let path = folder.path().join("athlete.ath.sqlite").canonicalize().unwrap();
    let store = Store::open(&path, Default::default()).unwrap();
    let token = folder.path().join("test-token");
    std::fs::write(&token, "invented-host-token").unwrap();
    std::fs::write(
        host_sync::connection_file(&path),
        json!({
            "host_url":host.root,"athlete_id":"test-athlete","database_id":store.metadata().database_id,
            "received_revision":0,"local_revision":0
        })
        .to_string(),
    )
    .unwrap();
    let scheduler = Scheduler::Folder(folder.path().join("scheduler"));
    let t = Target { path: &path, provider: ProviderId::Polar, secrets: secrets.clone(), scheduler: &scheduler };
    let slot = Slot::new(secrets.clone());
    slot.set("connect:polar", &json!({"access_token":TOKEN,"user_id":"test-account"}).to_string()).unwrap();
    t.link(&store, &slot, Some(token)).unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_ath-bridge"));
    assert!(t.enable(&store, 0, program).is_err());
    t.enable(&store, chrono::Utc::now().timestamp() + 3600, program).unwrap();
    for state in [1, 2, 3] {
        mode.store(state, Ordering::SeqCst);
        let outcome = run_job(
            &t.entry().arguments(),
            &scheduler,
            secrets.clone(),
            &RecordingWaiter::new(),
            chrono::DateTime::from_timestamp(NOW, 0).unwrap(),
            Some(&provider.root),
        );
        assert!(outcome.is_err());
        assert!(provider.seen().is_empty());
    }
    assert_eq!(count(folder.path(), "workout_session"), 0);
    t.stop(&store, false).unwrap();
    assert!(scheduler.list().unwrap().is_empty());
}

#[test]
fn revoking_a_reused_login_requires_the_exact_list_of_records_and_schedules() {
    use athleticstandard::runtime::{
        record_sync::{Slot, Target},
        scheduler::Scheduler,
    };
    use athleticstandard::store::Store;
    use athleticstandard_connect::ProviderId;
    let server = polar_server();
    let secrets = Rc::new(MemorySecretStore::new());
    signed_in(&secrets, "connect:polar");
    let (a, _) = setup(&server.root, secrets.clone());
    let (b, _) = setup(&server.root, secrets.clone());
    let db_a = a.path().join("athlete.ath.sqlite").canonicalize().unwrap();
    let db_b = b.path().join("athlete.ath.sqlite").canonicalize().unwrap();
    let one = Store::open(&db_a, Default::default()).unwrap();
    let two = Store::open(&db_b, Default::default()).unwrap();
    let scheduler = Scheduler::Folder(a.path().join("jobs"));
    let provider = ProviderId::Polar;
    let left = Target { path: &db_a, provider, secrets: secrets.clone(), scheduler: &scheduler };
    let right = Target { path: &db_b, provider, secrets: secrets.clone(), scheduler: &scheduler };
    let slot = Slot::computer(secrets.clone());
    left.link(&one, &slot, None).unwrap();
    let old = left.impact(&one).unwrap();
    assert_eq!(old["destinations"].as_array().unwrap().len(), 1);
    right.link(&two, &slot, None).unwrap();
    right.enable(&two, chrono::Utc::now().timestamp() + 3600, Path::new(env!("CARGO_BIN_EXE_ath-bridge"))).unwrap();
    assert!(left.revoke_login(&one, &old, Some(&server.root)).is_err());
    assert!(server.seen().is_empty());
    assert!(left.checked(&one).is_ok() && right.checked(&two).is_ok());
    assert_eq!(scheduler.list().unwrap().len(), 1);
    // Review alone changes nothing. Even a replacement job at the exact
    // same path and frequency must invalidate the earlier review.
    let old_jobs = left.review_all_jobs().unwrap();
    assert_eq!(old_jobs.as_array().unwrap().len(), 1);
    assert_eq!(scheduler.list().unwrap(), vec![right.entry()]);
    right.stop(&two, false).unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_ath-bridge"));
    let until = chrono::Utc::now().timestamp() + 3600;
    right.enable(&two, until, program).unwrap();
    assert!(left.stop_reviewed_jobs(&old_jobs).is_err());
    assert_eq!(scheduler.list().unwrap(), vec![right.entry()]);
    left.enable(&one, until, program).unwrap();
    let jobs = left.review_all_jobs().unwrap();
    assert_eq!(jobs.as_array().unwrap().len(), 2);
    left.stop_reviewed_jobs(&jobs).unwrap();
    assert!(scheduler.list().unwrap().is_empty());
    assert!(left.checked(&one).unwrap().0.schedule_until.is_none());
    assert!(right.checked(&two).unwrap().0.schedule_until.is_none());
    right.enable(&two, until, program).unwrap();
    let review = left.impact(&one).unwrap();
    let destinations = review["destinations"].as_array().unwrap();
    assert_eq!(destinations.len(), 2);
    assert_eq!(destinations.iter().filter(|d| d["scheduled"] == true).count(), 1);
    let result = left.revoke_login(&one, &review, Some(&server.root)).unwrap();
    assert_eq!(result["cancelled_at_provider"], true);
    assert!(left.checked(&one).is_err() && right.checked(&two).is_err());
    assert!(scheduler.list().unwrap().is_empty());
    assert!(secrets.get("connect:polar").is_none());
}
