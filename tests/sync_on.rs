//! `ath sync on` with `--json`, from a script and through chat (spec section
//! 12.4). `--json` alone shows the entry it would add and adds none. `--json`
//! with `--yes` adds the entry and prints only JSON, which is how the MCP
//! connector saves. Garmin counts as connected through
//! `GARMIN_PERSONAL_API_KEY`, and `ATH_SCHEDULER_FOLDER` stands in for the
//! computer's scheduler. Every value is invented.
//!
//! The last tests check the summary line of every chat save. It says "Done"
//! only when the save changed the record or the scheduler.

mod mcp_support;

use std::collections::BTreeMap;
use std::process::Stdio;
use std::sync::OnceLock;

use athleticstandard::mcp::handler::{result, Executed};
use athleticstandard::mcp::run::{Mode, Ran};
use mcp_support::*;
use rmcp::transport::TokioChildProcess;
use serde_json::{json, Value};

const GARMIN_KEY: &str = "invented-garmin-key-0042";

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap())
}

/// The computer's environment, with Garmin connected through its key.
fn connected(computer: &Computer) -> BTreeMap<String, String> {
    let mut env = computer.env();
    env.insert("GARMIN_PERSONAL_API_KEY".into(), GARMIN_KEY.into());
    env
}

/// What `ath` printed when a script ran it, with no terminal to ask on.
struct Printed {
    status: i32,
    stdout: String,
    stderr: String,
}

