//! Follow-up questions in `ath log` (3.0.0 spec section 8, D297, D298): the
//! lift and injury examples, skipping, preferences, and assumptions.

mod common;

use common::{fixture, private_folder, Session};
use serde_json::Value;

fn preview(session: &Session, args: &[&str]) -> Value {
    let mut all = vec!["log"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = session.run(&all);
    assert_eq!((output.status, output.stderr.as_str()), (0, ""), "{}", output.stdout);
    serde_json::from_str(&output.stdout).unwrap()
}

fn types(preview: &Value) -> Vec<String> {
    preview["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["record_type"].as_str().unwrap().to_string())
        .collect()
}

fn question_ids(preview: &Value) -> Vec<String> {
    preview["questions"].as_array().map_or_else(Vec::new, |questions| {
        questions.iter().map(|question| question["id"].as_str().unwrap().to_string()).collect()
    })
}

const AT: &str = "2026-08-13T18:00:00.000Z";

#[test]
fn a_405_lb_squat_asks_two_questions_and_saves_the_maximum_only_after_both_yes() {
    let folder = private_folder();
    fixture(folder.path());
    let session = Session::piped(folder.path());
    let entry = "I just did a 405 lb back squat one-rep max";

    let asked = preview(&session, &[entry, "--at", AT]);
    assert_eq!(asked["question_count"], 2);
    assert_eq!(question_ids(&asked), ["one_full_rep", "plan_from_it"]);
    assert_eq!(types(&asked), ["workout_session"], "nothing is guessed: no maximum until both answers");
    let workout = &asked["records"][0]["data"];
    assert_eq!(workout["sets"][0]["movement"], "back squat");
    assert_eq!(workout["sets"][0]["weight"], 405);
    assert_eq!(workout["sets"][0]["weight_unit"], "lb");
    assert_eq!(workout["sport"], "strength");
    assert_eq!(workout["machine"], "none");

    let answered =
        preview(&session, &[entry, "--at", AT, "--answer", "one_full_rep=yes", "--answer", "plan_from_it=yes"]);
    assert!(answered.get("questions").is_none());
    assert_eq!(types(&answered), ["workout_session", "intensity_reference"]);
    let reference = &answered["records"][1]["data"];
    assert_eq!(reference["quantity"], "one_rep_max");
    assert_eq!(reference["unit"], "kg");
    assert!((reference["value"].as_f64().unwrap() - 183.70490985).abs() < 1e-9);
    assert_eq!(reference["movement"], "back squat");
    assert_eq!(reference["basis"], "test");
    assert_eq!(reference["effective_date"], "2026-08-13");
    assert_eq!(reference["authorship"]["evidence"][0]["record_id"], answered["records"][0]["record_id"]);
    assert_eq!(
        answered["answered"][0],
        serde_json::json!({ "id": "one_full_rep", "value": "yes", "basis": "answered" })
    );

    let not_planned =
        preview(&session, &[entry, "--at", AT, "--answer", "one_full_rep=yes", "--answer", "plan_from_it=no"]);
    assert_eq!(types(&not_planned), ["workout_session"]);
    let missed = preview(&session, &[entry, "--at", AT, "--answer", "one_full_rep=no"]);
    assert_eq!(types(&missed), ["workout_session"]);
    assert!(missed["records"][0]["data"].get("sets").is_none(), "a missed lift keeps the text, not a set");

    let wrong = session.run(&["log", entry, "--answer", "one_full_rep=maybe", "--json"]);
    assert_eq!(wrong.status, 1);
    assert!(wrong.stderr.contains("one_full_rep takes yes, no, not maybe"), "{}", wrong.stderr);
    let assumed = session.run(&["log", entry, "--assume", "one_full_rep=yes", "--json"]);
    assert!(assumed.stderr.contains("one_full_rep cannot be assumed"), "{}", assumed.stderr);

    let written = session.run(&[
        "log",
        entry,
        "--at",
        AT,
        "--answer",
        "one_full_rep=yes",
        "--answer",
        "plan_from_it=yes",
        "--yes",
    ]);
    assert_eq!((written.status, written.stderr.as_str()), (0, ""), "{}", written.stdout);
    assert!(written.stdout.contains("intensity_reference"), "{}", written.stdout);
}

#[test]
fn left_knee_pain_since_tuesday_fills_side_region_and_day_and_asks_the_rest() {
    let folder = private_folder();
    fixture(folder.path());
    let session = Session::piped(folder.path());
    // 2026-08-13 is a Thursday, so "since Tuesday" is 2026-08-11.
    let first = preview(&session, &["Left knee pain since Tuesday", "--at", AT]);
    assert_eq!(types(&first), ["athlete_report"]);
    let report = &first["records"][0]["data"];
    assert_eq!(report["report_type"], "injury");
    assert_eq!(report["body_region"], "knee");
    assert_eq!(report["side"], "left");
    assert_eq!(report["onset_date"], "2026-08-11");
    assert_eq!(report["problem_status"], "new", "no earlier report of this problem");
    assert_eq!(question_ids(&first), ["onset", "training_impact"]);

    // Skipping every question still writes, with those fields empty.
    let written = session.run(&["log", "Left knee pain since Tuesday", "--at", AT, "--yes"]);
    assert_eq!((written.status, written.stderr.as_str()), (0, ""), "{}", written.stdout);
    let report_id = written
        .stdout
        .lines()
        .find(|line| line.contains("athlete_report"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();

    // A later report of the same knee asks whether it is the same problem.
    let later = "2026-08-15T18:00:00.000Z";
    let follow = preview(&session, &["left knee hurts again", "--at", later]);
    assert_eq!(question_ids(&follow), ["same_problem", "onset", "onset_date", "training_impact"]);
    assert!(follow["questions"][0]["question"].as_str().unwrap().contains("2026-08-13"));
    let same = preview(
        &session,
        &[
            "left knee hurts again",
            "--at",
            later,
            "--answer",
            "same_problem=yes",
            "--answer",
            "training_impact=reduced",
        ],
    );
    let data = &same["records"][0]["data"];
    assert_eq!(data["problem_status"], "ongoing");
    assert_eq!(data["first_report_id"], report_id.as_str());
    assert_eq!(data["training_impact"], "reduced");

    let ill = preview(&session, &["feeling sick since yesterday", "--at", later]);
    assert_eq!(ill["records"][0]["data"]["report_type"], "illness");
    assert_eq!(ill["records"][0]["data"]["onset_date"], "2026-08-14");
    assert!(ill["records"][0]["data"].get("side").is_none());
}

#[test]
fn the_athletes_preference_sets_which_questions_are_asked_and_what_may_be_assumed() {
    let folder = private_folder();
    let fixture = fixture(folder.path());
    let session = Session::piped(folder.path());
    let workout = |sport: &str| {
        serde_json::json!({ "record_type": "workout_session", "data": {
            "source_id": common::MANUAL_SOURCE, "received_at": AT, "received_at_basis": "local_write_time",
            "start_at": AT, "end_at": AT,
            "input_start_timestamp": { "timestamp_text": AT, "timestamp_basis": "source_instant", "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset" },
            "input_end_timestamp": { "timestamp_text": AT, "timestamp_basis": "source_instant", "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset" },
            "source_reported_summaries": [], "sport": sport } })
        .to_string()
    };

    // With no preferences, a workout that names a sport and no machine asks.
    let asked = preview(&session, &[&workout("rowing")]);
    assert_eq!(question_ids(&asked), ["machine_0"]);
    assert_eq!(asked["records"][0]["data"]["machine"], "unknown", "an unanswered machine is unknown, never guessed");
    let answered = preview(&session, &[&workout("rowing"), "--answer", "machine_0=rowing_machine"]);
    assert_eq!(answered["records"][0]["data"]["machine"], "rowing_machine");
    assert_eq!(answered["records"][0]["data"]["field_basis"]["machine"], "athlete");
    let early = session.run(&["log", &workout("rowing"), "--assume", "machine_0=rowing_machine", "--json"]);
    assert!(early.stderr.contains("only when the athlete chose not to be asked"), "{}", early.stderr);

    // The athlete saves preferences: rowing is on a rowing machine, and ask nothing.
    let profile = serde_json::json!({ "record_type": "athlete_profile", "data": { "preferences": {
        "follow_up_questions": "ask_none", "machine_defaults": [{ "sport": "rowing", "machine": "rowing_machine" }] } } });
    let saved = session.run(&["log", &profile.to_string(), "--yes"]);
    assert_eq!((saved.status, saved.stderr.as_str()), (0, ""), "{}", saved.stdout);
    let _ = &fixture;

    let defaulted = preview(&session, &[&workout("rowing")]);
    assert!(defaulted.get("questions").is_none());
    assert_eq!(defaulted["records"][0]["data"]["machine"], "rowing_machine");
    assert_eq!(defaulted["records"][0]["data"]["field_basis"]["machine"], "preference_default");

    let quiet = preview(&session, &[&workout("running")]);
    assert!(quiet.get("questions").is_none(), "ask_none asks nothing");
    assert_eq!(quiet["not_asked"], serde_json::json!(["machine_0"]));
    assert_eq!(quiet["records"][0]["data"]["machine"], "unknown");
    let assumed = preview(&session, &[&workout("running"), "--assume", "machine_0=treadmill"]);
    assert_eq!(assumed["records"][0]["data"]["machine"], "treadmill");
    assert_eq!(assumed["records"][0]["data"]["field_basis"]["machine"], "assumed");
    assert_eq!(assumed["answered"][0]["basis"], "assumed");

    // A lift's questions change what is saved, so ask_none leaves them unasked
    // and saves no maximum.
    let lift = preview(&session, &["I just did a 405 lb back squat one-rep max", "--at", AT]);
    assert_eq!(types(&lift), ["workout_session"]);
    assert_eq!(lift["not_asked"], serde_json::json!(["one_full_rep", "plan_from_it"]));
}
