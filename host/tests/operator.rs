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
    let output = run_output(file, words);
    assert!(output.status.success(), "ath-host {words:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// Run an `ath-host` command with these settings, which may fail.
fn run_output(file: &Path, words: &[&str]) -> std::process::Output {
    Command::new(HOST_PROGRAM)
        .env_remove(ath_host::config::SETTINGS_VARIABLE)
        .arg(words[0])
        .arg("--config")
        .arg(file)
        .args(&words[1..])
        .output()
        .unwrap()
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

/// A name in the form of a backup's: `<time>-<12 lowercase hex>.zip`.
const OLD_BACKUP: &str = "20200101T000000Z-acb11675cdc8.zip";

/// The cleanup after a backup deletes only expired files that the backup
/// made: in a folder named `ath_…`, with exactly the name a backup gets. It
/// follows no link, and removes only a folder that it emptied.
#[test]
fn backup_cleanup_deletes_only_the_backups_it_made() {
    let folder = temporary("ath-host-cleanup-");
    let (_host, file, _id) = host_with_record(&folder, json!({ "backup_retention_days": 7 }));
    let backups = folder.join("backups");
    let photos = backups.join("photos");
    std::fs::create_dir_all(&photos).unwrap();
    std::fs::write(photos.join("20200101T000000Z-holiday.zip"), b"an album").unwrap();
    std::fs::write(photos.join("notes.txt"), b"kept").unwrap();
    std::fs::create_dir_all(backups.join("empty")).unwrap();
    std::fs::create_dir_all(backups.join("ath_empty")).unwrap();
    std::fs::write(backups.join(OLD_BACKUP), b"not in a folder of a record").unwrap();
    let near = backups.join("ath_near");
    std::fs::create_dir_all(&near).unwrap();
    let near_names = [
        "20200101T000000Z-ACB11675CDC8.zip",
        "20200101T000000Z-acb11675cdc.zip",
        "20200101T000000Z-acb11675cdc8x.zip",
        "2020011T000000Z-acb11675cdc8.zip",
        "20200101T000000Z-acb11675cdc8-holiday.zip",
    ];
    for name in near_names {
        std::fs::write(near.join(name), b"not a backup").unwrap();
    }
    std::fs::create_dir_all(backups.join("ath_deleted")).unwrap();
    std::fs::write(backups.join("ath_deleted").join(OLD_BACKUP), b"old").unwrap();
    // A link to a folder that is not in the backups folder.
    let outside = folder.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join(OLD_BACKUP), b"elsewhere").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, backups.join("ath_linked")).unwrap();

    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    let removed: Vec<&str> = printed.lines().filter(|line| line.starts_with("removed\t")).collect();
    assert_eq!(removed.len(), 1, "{printed}");
    assert!(!backups.join("ath_deleted").exists(), "an expired backup and the folder it emptied go: {printed}");
    assert!(photos.join("20200101T000000Z-holiday.zip").exists(), "a file the backup did not make stays");
    assert!(photos.join("notes.txt").exists());
    assert!(
        backups.join("empty").is_dir() && backups.join("ath_empty").is_dir(),
        "empty folders it did not empty stay"
    );
    assert!(backups.join(OLD_BACKUP).exists(), "a file outside a record's folder stays");
    for name in near_names {
        assert!(near.join(name).exists(), "{name} is not a backup's name");
    }
    assert!(outside.join(OLD_BACKUP).exists(), "the cleanup follows no link");
    #[cfg(unix)]
    assert!(std::fs::symlink_metadata(backups.join("ath_linked")).is_ok(), "the link stays");
}