fn ath(computer: &Computer, words: &[&str]) -> Printed {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(words)
        .current_dir(computer.training())
        .env_clear()
        .envs(connected(computer))
        .output()
        .unwrap();
    Printed {
        status: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Everything `ath` printed, read as one JSON value.
fn only_json(printed: &Printed) -> Value {
    assert_eq!(printed.status, 0, "{}", printed.stderr);
    assert!(!printed.stdout.contains(GARMIN_KEY), "the key was printed: {}", printed.stdout);
    serde_json::from_str(&printed.stdout).unwrap_or_else(|error| panic!("not only JSON ({error}): {}", printed.stdout))
}

/// The entry a result says the scheduler holds or would hold.
fn assert_entry(result: &Value) {
    assert_eq!(result["provider"], "garmin", "{result}");
    assert_eq!(result["every_hours"], 6, "{result}");
    assert_eq!(result["scheduler"], "the test scheduler folder", "{result}");
    let database = result["database"].as_str().unwrap_or_else(|| panic!("no database: {result}"));
    assert!(database.ends_with("athlete.ath.sqlite"), "{result}");
    assert_eq!(result["command"], format!("ath pull garmin --yes --file {database}"), "{result}");
}

/// Start `ath mcp serve` on the computer's record, as an AI app starts it.
fn serve(computer: &Computer) -> Client {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_ath"));
    command
        .args(["mcp", "serve", "--app", APP, "--file"])
        .arg(&computer.record)
        .current_dir(computer.training())
        .env_clear()
        .envs(connected(computer));
    let _inside = runtime().enter();
    let (transport, _) = TokioChildProcess::builder(command).stderr(Stdio::null()).spawn().unwrap();
    Client::connect(runtime().handle(), transport, Protocol::Initialize).expect("the connector greets the client")
}

#[test]
fn json_alone_previews_the_entry_and_json_with_yes_adds_it() {
    let computer = Computer::new(true);
    let file = computer.record.display().to_string();

    let preview = only_json(&ath(&computer, &["sync", "on", "garmin", "--json", "--file", &file]));
    assert_eq!(preview["sync_on"], false, "{preview}");
    assert_eq!(preview["write_confirmed"], false, "{preview}");
    assert_entry(&preview);
    assert_eq!(computer.scheduled(), 0, "a preview adds no entry");

    let on = only_json(&ath(&computer, &["sync", "on", "garmin", "--yes", "--json", "--file", &file]));
    assert_eq!(on["sync_on"], true, "{on}");
    assert_eq!(on["write_confirmed"], true, "{on}");
    assert_entry(&on);
    assert_eq!(on["database"], preview["database"], "the entry is the one the preview showed");
    assert_eq!(computer.scheduled(), 1, "one entry");

    // Once on, both forms say so as JSON, and add nothing.
    for words in [
        &["sync", "on", "garmin", "--json", "--file", &file][..],
        &["sync", "on", "garmin", "--yes", "--json", "--file", &file],
    ] {
        let again = only_json(&ath(&computer, words));
        assert_eq!(again["sync_on"], true, "{again}");
        assert_eq!(again["already_on"], true, "{again}");
        assert_entry(&again);
    }
    assert_eq!(computer.scheduled(), 1, "still one entry");

    // Without --json, the person reads the same sentence as before.
    let prose = ath(&computer, &["sync", "on", "garmin", "--yes", "--file", &file]);
    assert_eq!(prose.status, 0, "{}", prose.stderr);
    assert!(prose.stdout.starts_with("scheduled pulls of Garmin are already on for "), "{}", prose.stdout);
}

#[test]
fn without_json_a_script_still_reads_what_the_entry_does_first() {
    let computer = Computer::new(true);
    let file = computer.record.display().to_string();
    let refused = ath(&computer, &["sync", "on", "garmin", "--file", &file]);
    assert_eq!(refused.status, 1);
    assert!(refused.stdout.contains("Every 6 hours it runs:"), "{}", refused.stdout);
    assert!(refused.stderr.contains("there is no terminal to ask on"), "{}", refused.stderr);
    assert_eq!(computer.scheduled(), 0);

    let on = ath(&computer, &["sync", "on", "garmin", "--yes", "--file", &file]);
    assert_eq!(on.status, 0, "{}", on.stderr);
    assert!(on.stdout.starts_with("This adds an entry to the test scheduler folder."), "{}", on.stdout);
    assert!(on.stdout.contains("scheduled pulls of Garmin are on, every 6 hours"), "{}", on.stdout);
    assert_eq!(computer.scheduled(), 1);
}

#[test]
fn chat_previews_the_entry_then_adds_it_once() {
    let computer = Computer::new(true);
    let mut client = serve(&computer);
    let inputs = json!({ "provider": "garmin" });

    let preview = client.preview("sync_on", inputs.clone());
    assert_eq!(text(&preview), "Preview of ath sync on -- garmin. Nothing was saved.", "{preview}");
    let shown = done("preview", &preview);
    assert_eq!(shown["sync_on"], false, "{shown}");
    assert_entry(&shown);
    assert_eq!(computer.scheduled(), 0, "a preview adds no entry");

    let saved = client.call("sync_on", inputs.clone());
    let on = done("sync_on", &saved);
    assert_eq!(on["sync_on"], true, "{saved}");
    assert_entry(&on);
    assert_eq!(text(&saved), "Done: ath sync on --yes --json -- garmin.", "{saved}");
    assert_eq!(computer.scheduled(), 1, "one entry");

    let again = client.call("sync_on", inputs);
    let kept = done("sync_on", &again);
    assert_eq!(kept["already_on"], true, "{again}");
    assert_eq!(text(&again), "Nothing changed: ath sync on --yes --json -- garmin. It was already on.", "{again}");
    assert_eq!(computer.scheduled(), 1, "still one entry");
}

/// The save alone, as an app that skips the preview calls it.
#[test]
fn a_chat_save_switches_scheduled_pulls_on() {
    let computer = Computer::new(true);
    let mut client = serve(&computer);
    let saved = client.call("sync_on", json!({ "provider": "garmin" }));
    assert_eq!(done("sync_on", &saved)["sync_on"], true, "{saved}");
    assert_eq!(computer.scheduled(), 1, "one entry");
}

/// `apply` saves through the same `--yes --json` path, and was already right.
#[test]
fn chat_saves_a_calculation_and_says_done() {
    let computer = Computer::new(true);
    let mut client = serve(&computer);
    let inputs = json!({ "calculation": "best-efforts", "record": WORKOUT });
    let preview = done("preview", &client.preview("apply", inputs.clone()));
    assert_eq!(preview["write_confirmed"], false, "{preview}");
    let saved = client.call("apply", inputs);
    let result = done("apply", &saved);
    assert_eq!(result["write_confirmed"], true, "{saved}");
    assert!(result["saved"].as_str().is_some_and(|id| !id.is_empty()), "{saved}");
    assert!(text(&saved).starts_with("Done: ath apply "), "{saved}");
}

/// The summary line of a save that ran to the end.
fn summary(value: Option<Value>, stdout: &str) -> String {
    let executed = Executed {
        ran: Ran {
            shown: "ath sync on --yes --json -- garmin".into(),
            status: 0,
            stdout: stdout.into(),
            stderr: String::new(),
            outcome: None,
        },
        value,
    };
    let value = serde_json::to_value(result(Mode::Save, &executed)).unwrap();
    text(&value)
}

#[test]
fn a_save_says_done_only_when_its_result_says_it_saved() {
    let shown = "ath sync on --yes --json -- garmin";
    for unsaved in [
        json!({ "provider": "garmin", "sync_on": false, "write_confirmed": false }),
        json!({ "provider": "garmin", "sync_on": false }),
        json!({ "providers": [], "write_confirmed": false }),
    ] {
        assert_eq!(summary(Some(unsaved.clone()), ""), format!("Nothing was saved: {shown}."), "{unsaved}");
    }
    let already = json!({ "provider": "garmin", "sync_on": true, "already_on": true });
    assert_eq!(summary(Some(already), ""), format!("Nothing changed: {shown}. It was already on."));
    for saved in [
        Some(json!({ "provider": "garmin", "sync_on": true, "write_confirmed": true })),
        Some(json!({ "records": [] })),
        None,
    ] {
        assert_eq!(summary(saved.clone(), "wrote 1 record"), format!("Done: {shown}."), "{saved:?}");
    }
    // A command that saves nothing can print its preview as JSON and then a
    // sentence. The summary reads that preview.
    let preview = "{\n  \"migration_needed\": false,\n  \"write_confirmed\": false\n}\nno migration is required\n";
    assert_eq!(summary(None, preview), format!("Nothing was saved: {shown}."));
    // What the command reported comes first.
    let reported = json!({ "repaired_record_count": 1 });
    assert_eq!(summary(Some(reported), preview), format!("Done: {shown}."));
}

/// `migrate` on a record that is current, and `repair` on a record with
/// nothing to repair, print their preview and a sentence, and change nothing.
/// Chat says so. A repair that rebuilds a row still says "Done".
#[test]
fn a_chat_save_that_changes_nothing_never_says_done() {
    let computer = Computer::new(true);
    let mut client = serve(&computer);
    // The form is never shown. If it were, the athlete would type the ID.
    client.types(Some(&LocalRecord(computer.record.clone()).database_id()));

    let migrated = client.call("migrate", json!({}));
    let output = done("migrate", &migrated);
    assert!(output["output"].as_str().unwrap().contains("no migration is required"), "{migrated}");
    assert_eq!(text(&migrated), "Nothing was saved: ath migrate --yes.", "{migrated}");

    let unchanged = client.call("repair", json!({}));
    let output = done("repair", &unchanged);
    assert!(output["output"].as_str().unwrap().contains("no provider-encoding repair is required"), "{unchanged}");
    assert_eq!(text(&unchanged), "Nothing was saved: ath repair --yes.", "{unchanged}");

    let damage = rusqlite::Connection::open(&computer.record).unwrap();
    damage
        .execute(
            "UPDATE point_measurements SET standard_value = standard_value + 1 WHERE record_id = ?1",
            [POINT_MEASUREMENT],
        )
        .unwrap();
    drop(damage);
    let repaired = client.call("repair", json!({}));
    assert_eq!(done("repair", &repaired)["repaired_record_count"], 1, "{repaired}");
    assert_eq!(text(&repaired), "Done: ath repair --yes.", "{repaired}");
    assert!(client.asked().is_empty(), "no form was shown");
}
