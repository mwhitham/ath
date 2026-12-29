//! The duties of storing other people's records, as `ath-host` features (spec
//! section 15.4, D382): health and ready routes, limits, backups kept for a
//! retention setting, the audit log, the breach report, and logs that hold no
//! values from the records. The account page's deletion and export are in
//! `connector.rs`, beside the rest of the account page.

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use athleticstandard::model::Shape;
use serde_json::{json, Value};
use support::*;

fn get(url: &str) -> (u16, Value) {
    let response = match ureq::get(url).call() {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(error) => panic!("{url}: {error}"),
    };
    (response.status(), response.into_json().unwrap_or(Value::Null))
}

/// `/v1/health` says the process is up. `/v1/ready` checks the directory, the
/// storage, and the sign-in provider's signing keys, and answers 503 when one
/// fails. Neither needs a sign-in.
#[test]
fn health_and_ready_need_no_sign_in() {
    let data = temporary("ath-host-ready-");
    let host = host(config(&data, Mode::Directory, &key_server()));
    let (status, health) = get(&format!("{}/v1/health", host.url));
    assert_eq!(status, 200, "{health}");
    assert_eq!(health["status"], "ok");
    assert!(ath_host::shapes::Health::schema().validate(&health).is_ok(), "{health}");
    let (status, ready) = get(&format!("{}/v1/ready", host.url));
    assert_eq!(status, 200, "{ready}");
    assert_eq!(ready["ready"], true, "{ready}");
    assert!(ath_host::shapes::Ready::schema().validate(&ready).is_ok(), "{ready}");
    let names: Vec<&str> =
        ready["checks"].as_array().unwrap().iter().map(|check| check["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["directory", "storage", "sign_in"]);

    // Nothing listens on port 9 of this machine, so the signing keys cannot be read.
    let unready = host_with_keys_at(&temporary("ath-host-unready-"), "http://127.0.0.1:9/jwks.json");
    let (status, health) = get(&format!("{}/v1/health", unready.url));
    assert_eq!(status, 200, "the process is still up: {health}");
    let (status, ready) = get(&format!("{}/v1/ready", unready.url));
    assert_eq!(status, 503, "{ready}");
    assert_eq!(ready["ready"], false);
    let sign_in = ready["checks"].as_array().unwrap().iter().find(|check| check["name"] == "sign_in").unwrap();
    assert_eq!(sign_in["ok"], false, "{ready}");
    assert!(!ready.to_string().contains("127.0.0.1"), "a problem names no address: {ready}");
}

fn host_with_keys_at(data: &std::path::Path, jwks: &str) -> Host {
    host(config(data, Mode::Directory, jwks))
}

const HOST_PROGRAM: &str = env!("CARGO_BIN_EXE_ath-host");

/// A settings file for a host in directory mode that keeps records in `data`,
/// as an operator writes one.
fn settings_file(folder: &Path, extra: Value) -> PathBuf {
    let mut settings = json!({
        "listen": "127.0.0.1:0",
        "public_url": AUDIENCE,
        "data_directory": folder.join("data"),
        "storage": { "kind": "directory" },
        "sign_in": { "issuer": ISSUER, "audience": AUDIENCE, "jwks_uri": key_server() },
        "operator_disclosure": "Test host run by the operator tests.",
        "open_enrollment": true,
    });
    for (key, value) in extra.as_object().unwrap() {
        settings[key] = value.clone();
    }
    let file = folder.join("ath-host.json");
    std::fs::write(&file, settings.to_string()).unwrap();
    file
}

/// Run an `ath-host` command with these settings, and give what it printed.
fn run(file: &Path, words: &[&str]) -> String {
    let output = Command::new(HOST_PROGRAM)
        .env_remove(ath_host::config::SETTINGS_VARIABLE)
        .arg(words[0])
        .arg("--config")
        .arg(file)
        .args(&words[1..])
        .output()
        .unwrap();
    assert!(output.status.success(), "ath-host {words:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// A host in directory mode, and an athlete record on it with the demo package.
fn host_with_record(folder: &Path, extra: Value) -> (Host, PathBuf, String) {
    let file = settings_file(folder, extra);
    let host = host(ath_host::config::Config::read(&file).unwrap());
    let owner = token("athlete-1", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    assert_eq!(created.status, 201, "{}", created.json);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let restored = send_bytes("PUT", &format!("{}/v1/athletes/{id}/package", host.url), &owner, &demo_package_zip());
    assert_eq!(restored.status, 200, "{}", restored.json);
    (host, file, id)
}

/// `ath-host report-access` lists which athletes' data was read in a window,
/// which categories, and by whom, from the access log and the audit log, for a
/// breach notice. Operator commands are kept in the audit log (spec section
/// 15.4).
#[test]
fn the_breach_report_lists_who_read_which_categories() {
    use ath_host::directory::{Actor, AuditEvent};
    use athleticstandard::access::{Category, RecipientKind};
    let folder = temporary("ath-host-report-");
    let (host, file, id) = host_with_record(&folder, json!({}));
    let directory = &host.state.directory;
    let read: Vec<Category> = Category::ALL.iter().copied().take(2).collect();
    runtime().block_on(directory.log_reads(&id, RecipientKind::Person, "coach_1", ATHLETE_APP, &read)).unwrap();
    let chat = AuditEvent {
        at: String::new(),
        actor: Actor::ChatApp.as_str().to_string(),
        principal_id: Some("principal_on_a_computer".into()),
        client_id: Some("chat-app".into()),
        athlete_id: None,
        database_id: Some("01890f3e-e7d3-7cc0-88c8-0000000000ff".into()),
        action: "read".into(),
        tool: Some("records_list".into()),
        home: Some("computer".into()),
        categories: vec!["completed_workouts".into()],
    };
    runtime().block_on(directory.audit(&chat)).unwrap();

    let backups = folder.join("backups");
    run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    let today = &ath_host::directory::now()[..10];
    let report = run(&file, &["report-access", "--from", today, "--to", today]);
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(lines[0], "athlete\towner\tcategories\tread_by\ttools");
    let mine = lines.iter().find(|line| line.starts_with(&id)).unwrap_or_else(|| panic!("{report}"));
    for category in &read {
        assert!(mine.contains(category.as_str()), "{mine}");
    }
    assert!(mine.contains("person:coach_1"), "{mine}");
    assert!(mine.contains("operator:backup"), "an operator command that copied the record is listed: {mine}");
    let computer = lines.iter().find(|line| line.starts_with("01890f3e-e7d3-7cc0-88c8-0000000000ff")).unwrap();
    assert!(computer.contains("completed_workouts") && computer.contains("chat_app:chat-app"), "{computer}");
    assert!(computer.contains("principal_on_a_computer") && computer.contains("records_list"), "{computer}");
    let before = run(&file, &["report-access", "--from", "2020-01-01", "--to", "2020-01-31"]);
    assert_eq!(before.trim(), "athlete\towner\tcategories\tread_by\ttools", "nothing was read then");

    let events =
        runtime().block_on(directory.audit_between("2020-01-01T00:00:00.000Z", "2999-01-01T00:00:00.000Z")).unwrap();
    let commands: Vec<&str> =
        events.iter().filter(|event| event.actor == "operator").map(|event| event.action.as_str()).collect();
    assert_eq!(commands, ["backup", "report-access", "report-access"], "{events:?}");
    let backup = events.iter().find(|event| event.action == "backup").unwrap();
    assert_eq!(backup.athlete_id.as_deref(), Some(id.as_str()));
    assert_eq!(backup.categories.len(), Category::ALL.len(), "a backup copies every category");
}

/// `ath-host backup --athlete` backs up one athlete. Each run deletes the
/// backups in its folder older than `backup_retention_days`, and only those
/// (spec section 15.4).
#[test]
fn backups_are_of_one_athlete_and_kept_for_the_retention_setting() {
    let folder = temporary("ath-host-retention-");
    let (host, file, mine) = host_with_record(&folder, json!({ "backup_retention_days": 7 }));
    let other = token("athlete-2", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &other, Some(json!({})), None);
    assert_eq!(created.status, 201, "{}", created.json);
    let theirs = created.json["athlete_id"].as_str().unwrap().to_string();

    let backups = folder.join("backups");
    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap(), "--athlete", &mine]);
    assert_eq!(printed.lines().count(), 1, "{printed}");
    assert!(printed.starts_with(&mine), "{printed}");
    assert!(backups.join(&mine).is_dir() && !backups.join(&theirs).exists(), "only that athlete was backed up");

    // Old backups, one of a record deleted since, and a file that is not a backup.
    let old = "20200101T000000Z-acb11675cdc8.zip";
    std::fs::write(backups.join(&mine).join(old), b"old").unwrap();
    std::fs::write(backups.join(&mine).join("notes.txt"), b"kept").unwrap();
    std::fs::create_dir_all(backups.join("ath_deleted")).unwrap();
    std::fs::write(backups.join("ath_deleted").join(old), b"old").unwrap();
    let recent = chrono::Utc::now() - chrono::Duration::days(6);
    let kept = format!("{}-acb11675cdc8.zip", recent.format("%Y%m%dT%H%M%SZ"));
    std::fs::write(backups.join(&mine).join(&kept), b"recent").unwrap();

    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    let removed: Vec<&str> = printed.lines().filter(|line| line.starts_with("removed\t")).collect();
    assert_eq!(removed.len(), 2, "{printed}");
    assert!(!backups.join(&mine).join(old).exists() && !backups.join("ath_deleted").exists(), "{printed}");
    assert!(backups.join(&mine).join(&kept).exists(), "a backup within the setting stays");
    assert!(backups.join(&mine).join("notes.txt").exists(), "a file that is not a backup stays");
    assert!(backups.join(&theirs).is_dir(), "every athlete was backed up");
    let refused = Command::new(HOST_PROGRAM)
        .env_remove(ath_host::config::SETTINGS_VARIABLE)
        .args(["backup", "--config", file.to_str().unwrap(), "--output", backups.to_str().unwrap()])
        .args(["--athlete", "ath_00000000000000000000000000000000"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no athlete"));
}

/// A host served as `ath-host serve` serves it, which counts addresses.
fn served(config: ath_host::config::Config) -> String {
    let listener = runtime().block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let address = listener.local_addr().unwrap();
    let state = runtime().block_on(ath_host::start(config)).unwrap();
    runtime().spawn(ath_host::serve_until(listener, state, std::future::pending()));
    format!("http://{address}")
}

/// Each person and each address gets a number of requests and bytes a minute,
/// and is refused with 429 and `Retry-After` past it. The health checks are not
/// counted (spec section 15.4).
#[test]
fn limits_count_requests_and_bytes_per_person_and_per_address() {
    let mut config = config(&temporary("ath-host-person-limit-"), Mode::Directory, &key_server());
    config.limits.requests_per_person_per_minute = 3;
    let host = host(config);
    let me = token("athlete-1", ATHLETE_APP);
    for _ in 0..3 {
        assert_eq!(call("GET", &format!("{}/v1/me", host.url), &me, None, None).status, 200);
    }
    let refused = call("GET", &format!("{}/v1/me", host.url), &me, None, None);
    assert_eq!(
        (refused.status, refused.json["error"]["code"].as_str()),
        (429, Some("rate_limited")),
        "{}",
        refused.json
    );
    let other = token("athlete-2", ATHLETE_APP);
    assert_eq!(call("GET", &format!("{}/v1/me", host.url), &other, None, None).status, 200, "another person goes on");

    let mut config = config_for_addresses();
    config.limits.requests_per_address_per_minute = 4;
    let url = served(config);
    for _ in 0..4 {
        assert_eq!(get(&format!("{url}/v1/capabilities")).0, 200);
    }
    let response = match ureq::get(&format!("{url}/v1/capabilities")).call() {
        Err(ureq::Error::Status(429, response)) => response,
        other => panic!("{other:?}"),
    };
    let wait: u64 = response.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=60).contains(&wait));
    assert_eq!(get(&format!("{url}/v1/health")).0, 200, "a health check is never refused");

    let mut config = config_for_addresses();
    config.limits.request_bytes_per_address_per_minute = 1000;
    let url = served(config);
    let body = vec![b'x'; 2000];
    let refused =
        match ureq::put(&format!("{url}/v1/athletes/ath_00000000000000000000000000000000/package")).send_bytes(&body) {
            Err(ureq::Error::Status(status, _)) => status,
            other => panic!("{other:?}"),
        };
    assert_eq!(refused, 429, "more bytes than the minute allows");
    // A body sent in chunks has no length to count, so it is refused. The host
    // reads a small body to its end first, so the client reads the answer. The
    // loop still tries again if a busy computer closes the connection early.
    let mut answered = None;
    for _ in 0..10 {
        match ureq::put(&format!("{url}/v1/athletes/ath_00000000000000000000000000000000/package"))
            .send(std::io::Cursor::new(vec![b'x'; 10]))
        {
            Err(ureq::Error::Status(status, _)) => {
                answered = Some(status);
                break;
            }
            Err(ureq::Error::Transport(_)) => continue,
            Ok(response) => panic!("a body in chunks was accepted: {}", response.status()),
        }
    }
    assert_eq!(answered, Some(411), "a body sent in chunks is refused");

    // Behind a proxy, each visitor's address counts on its own.
    let mut config = config_for_addresses();
    config.limits.requests_per_address_per_minute = 2;
    config.limits.address_from_forwarded_for = true;
    let url = served(config);
    let from = |address: &str| match ureq::get(&format!("{url}/v1/capabilities")).set("X-Forwarded-For", address).call()
    {
        Ok(response) => response.status(),
        Err(ureq::Error::Status(status, _)) => status,
        Err(error) => panic!("{error}"),
    };
    assert_eq!([from("203.0.113.1"), from("198.51.100.9, 203.0.113.1"), from("203.0.113.1")], [200, 200, 429]);
    assert_eq!(from("203.0.113.2"), 200, "another visitor goes on");
}

fn config_for_addresses() -> ath_host::config::Config {
    config(&temporary("ath-host-address-limit-"), Mode::Directory, &key_server())
}

/// Every string of at least six characters in a JSON value. Only the log test,
/// which runs on macOS and Linux, uses it.
#[cfg(unix)]
fn strings(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) if text.len() >= 6 => found.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
        Value::Object(map) => map.values().for_each(|item| strings(item, found)),
        _ => {}
    }
}

/// The host's log holds no request body, tool input or result, token, record
/// ID, file path, or value (spec section 15.4). The synthetic demo record goes
/// through a running host, also through an error the host logs, and nothing
/// from it appears in the log.
#[cfg(unix)]
#[test]
fn the_log_holds_no_value_from_the_records() {
    use std::io::BufRead;
    use std::os::unix::fs::PermissionsExt;
    let folder = temporary("ath-host-log-");
    let file = settings_file(&folder, json!({}));
    let mut child = Command::new(HOST_PROGRAM)
        .env_remove(ath_host::config::SETTINGS_VARIABLE)
        .args(["serve", "--config", file.to_str().unwrap()])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let (kept, stderr) = (lines.clone(), child.stderr.take().unwrap());
    let (started, listening) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(address) = line.split(" listening on ").nth(1) {
                let _ = started.send(address.trim().to_string());
            }
            kept.lock().unwrap().push(line);
        }
    });
    let url = format!("http://{}", listening.recv_timeout(std::time::Duration::from_secs(30)).unwrap());

    let owner = token("athlete-with-a-log", ATHLETE_APP);
    let created = call("POST", &format!("{url}/v1/athletes"), &owner, Some(json!({})), None);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    assert_eq!(send_bytes("PUT", &format!("{url}/v1/athletes/{id}/package"), &owner, &demo_package_zip()).status, 200);
    let listed = call("GET", &format!("{url}/v1/athletes/{id}/records"), &owner, None, None);
    let mut values = Vec::new();
    strings(&listed.json, &mut values);
    for record in listed.json["records"].as_array().unwrap() {
        let record_id = record["record_id"].as_str().unwrap();
        call("GET", &format!("{url}/v1/athletes/{id}/records/{record_id}"), &owner, None, None);
        let stale = json!({ "expected_revision": 99, "data": record["data"] });
        call("POST", &format!("{url}/v1/athletes/{id}/records/{record_id}/corrections"), &owner, Some(stale), None);
    }
    let invalid = json!({ "record_type": "athlete_report", "data": { "note": values.first().cloned() } });
    call("POST", &format!("{url}/v1/athletes/{id}/records"), &owner, Some(invalid), None);
    // An error the host logs: the record's file can no longer be read.
    let database = folder.join("data").join("athletes").join(&id).join("athlete.ath.sqlite");
    std::fs::set_permissions(&database, std::fs::Permissions::from_mode(0o000)).unwrap();
    let broken = call("GET", &format!("{url}/v1/athletes/{id}/records"), &owner, None, None);
    std::fs::set_permissions(&database, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(broken.status, 500, "{}", broken.json);
    let _ = Command::new("kill").arg("-TERM").arg(child.id().to_string()).status();
    let _ = child.wait();
    std::thread::sleep(std::time::Duration::from_millis(200));

    let log = lines.lock().unwrap().join("\n");
    assert!(log.lines().count() > 3, "the host logged the error: {log}");
    values.push(owner.clone());
    values.push(folder.display().to_string());
    values.extend(
        listed.json["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["record_id"].as_str().unwrap().to_string()),
    );
    for value in &values {
        assert!(!log.contains(value.as_str()), "the log holds {value:?}:\n{log}");
    }
}