/// Three athletes, and the middle one's record is broken. The other two are
/// backed up, printed, and in the audit log. Old backups go, but the newest
/// backup of the athlete whose backup failed stays, past the retention
/// setting. The command fails and names the athlete.
#[test]
fn one_failed_backup_does_not_stop_the_others() {
    let folder = temporary("ath-host-one-fails-");
    let (host, file, first) = host_with_record(&folder, json!({ "backup_retention_days": 7 }));
    let mut ids = vec![first];
    for subject in ["athlete-2", "athlete-3"] {
        let created =
            call("POST", &format!("{}/v1/athletes", host.url), &token(subject, ATHLETE_APP), Some(json!({})), None);
        assert_eq!(created.status, 201, "{}", created.json);
        ids.push(created.json["athlete_id"].as_str().unwrap().to_string());
    }
    // The backup goes through the athletes in the order of their IDs.
    ids.sort();
    let broken = ids[1].clone();
    let database = folder.join("data").join("athletes").join(&broken).join("athlete.ath.sqlite");
    std::fs::write(&database, b"this is not a database").unwrap();
    let backups = folder.join("backups");
    std::fs::create_dir_all(backups.join(&broken)).unwrap();
    let older = "20190101T000000Z-acb11675cdc8.zip";
    std::fs::write(backups.join(&broken).join(older), b"older").unwrap();
    std::fs::write(backups.join(&broken).join(OLD_BACKUP), b"newest").unwrap();
    std::fs::create_dir_all(backups.join("ath_deleted")).unwrap();
    std::fs::write(backups.join("ath_deleted").join(OLD_BACKUP), b"old").unwrap();

    let output = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    let (printed, errors) =
        (String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned());
    assert!(!output.status.success(), "a failed backup fails the command: {printed}");
    let backed_up: Vec<&str> = printed.lines().filter(|line| line.starts_with("ath_")).collect();
    assert_eq!(backed_up.len(), 2, "{printed}");
    for id in [&ids[0], &ids[2]] {
        assert!(backed_up.iter().any(|line| line.starts_with(id.as_str())), "{id} was backed up: {printed}");
        assert!(backups.join(id).is_dir());
    }
    assert!(
        errors.lines().any(|line| line.starts_with("failed\t") && line.contains(&broken)),
        "the failure names the athlete: {errors}"
    );
    assert!(!backups.join("ath_deleted").exists(), "the cleanup still ran: {printed}");
    assert!(!backups.join(&broken).join(older).exists(), "an older backup goes: {printed}");
    assert!(backups.join(&broken).join(OLD_BACKUP).exists(), "the newest backup of a failed athlete stays");
    assert!(printed.lines().any(|line| line.starts_with("kept\t") && line.contains(OLD_BACKUP)), "{printed}");

    let events = runtime()
        .block_on(host.state.directory.audit_between("2020-01-01T00:00:00.000Z", "2999-01-01T00:00:00.000Z"))
        .unwrap();
    let mut audited: Vec<(&str, &str)> = events
        .iter()
        .filter(|event| event.actor == "operator")
        .map(|event| (event.action.as_str(), event.athlete_id.as_deref().unwrap_or("")))
        .collect();
    audited.sort();
    assert_eq!(
        audited,
        [("backup", ids[0].as_str()), ("backup", ids[2].as_str()), ("backup-failed", broken.as_str())],
        "{events:?}"
    );
    let failed = events.iter().find(|event| event.action == "backup-failed").unwrap();
    assert!(failed.categories.is_empty(), "the broken record was never read: {failed:?}");
}

/// A backup that read the whole record and then failed to keep it is in the
/// audit log with every category, so the breach report lists it.
#[cfg(unix)]
#[test]
fn a_backup_that_read_a_record_and_failed_is_in_the_audit_log() {
    use std::os::unix::fs::PermissionsExt;
    let folder = temporary("ath-host-read-and-failed-");
    let (host, file, id) = host_with_record(&folder, json!({}));
    let backups = folder.join("backups");
    // The backup can read the record, but cannot write its file.
    std::fs::create_dir_all(backups.join(&id)).unwrap();
    std::fs::set_permissions(backups.join(&id), std::fs::Permissions::from_mode(0o500)).unwrap();
    let output = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    std::fs::set_permissions(backups.join(&id), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(std::fs::read_dir(backups.join(&id)).unwrap().next().is_none(), "no file of the record stays");

    let events = runtime()
        .block_on(host.state.directory.audit_between("2020-01-01T00:00:00.000Z", "2999-01-01T00:00:00.000Z"))
        .unwrap();
    let failed = events.iter().find(|event| event.action == "backup-failed").expect("the failed backup is logged");
    assert_eq!(failed.athlete_id.as_deref(), Some(id.as_str()));
    assert_eq!(failed.categories.len(), athleticstandard::access::Category::ALL.len(), "it read every category");
    let today = &ath_host::directory::now()[..10];
    let report = run(&file, &["report-access", "--from", today, "--to", today]);
    let mine = report.lines().find(|line| line.starts_with(&id)).unwrap_or_else(|| panic!("{report}"));
    assert!(mine.contains("operator:backup-failed"), "{mine}");
}

/// Set a file's last change to `hours` ago.
fn changed_hours_ago(path: &Path, hours: u64) {
    let when = std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3600);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(when).unwrap();
}

/// A backup file that a crashed run left half written goes at the next run,
/// whatever its time, and so does the folder it leaves empty. One being
/// written now stays. A copy of the directory saved as the guide shows,
/// `host-<time>.sqlite` in the backups folder, goes after the retention
/// setting too. The guide's command writes it as `host-<time>.sqlite.partial`
/// first, and such a file that a failed run left goes after an hour.
#[test]
fn half_written_backups_and_old_directory_copies_go() {
    let folder = temporary("ath-host-leftovers-");
    let (_host, file, id) = host_with_record(&folder, json!({ "backup_retention_days": 7 }));
    let backups = folder.join("backups");
    let recent = (chrono::Utc::now() - chrono::Duration::days(1)).format("%Y%m%dT%H%M%SZ").to_string();
    let partial = format!("{recent}-acb11675cdc8.zip.partial");
    std::fs::create_dir_all(backups.join(&id)).unwrap();
    std::fs::write(backups.join(&id).join(&partial), b"half a record").unwrap();
    changed_hours_ago(&backups.join(&id).join(&partial), 2);
    std::fs::create_dir_all(backups.join("ath_deleted")).unwrap();
    std::fs::write(backups.join("ath_deleted").join(&partial), b"half a deleted record").unwrap();
    changed_hours_ago(&backups.join("ath_deleted").join(&partial), 2);
    std::fs::create_dir_all(backups.join("ath_writing")).unwrap();
    std::fs::write(backups.join("ath_writing").join(&partial), b"being written").unwrap();
    directory_copy(&folder, &backups.join("host-20200101T000000Z.sqlite"));
    directory_copy(&folder, &backups.join(format!("host-{recent}.sqlite")));
    std::fs::write(backups.join("host.sqlite"), b"not named for a time").unwrap();
    let (failed, saving) = (format!("host-{recent}.sqlite.partial"), format!("{}.partial", directory_copy_name(0)));
    std::fs::write(backups.join(&failed), b"").unwrap();
    changed_hours_ago(&backups.join(&failed), 2);
    std::fs::write(backups.join(&saving), b"being saved").unwrap();

    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(!backups.join(&id).join(&partial).exists(), "{printed}");
    assert!(!backups.join("ath_deleted").exists(), "{printed}");
    assert!(backups.join("ath_writing").join(&partial).exists(), "a file being written now stays");
    assert!(!backups.join("host-20200101T000000Z.sqlite").exists(), "{printed}");
    assert!(backups.join(format!("host-{recent}.sqlite")).exists());
    assert!(backups.join("host.sqlite").exists());
    assert!(!backups.join(&failed).exists(), "a copy of the directory that a failed run left goes: {printed}");
    assert!(backups.join(&saving).exists(), "a copy of the directory being saved now stays");
    let removed = printed.lines().filter(|line| line.starts_with("removed\t")).count();
    assert_eq!(removed, 4, "{printed}");
}

/// A copy of the test host's directory at `to`, as SQLite's `.backup` command
/// saves it: a whole database whose header keeps the directory's WAL mode
/// (write-ahead log), with no WAL file beside it.
fn directory_copy(folder: &Path, to: &Path) {
    let directory = rusqlite::Connection::open(folder.join("data").join("host.sqlite")).unwrap();
    directory.execute("VACUUM INTO ?1", [to.to_str().unwrap()]).unwrap();
    drop(directory);
    let copy = rusqlite::Connection::open(to).unwrap();
    let mode: String = copy.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0)).unwrap();
    assert_eq!(mode, "wal");
}

/// The name of a copy of the directory saved `days` ago.
fn directory_copy_name(days: i64) -> String {
    format!("host-{}.sqlite", (chrono::Utc::now() - chrono::Duration::days(days)).format("%Y%m%dT%H%M%SZ"))
}

/// The newest good copy of the directory stays even when it is older than
/// the retention setting, as the newest backup of each record does, and the
/// cleanup prints it as kept. The older ones go. So when the directory's own
/// backup stops working, the last good copy stays.
///
/// A failed run of SQLite's `.backup` command leaves an empty file, or a
/// database with no tables when the directory's file is missing. Such a copy
/// is not a good copy, so the last good one stays. The cleanup names each one
/// within the setting, and the command fails. Once older than the setting,
/// such a copy goes.
#[test]
fn the_newest_directory_copy_stays_past_the_retention_setting() {
    let folder = temporary("ath-host-directory-copies-");
    let (_host, file, _id) = host_with_record(&folder, json!({ "backup_retention_days": 7 }));
    let backups = folder.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let (older, newest) = ("host-20190101T000000Z.sqlite", "host-20200101T000000Z.sqlite");
    directory_copy(&folder, &backups.join(older));
    directory_copy(&folder, &backups.join(newest));
    let kept = |printed: &str| printed.lines().any(|line| line.starts_with("kept\t") && line.contains(newest));

    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(!backups.join(older).exists(), "{printed}");
    assert!(backups.join(newest).exists(), "the newest directory copy stays: {printed}");
    assert!(printed.lines().any(|line| line.starts_with("removed\t") && line.contains(older)), "{printed}");
    assert!(kept(&printed), "{printed}");

    // Copies that failed runs of the command left: one older than the
    // setting, and two within it.
    let expired = "host-20210101T000000Z.sqlite";
    std::fs::write(backups.join(expired), b"").unwrap();
    let (empty, no_tables) = (directory_copy_name(2), directory_copy_name(1));
    std::fs::write(backups.join(&empty), b"").unwrap();
    let missing = rusqlite::Connection::open_in_memory().unwrap();
    missing.execute("VACUUM INTO ?1", [backups.join(&no_tables).to_str().unwrap()]).unwrap();
    let output = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    let (printed, errors) =
        (String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned());
    assert!(!output.status.success(), "a copy that is not good fails the command: {printed}{errors}");
    assert!(backups.join(newest).exists(), "the last good copy stays: {printed}{errors}");
    assert!(kept(&printed), "{printed}");
    for bad in [&empty, &no_tables] {
        let named = errors.lines().any(|line| line.starts_with("not cleaned\t") && line.contains(bad.as_str()));
        assert!(named, "{bad} is named: {errors}");
        assert!(backups.join(bad).exists(), "{bad} stays for the operator to see");
    }
    assert!(!backups.join(expired).exists(), "a copy that is not good goes after the setting: {printed}");
    assert!(printed.lines().any(|line| line.starts_with("removed\t") && line.contains(expired)), "{printed}");
}

/// Every file in a folder and the folders in it, as paths relative to it.
fn files_in(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(&next).into_iter().flatten().flatten() {
            if entry.file_type().unwrap().is_dir() {
                folders.push(entry.path());
            } else {
                found.push(entry.path().strip_prefix(folder).unwrap().display().to_string());
            }
        }
    }
    found.sort();
    found
}

/// The files a backup's data folder may keep: its locks.
fn only_locks(folder: &Path) -> bool {
    files_in(folder).iter().all(|file| file == ".ath-host.lock" || file == ".ath-host-backup.lock")
}

/// With libSQL storage, a backup builds a working copy of each record in its
/// own data folder. It removes them when it ends, whether it worked or not,
/// and removes what a crashed run left when it starts. It refuses a data
/// folder that a running host uses. `local_server` stands in for libSQL.
#[test]
fn a_libsql_backup_leaves_no_copy_of_a_record_in_its_data_folder() {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let folder = temporary("ath-host-remote-backup-");
    let server = folder.join("server");
    let host =
        host(config(&folder.join("host-data"), Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks));
    let owner = token("athlete-1", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let restored = send_bytes("PUT", &format!("{}/v1/athletes/{id}/package", host.url), &owner, &demo_package_zip());
    assert_eq!(restored.status, 200, "{}", restored.json);
    assert!(!bucket.objects.lock().unwrap().is_empty(), "the record has photos in the bucket");

    let data = folder.join("backup-data");
    let file = settings_file(
        &folder,
        json!({
            "data_directory": data,
            "storage": {
                "kind": "local_server",
                "directory": server,
                "attachments": {
                    "endpoint": bucket_url,
                    "bucket": "test-bucket",
                    "region": "test",
                    "access_key_env": "ATH_TEST_S3_KEY",
                    "secret_key_env": "ATH_TEST_S3_SECRET",
                    "path_style": true,
                },
            },
        }),
    );
    let backups = folder.join("backups");
    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(printed.starts_with(&id), "{printed}");
    assert!(only_locks(&data), "the backup left {:?}", files_in(&data));

    // What a crashed run left: a working copy and a trial restore.
    let left = data.join("working").join("ath_00000000000000000000000000000001");
    std::fs::create_dir_all(left.join("attachments")).unwrap();
    std::fs::write(left.join("athlete.ath.sqlite"), b"a copy").unwrap();
    std::fs::write(left.join("attachments").join("photo.png"), b"a photo").unwrap();
    let trial = data.join("staging").join("verify").join("left-over").join("record");
    std::fs::create_dir_all(&trial).unwrap();
    std::fs::write(trial.join("athlete.ath.sqlite"), b"a copy").unwrap();
    run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(only_locks(&data), "the next run left {:?}", files_in(&data));

    // A backup that fails after it built the working copy, and its entry in
    // the audit log. The working copy is a whole copy of the record, so the
    // backup read it, and the entry names every category.
    let failed_entries = || {
        let events = runtime()
            .block_on(host.state.directory.audit_between("2020-01-01T00:00:00.000Z", "2999-01-01T00:00:00.000Z"))
            .unwrap();
        events.into_iter().filter(|event| event.action == "backup-failed").collect::<Vec<_>>()
    };
    let read_every_category = |entry: &ath_host::directory::AuditEvent| {
        entry.athlete_id.as_deref() == Some(id.as_str())
            && entry.categories.len() == athleticstandard::access::Category::ALL.len()
    };

    // The package cannot be made: a file is in the way of its folder.
    std::fs::create_dir_all(data.join("staging")).unwrap();
    std::fs::write(data.join("staging").join("verify"), b"in the way").unwrap();
    let failed = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(!failed.status.success(), "{}", String::from_utf8_lossy(&failed.stdout));
    std::fs::remove_file(data.join("staging").join("verify")).unwrap();
    assert!(only_locks(&data), "the failed run left {:?}", files_in(&data));
    let logged = failed_entries();
    assert_eq!(logged.len(), 1, "the failed backup is logged: {logged:?}");
    assert!(read_every_category(&logged[0]), "it read every category: {logged:?}");

    // A photo is missing in the bucket.
    bucket.objects.lock().unwrap().clear();
    let failed = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(!failed.status.success(), "{}", String::from_utf8_lossy(&failed.stdout));
    assert!(only_locks(&data), "the failed run left {:?}", files_in(&data));
    let logged = failed_entries();
    assert_eq!(logged.len(), 2, "the failed backup is logged: {logged:?}");
    assert!(logged.iter().all(read_every_category), "it read every category: {logged:?}");

    // A host that serves from the backup's data folder holds its lock.
    let lock = std::fs::File::create(data.join(".ath-host.lock")).unwrap();
    lock.try_lock().unwrap();
    let refused = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(!refused.status.success());
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(message.contains("back-up-and-restore#back-up-with-libsql-storage"), "{message}");
    drop(lock);
}

/// With libSQL storage, a backup that fails while it builds the working copy
/// is in the audit log. A failure in the checks before it asks the server for
/// the record's rows, the revision check and the check of the SQL step, names
/// no category, because those read no record data. A failure once it asked
/// for the rows names every category, because some rows may have arrived.
/// `local_server` stands in for libSQL.
#[test]
fn a_libsql_backup_that_fails_while_copying_the_record_names_every_category() {
    let jwks = key_server();
    let (bucket_url, _bucket) = bucket_server();
    let folder = temporary("ath-host-remote-backup-copy-");
    let server = folder.join("server");
    let host =
        host(config(&folder.join("host-data"), Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks));
    let owner = token("athlete-1", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let restored = send_bytes("PUT", &format!("{}/v1/athletes/{id}/package", host.url), &owner, &demo_package_zip());
    assert_eq!(restored.status, 200, "{}", restored.json);
    let file = settings_file(
        &folder,
        json!({
            "data_directory": folder.join("backup-data"),
            "storage": {
                "kind": "local_server",
                "directory": server,
                "attachments": {
                    "endpoint": bucket_url,
                    "bucket": "test-bucket",
                    "region": "test",
                    "access_key_env": "ATH_TEST_S3_KEY",
                    "secret_key_env": "ATH_TEST_S3_SECRET",
                    "path_style": true,
                },
            },
        }),
    );
    let database = rusqlite::Connection::open(server.join(format!("{}.sqlite", id.replace('_', "-")))).unwrap();
    let backups = folder.join("backups");
    // Run a backup that fails after `break_it`, then repair the record, and
    // give the number of categories in the backup's entry in the audit log.
    let failed_with = |break_it: &str, repair: &str| {
        database.execute_batch(break_it).unwrap();
        let failed = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
        database.execute_batch(repair).unwrap();
        assert!(!failed.status.success(), "{}", String::from_utf8_lossy(&failed.stdout));
        let events = runtime()
            .block_on(host.state.directory.audit_between("2020-01-01T00:00:00.000Z", "2999-01-01T00:00:00.000Z"))
            .unwrap();
        let entry = events.into_iter().rev().find(|event| event.action == "backup-failed").unwrap();
        assert_eq!(entry.athlete_id.as_deref(), Some(id.as_str()));
        entry.categories.len()
    };
    let every = athleticstandard::access::Category::ALL.len();

    // The revision check fails.
    let hidden = failed_with(
        "ALTER TABLE internal_access_state RENAME TO hidden_access_state;",
        "ALTER TABLE hidden_access_state RENAME TO internal_access_state;",
    );
    assert_eq!(hidden, 0, "the revision check reads no record data");
    // The record is at another SQL step.
    let step = failed_with(
        "UPDATE database_metadata SET sql_schema_version = sql_schema_version + 1;",
        "UPDATE database_metadata SET sql_schema_version = sql_schema_version - 1;",
    );
    assert_eq!(step, 0, "the check of the SQL step reads no record data");
    // A table of the record cannot be copied.
    let copied =
        failed_with("ALTER TABLE records RENAME TO hidden_records;", "ALTER TABLE hidden_records RENAME TO records;");
    assert_eq!(copied, every, "a failure once the rows were asked for names every category");
    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(printed.starts_with(&id), "the repaired record is backed up: {printed}");
}

/// With folder storage, a backup runs while the host serves, and removes the
/// trial restores that a crashed backup left in the host's staging folder.
/// Deleting a record does not reach those.
#[test]
fn a_folder_backup_runs_beside_the_host_and_clears_old_trial_restores() {
    let folder = temporary("ath-host-folder-backup-");
    let (_host, file, id) = host_with_record(&folder, json!({}));
    let data = folder.join("data");
    let trial = data.join("staging").join("verify").join("left-over").join("record");
    std::fs::create_dir_all(&trial).unwrap();
    std::fs::write(trial.join("athlete.ath.sqlite"), b"a copy").unwrap();
    // A serving host holds this lock.
    let lock = std::fs::File::create(data.join(".ath-host.lock")).unwrap();
    lock.try_lock().unwrap();
    let printed = run(&file, &["backup", "--output", folder.join("backups").to_str().unwrap()]);
    assert!(printed.starts_with(&id), "{printed}");
    assert!(!data.join("staging").join("verify").join("left-over").exists(), "the old trial restore is gone");
    assert!(data.join("athletes").join(&id).join("athlete.ath.sqlite").is_file(), "the live record stays");
    drop(lock);
}

/// With folder storage, a backup unpacks each package only in its own folder
/// of trial restores, which the next backup clears. It never writes in the
/// serving host's `staging/exports`, where a backup that stopped partway
/// would leave a whole record that nothing clears.
#[test]
fn a_folder_backup_unpacks_packages_only_in_its_own_folder() {
    let folder = temporary("ath-host-backup-exports-");
    let (_host, file, id) = host_with_record(&folder, json!({}));
    let staging = folder.join("data").join("staging");
    std::fs::create_dir_all(&staging).unwrap();
    let _ = std::fs::remove_dir_all(staging.join("exports"));
    // Nothing can be made in the serving host's exports folder.
    std::fs::write(staging.join("exports"), b"in the way").unwrap();
    let printed = run(&file, &["backup", "--output", folder.join("backups").to_str().unwrap()]);
    assert!(printed.starts_with(&id), "{printed}");
    assert!(!staging.join("verify").exists(), "the backup removed its folder: {:?}", files_in(&staging));
}

/// The newest backup of a record that still exists stays in a run that names
/// another athlete, as in a full run, until a backup of that record works or
/// the record is deleted. A deleted record's backups still go in such a run.
#[test]
fn a_named_backup_keeps_the_newest_backup_of_every_other_record() {
    let folder = temporary("ath-host-named-keeps-");
    let (host, file, broken) = host_with_record(&folder, json!({ "backup_retention_days": 7 }));
    let created =
        call("POST", &format!("{}/v1/athletes", host.url), &token("athlete-2", ATHLETE_APP), Some(json!({})), None);
    assert_eq!(created.status, 201, "{}", created.json);
    let named = created.json["athlete_id"].as_str().unwrap().to_string();
    let database = folder.join("data").join("athletes").join(&broken).join("athlete.ath.sqlite");
    std::fs::write(&database, b"this is not a database").unwrap();
    let backups = folder.join("backups");
    std::fs::create_dir_all(backups.join(&broken)).unwrap();
    std::fs::write(backups.join(&broken).join(OLD_BACKUP), b"the last good backup").unwrap();
    let kept = |printed: &str| printed.lines().any(|line| line.starts_with("kept\t") && line.contains(OLD_BACKUP));

    let full = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    let printed = String::from_utf8_lossy(&full.stdout).into_owned();
    assert!(!full.status.success(), "{printed}");
    assert!(kept(&printed), "{printed}");

    std::fs::create_dir_all(backups.join("ath_deleted")).unwrap();
    std::fs::write(backups.join("ath_deleted").join(OLD_BACKUP), b"old").unwrap();
    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap(), "--athlete", &named]);
    assert!(printed.lines().any(|line| line.starts_with(&named)), "{printed}");
    assert!(backups.join(&broken).join(OLD_BACKUP).exists(), "the last good backup stays: {printed}");
    assert!(kept(&printed), "{printed}");
    assert!(!backups.join("ath_deleted").exists(), "a deleted record's backups still go: {printed}");
}

/// When the cleanup cannot read one folder of backups, or cannot delete one
/// file, it still cleans every other folder, and prints each file it removed.
/// The command then fails and names what it could not clean.
#[cfg(unix)]
#[test]
fn a_folder_the_cleanup_cannot_clean_does_not_stop_the_others() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    let folder = temporary("ath-host-cleanup-blocked-");
    let (_host, file, _id) = host_with_record(&folder, json!({ "backup_retention_days": 7 }));
    let backups = folder.join("backups");
    // One folder it cannot read, and one where it cannot delete a file.
    let (unreadable, stuck) = (backups.join("ath_m_unreadable"), backups.join("ath_n_stuck"));
    for blocked in [&unreadable, &stuck] {
        std::fs::create_dir_all(blocked).unwrap();
        std::fs::write(blocked.join(OLD_BACKUP), b"old").unwrap();
    }
    mode(&unreadable, 0o000);
    mode(&stuck, 0o500);
    if std::fs::read_dir(&unreadable).is_ok() {
        // An administrator reads every folder, so there is nothing to show.
        mode(&unreadable, 0o700);
        mode(&stuck, 0o700);
        return;
    }
    // Deleted records' backups, in folders before and after those by name.
    let deleted = [backups.join("ath_a_deleted"), backups.join("ath_z_deleted")];
    for gone in &deleted {
        std::fs::create_dir_all(gone).unwrap();
        std::fs::write(gone.join(OLD_BACKUP), b"old").unwrap();
    }

    let output = run_output(&file, &["backup", "--output", backups.to_str().unwrap()]);
    mode(&unreadable, 0o700);
    mode(&stuck, 0o700);
    let (printed, errors) =
        (String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned());
    assert!(!output.status.success(), "{printed}");
    for gone in &deleted {
        assert!(!gone.exists(), "{} was cleaned: {printed}{errors}", gone.display());
        let name = gone.file_name().unwrap().to_str().unwrap();
        assert!(printed.lines().any(|line| line.starts_with("removed\t") && line.contains(name)), "{printed}");
    }
    assert!(errors.contains("ath_m_unreadable") && errors.contains("ath_n_stuck"), "{errors}");
    assert!(unreadable.join(OLD_BACKUP).exists() && stuck.join(OLD_BACKUP).exists());
}

/// `ath-host backup` and `ath-host migrate` leave out a copy whose deletion
/// is not finished, and say so. Named with `--athlete`, such a copy is
/// refused with the reason.
#[test]
fn backup_and_migrate_name_the_copies_they_leave_out() {
    use ath_host::directory::DeletionTarget;
    let folder = temporary("ath-host-left-out-");
    let (host, file, kept) = host_with_record(&folder, json!({}));
    let created =
        call("POST", &format!("{}/v1/athletes", host.url), &token("athlete-2", ATHLETE_APP), Some(json!({})), None);
    let deleting = created.json["athlete_id"].as_str().unwrap().to_string();
    let directory = &host.state.directory;
    let owner = runtime().block_on(directory.athlete(&deleting)).unwrap().unwrap().owner_principal_id;
    let target = DeletionTarget { athlete_id: Some(deleting.clone()), database_id: None, shared_rows: false };
    runtime().block_on(directory.request_deletions(&owner, &[target], false)).unwrap();
    let principal = runtime().block_on(directory.athlete(&kept)).unwrap().unwrap().owner_principal_id;
    let arriving = runtime().block_on(directory.create_athlete_in(&principal, None, "staged")).unwrap().resource_id;
    runtime().block_on(host.state.storage.create(&arriving)).unwrap();

    let backups = folder.join("backups");
    let printed = run(&file, &["backup", "--output", backups.to_str().unwrap()]);
    assert!(printed.lines().any(|line| line.starts_with(&kept)), "{printed}");
    let skipped = |printed: &str, id: &str| printed.lines().any(|line| line.starts_with(&format!("skipped\t{id}\t")));
    assert!(skipped(&printed, &deleting), "{printed}");
    assert!(skipped(&printed, &arriving), "{printed}");
    assert!(!backups.join(&deleting).exists() && !backups.join(&arriving).exists());
    let refused = run_output(&file, &["backup", "--output", backups.to_str().unwrap(), "--athlete", &deleting]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("deletion is not finished"), "{refused:?}");

    let copies = folder.join("upgrade");
    let printed = run(&file, &["migrate", "--backup", copies.to_str().unwrap()]);
    assert!(printed.lines().any(|line| line.starts_with(&kept)), "{printed}");
    assert!(skipped(&printed, &deleting), "{printed}");
    let refused = run_output(&file, &["migrate", "--backup", copies.to_str().unwrap(), "--athlete", &deleting]);
    assert!(!refused.status.success(), "{}", String::from_utf8_lossy(&refused.stdout));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("deletion is not finished"), "{refused:?}");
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
