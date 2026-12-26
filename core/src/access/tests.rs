//! The filter with invented records: a recipient without a category gets no
//! trace of it (spec section 4.4), and the seven gaps of issue 76 stay closed.

use serde_json::json;

use super::*;
use crate::json::Value;

const NOW: &str = "2026-11-30T12:00:00.000Z";
const COACH: &str = "7d3f6c2e-1b9a-4c5d-8e7f-0a1b2c3d4e5f";
const OTHER_COACH: &str = "11111111-2222-4333-8444-555555555555";

fn record(id: &str, record_type: &str, data: Value) -> Value {
    json!({
        "record_id": id,
        "created_at": "2026-11-01T00:00:00.000Z",
        "current_revision": 1,
        "is_deleted": false,
        "record_type": record_type,
        "data": data,
    })
}

fn timestamp(zone: Option<&str>) -> Value {
    let mut receipt = json!({ "timestamp_text": "2026-11-20T07:00:00+01:00", "utc_offset_text": "+01:00", "utc_offset_meaning": "local_offset", "timestamp_basis": "offset_in_text" });
    if let Some(zone) = zone {
        receipt["source_time_zone"] = json!(zone);
        receipt["source_time_zone_meaning"] = json!("device_time_zone");
    }
    receipt
}

/// A workout with a marker string in every part a coach with only
/// `completed_workouts` must not see.
fn workout() -> Value {
    let mut extensions = serde_json::Map::new();
    extensions.insert("org.athleticstandard/hyrox-race".into(), json!({ "division": "open" }));
    extensions.insert("com.example.tracker/home".into(), json!("MARKER-EXTENSION 51.5007,-0.1246"));
    let mut workout = record(
        "01930000-0000-7000-8000-000000000001",
        "workout_session",
        json!({
            "source_id": "01930000-0000-7000-8000-0000000000aa",
            "received_at": "2026-11-20T09:00:00.000Z",
            "received_at_basis": "import_time",
            "supplied_fields": { "resting_heart_rate_setting_bpm": 52, "home_gym_gps": "MARKER-SUPPLIED 51.5007,-0.1246" },
            "start_at": "2026-11-20T06:00:00.000Z",
            "end_at": "2026-11-20T07:00:00.000Z",
            "input_start_timestamp": timestamp(Some("Europe/MARKER-ZONE")),
            "input_end_timestamp": timestamp(None),
            "activity_type": "Running",
            "name": "MARKER-NAME run past my house",
            "description": "MARKER-DESCRIPTION",
            "text_result": "MARKER-TEXT",
            "heart_rate_samples": [{ "offset_ms": 0, "bpm": 123.456 }],
            "route": [{ "recorded_at": "2026-11-20T06:00:00.000Z", "latitude_deg": 51.5007, "longitude_deg": -0.1246 }],
            "source_reported_summaries": [
                { "standard_value": 10000, "standard_unit": "m", "summary_type": "distance" },
                { "standard_value": 99, "standard_unit": "x", "summary_type": "MARKER-UNKNOWN-SUMMARY" }
            ],
            "sport": "running",
            "machine": "none",
            "environment": { "temperature_c": 12 }
        }),
    );
    workout["extensions"] = Value::Object(extensions);
    workout
}

fn coach(permissions: Vec<CategoryPermission>) -> AccessDescription {
    AccessDescription {
        recipient_kind: RecipientKind::Person,
        permissions,
        ends_at: None,
        full: None,
        author_id: Some(COACH.into()),
    }
}

fn read(category: Category, detail: DetailLevel) -> CategoryPermission {
    CategoryPermission {
        category,
        detail,
        operations: vec![AccessOperation::Read],
        window_start: None,
        window_end: None,
        ends_at: None,
    }
}

fn shown(access: &AccessDescription, records: &[Value], id: &str) -> Option<Value> {
    let lookup = MemoryLookup::new(records.iter().cloned());
    let filter = Filter::new(access, NOW, &lookup);
    let record = records.iter().find(|record| record["record_id"] == id)?;
    filter.record(record)
}

fn text(value: &Option<Value>) -> String {
    value.as_ref().map(|value| value.to_string()).unwrap_or_default()
}

#[test]
fn a_coach_without_a_category_gets_no_trace_of_it() {
    let records = vec![workout()];
    let access = coach(vec![read(Category::CompletedWorkouts, DetailLevel::Summary)]);
    let filtered = shown(&access, &records, "01930000-0000-7000-8000-000000000001");
    let output = text(&filtered);
    assert!(filtered.is_some());
    for marker in ["MARKER", "51.5007", "123.456", "Europe/"] {
        assert!(!output.contains(marker), "{marker} reached the coach: {output}");
    }
    let data = &filtered.unwrap()["data"];
    assert_eq!(data["activity_type"], "Running");
    assert_eq!(data["source_reported_summaries"].as_array().unwrap().len(), 1, "the known summary stays");
    assert_eq!(data["environment"]["temperature_c"], 12, "a workout's surroundings belong to the workout");
    assert!(data.get("supplied_fields").is_none(), "the supplied setting needs training_performance");
}

#[test]
fn each_category_brings_back_only_its_own_part() {
    let records = vec![workout()];
    let access = coach(vec![
        read(Category::CompletedWorkouts, DetailLevel::Summary),
        read(Category::WorkoutStreams, DetailLevel::Detail),
        read(Category::Location, DetailLevel::Detail),
        read(Category::TrainingPerformance, DetailLevel::Summary),
    ]);
    let filtered = shown(&access, &records, "01930000-0000-7000-8000-000000000001").unwrap();
    let data = &filtered["data"];
    assert!(data["route"].is_array());
    assert!(data["heart_rate_samples"].is_array());
    assert_eq!(data["input_start_timestamp"]["source_time_zone"], "Europe/MARKER-ZONE");
    assert_eq!(data["supplied_fields"], json!({ "resting_heart_rate_setting_bpm": 52 }));
    assert!(data.get("name").is_none(), "free text needs personal_notes");
    let extensions = filtered["extensions"].as_object().unwrap();
    assert_eq!(extensions.keys().collect::<Vec<_>>(), vec!["org.athleticstandard/hyrox-race"]);
}

#[test]
fn the_owner_sees_the_whole_record() {
    let records = vec![workout()];
    let filtered = shown(&AccessDescription::full(), &records, "01930000-0000-7000-8000-000000000001");
    assert_eq!(filtered.as_ref(), Some(&records[0]));
}

fn recording(id: &str, quantity: &str, workout: Option<&str>) -> Value {
    let mut data = json!({
        "source_id": "01930000-0000-7000-8000-0000000000aa",
        "received_at": "2026-11-20T09:00:00.000Z",
        "received_at_basis": "import_time",
        "quantity": quantity,
        "unit": "bpm",
        "reading_kind": "instant",
        "start_at": "2026-11-20T06:00:00.000Z",
        "end_at": "2026-11-20T07:00:00.000Z",
        "input_start_timestamp": timestamp(None),
        "window_ms": 300000,
        "reading_count": 0,
        "blocks": []
    });
    if let Some(workout) = workout {
        data["workout_session_id"] = json!(workout);
    }
    record(id, "device_recording", data)
}

/// Gap 1: a converted `read_workout_details` grant reads only recordings that
/// belong to a workout.
#[test]
fn workout_details_reach_only_recordings_of_a_workout() {
    let workout_id = "01930000-0000-7000-8000-000000000001";
    let records = vec![
        workout(),
        recording("01930000-0000-7000-8000-000000000011", "heart_rate", Some(workout_id)),
        recording("01930000-0000-7000-8000-000000000012", "heart_rate", None),
        recording("01930000-0000-7000-8000-000000000013", "position", Some(workout_id)),
    ];
    let access = coach(convert_legacy(&["read_workout_details"]).unwrap());
    assert!(shown(&access, &records, "01930000-0000-7000-8000-000000000011").is_some());
    assert!(shown(&access, &records, "01930000-0000-7000-8000-000000000012").is_none(), "all-day heart rate");
    assert!(shown(&access, &records, "01930000-0000-7000-8000-000000000013").is_none(), "a route needs location");
    let with_routes = coach(convert_legacy(&["read_workout_details", "read_gps_routes"]).unwrap());
    assert!(shown(&with_routes, &records, "01930000-0000-7000-8000-000000000013").is_some());
}

fn point(id: &str, quantity: &str) -> Value {
    record(
        id,
        "point_measurement",
        json!({
            "source_id": "01930000-0000-7000-8000-0000000000aa",
            "received_at": "2026-11-20T09:00:00.000Z",
            "received_at_basis": "import_time",
            "quantity": quantity,
            "recorded_at": "2026-11-20T06:00:00.000Z",
            "input_timestamp": timestamp(None),
            "value": { "standard_value": 62.5, "standard_unit": "ms" }
        }),
    )
}

fn authorship(author: Value, evidence: Value) -> Value {
    json!({ "author": author, "authored_at": "2026-11-21T00:00:00.000Z", "evidence": evidence, "content_version": 1, "status": "active" })
}

/// Gap 4: a saved calculation needs every input's category (D341).
#[test]
fn a_saved_calculation_needs_its_inputs_categories() {
    let hrv = point("01930000-0000-7000-8000-000000000021", "hrv_rmssd");
    let result = record(
        "01930000-0000-7000-8000-000000000022",
        "calculation_result",
        json!({
            "authorship": authorship(json!({ "author_type": "tool", "tool": "ath", "tool_version": "3.2.0", "calculation_version": "baseline-v1" }), json!([{ "record_id": "01930000-0000-7000-8000-000000000021", "revision": 1 }])),
            "calculation": "baseline",
            "method": "baseline-v1",
            "parameters": [],
            "results": [{ "name": "mean", "value": 62.5, "unit": "ms" }]
        }),
    );
    let records = vec![hrv, result];
    let setup = coach(convert_legacy(&["read_training_setup"]).unwrap());
    assert!(shown(&setup, &records, "01930000-0000-7000-8000-000000000022").is_none());
    let mut with_heart = convert_legacy(&["read_training_setup"]).unwrap();
    with_heart.push(read(Category::DailyHeart, DetailLevel::Summary));
    let filtered = shown(&coach(with_heart), &records, "01930000-0000-7000-8000-000000000022");
    assert!(filtered.is_some());
}

fn report(id: &str, report_type: &str, extra: Value) -> Value {
    let mut data = json!({
        "report_type": report_type,
        "reported_at": "2026-11-20T21:00:00.000Z",
        "input_reported_at": timestamp(None),
        "reported_via": "text",
        "note": "MARKER-JOURNAL Have any alcoholic drinks?: yes"
    });
    for (key, value) in extra.as_object().unwrap() {
        data[key] = value.clone();
    }
    record(id, "athlete_report", data)
}

/// Gap 5: journal answers are personal notes as a whole (D342).
#[test]
fn journal_answers_stay_private() {
    let nutrition = record(
        "01930000-0000-7000-8000-000000000033",
        "nutrition_entry",
        json!({ "reported_at": "2026-11-20T21:00:00.000Z", "input_reported_at": timestamp(None), "reported_via": "text", "athlete_description": "MARKER-JOURNAL alcohol: yes", "reported_items": [] }),
    );
    let records = vec![
        report("01930000-0000-7000-8000-000000000031", "stress", json!({})),
        report("01930000-0000-7000-8000-000000000032", "illness", json!({})),
        nutrition,
    ];
    let access = coach(vec![
        read(Category::MoodAndStressReports, DetailLevel::Summary),
        read(Category::InjuryIllness, DetailLevel::Detail),
        read(Category::Nutrition, DetailLevel::Detail),
    ]);
    assert!(shown(&access, &records, "01930000-0000-7000-8000-000000000031").is_none());
    assert!(shown(&access, &records, "01930000-0000-7000-8000-000000000033").is_none());
    let illness = shown(&access, &records, "01930000-0000-7000-8000-000000000032");
    assert!(illness.is_some(), "an illness report says what happened by its type");
    assert!(!text(&illness).contains("MARKER"));
}

/// Gap 6: data windows and end dates.
#[test]
fn windows_and_end_dates_limit_what_is_seen() {
    let records = vec![workout()];
    let id = "01930000-0000-7000-8000-000000000001";
    let mut late = read(Category::CompletedWorkouts, DetailLevel::Summary);
    late.window_start = Some("2026-11-21".into());
    assert!(shown(&coach(vec![late.clone()]), &records, id).is_none());
    late.window_start = Some("2026-11-20".into());
    late.window_end = Some("2026-11-20".into());
    assert!(shown(&coach(vec![late.clone()]), &records, id).is_some());
    late.ends_at = Some("2026-11-30T11:00:00.000Z".into());
    assert!(shown(&coach(vec![late.clone()]), &records, id).is_none(), "the category ended an hour ago");
    late.ends_at = None;
    let mut ended = coach(vec![late]);
    ended.ends_at = Some("2026-11-30T11:59:59.999Z".into());
    assert!(shown(&ended, &records, id).is_none(), "the whole permission ended");
}

#[test]
fn links_and_other_peoples_names_leave_no_trace() {
    let hidden = workout();
    let note = |id: &str, coach_id: &str, name: &str| {
        record(
            id,
            "coaching_note",
            json!({
                "authorship": authorship(json!({ "author_type": "coach", "coach": name, "coach_id": coach_id }), json!([{ "record_id": "01930000-0000-7000-8000-000000000001", "revision": 1 }])),
                "note": "Easy week."
            }),
        )
    };
    let records = vec![
        hidden,
        note("01930000-0000-7000-8000-000000000041", OTHER_COACH, "MARKER-OTHER-COACH"),
        note("01930000-0000-7000-8000-000000000042", COACH, "Me"),
    ];
    let access = coach(vec![read(Category::CoachingNotes, DetailLevel::Summary)]);
    let other = shown(&access, &records, "01930000-0000-7000-8000-000000000041");
    let output = text(&other);
    assert!(other.is_some());
    assert!(!output.contains("MARKER") && !output.contains("000000000001"), "{output}");
    let mine = shown(&coach(Vec::new()), &records, "01930000-0000-7000-8000-000000000042").unwrap();
    assert_eq!(mine["data"]["authorship"]["author"]["coach"], "Me", "a coach always sees their own notes");
}

#[test]
fn account_identity_is_never_shared() {
    let device = record(
        "01930000-0000-7000-8000-000000000051",
        "source_device",
        json!({ "source_id": "01930000-0000-7000-8000-0000000000aa", "model": "Watch", "serial_number": "MARKER-SERIAL" }),
    );
    let access = coach(vec![read(Category::DevicesAndConnections, DetailLevel::Summary)]);
    let filtered = shown(&access, &[device], "01930000-0000-7000-8000-000000000051");
    assert!(filtered.is_some());
    assert!(!text(&filtered).contains("MARKER"));
}

#[test]
fn an_unclassified_name_is_never_shared() {
    let score = record(
        "01930000-0000-7000-8000-000000000061",
        "provider_score",
        json!({ "source_id": "01930000-0000-7000-8000-0000000000aa", "received_at": "2026-11-20T09:00:00.000Z", "received_at_basis": "import_time", "metric": "new_vendor_index", "value": { "standard_value": 3, "standard_unit": "score" }, "scale": "0-10", "recorded_at": "2026-11-20T06:00:00.000Z", "input_timestamp": timestamp(None) }),
    );
    let everything: Vec<CategoryPermission> = CATEGORIES
        .iter()
        .filter(|info| info.category != Category::AccountIdentity && info.category != Category::DataFreshness)
        .map(|info| {
            let mut permission = read(info.category, info.top_level());
            permission.ends_at = Some("2027-01-01T00:00:00.000Z".into());
            permission
        })
        .collect();
    assert!(shown(&coach(everything), &[score], "01930000-0000-7000-8000-000000000061").is_none());
}

#[test]
fn a_coach_writes_only_their_own_records() {
    let access = coach(convert_legacy(&["add_coach_notes", "add_programming"]).unwrap());
    let note = |coach_id: &str| json!({ "authorship": authorship(json!({ "author_type": "coach", "coach": "C", "coach_id": coach_id }), json!([])), "note": "x" });
    let note_type = crate::model::RecordType::CoachingNote;
    assert!(check_write(&access, AccessOperation::Add, note_type, &note(COACH), None, NOW).is_ok());
    assert!(check_write(&access, AccessOperation::Add, note_type, &note(OTHER_COACH), None, NOW).is_err());
    let mine = note(COACH);
    let theirs = note(OTHER_COACH);
    assert!(check_write(&access, AccessOperation::Change, note_type, &mine, Some(&mine), NOW).is_ok());
    assert!(check_write(&access, AccessOperation::Change, note_type, &mine, Some(&theirs), NOW).is_err());
    assert!(check_write(&access, AccessOperation::Delete, note_type, &mine, Some(&mine), NOW).is_err());
    let workout_data = workout()["data"].clone();
    let workout_type = crate::model::RecordType::WorkoutSession;
    assert!(check_write(&access, AccessOperation::Add, workout_type, &workout_data, None, NOW).is_err());
}

#[test]
fn a_service_adds_only_measured_data_in_its_categories() {
    let access = AccessDescription {
        recipient_kind: RecipientKind::Service,
        permissions: vec![CategoryPermission {
            category: Category::DailyHeart,
            detail: DetailLevel::Summary,
            operations: vec![AccessOperation::Add, AccessOperation::Change, AccessOperation::Delete],
            window_start: None,
            window_end: None,
            ends_at: None,
        }],
        ends_at: None,
        full: None,
        author_id: None,
    };
    let hrv = point("01930000-0000-7000-8000-000000000021", "hrv_rmssd")["data"].clone();
    let weight = point("01930000-0000-7000-8000-000000000071", "body_weight")["data"].clone();
    let point_type = crate::model::RecordType::PointMeasurement;
    assert!(check_write(&access, AccessOperation::Add, point_type, &hrv, None, NOW).is_ok());
    assert!(check_write(&access, AccessOperation::Add, point_type, &weight, None, NOW).is_err());
    let lookup = MemoryLookup::new([point("01930000-0000-7000-8000-000000000021", "hrv_rmssd")]);
    let filter = Filter::new(&access, NOW, &lookup);
    assert!(!filter.sees("01930000-0000-7000-8000-000000000021"), "a service reads nothing");
}

#[test]
fn the_category_pages_name_every_category() {
    let pages = category_pages();
    let text_of = |name: &str| {
        let path = format!("{CATEGORY_PAGES_FOLDER}/{name}.mdx");
        pages.iter().find(|page| page.path == path).unwrap_or_else(|| panic!("no page {path}")).text.clone()
    };
    let index = text_of("index");
    for category in Category::ALL {
        let area = area_name(category_info(*category).group);
        let link = format!("[`{category}`](/reference/format/data-categories/{area}#{category})");
        assert!(index.contains(&format!("- {link}: ")), "{category}");
        assert!(text_of(&area).contains(&format!("\n## `{category}`\n")), "{category}");
    }
}

/// The athlete profile's equipment, schedule, and food needs (D371, D373),
/// with a marker in every part that needs more than `profile_basics`.
fn profile() -> Value {
    record(
        "01930000-0000-7000-8000-000000000081",
        "athlete_profile",
        json!({
            "display_units": "metric",
            "preferences": { "main_sports": ["rowing"], "communication": "MARKER-COMMUNICATION" },
            "equipment": [{ "name": "dumbbells", "detail": "pairs from 5 to 25 kg", "place": "home" }],
            "training_schedule": { "days_per_week": 4, "preferred_days": ["monday"], "note": "MARKER-SCHEDULE-NOTE" },
            "nutrition": {
                "diets": ["MARKER-DIET vegetarian"],
                "food_allergies": ["MARKER-ALLERGY peanuts"],
                "food_intolerances": ["MARKER-INTOLERANCE lactose"],
                "foods_avoided": ["MARKER-AVOIDED mushrooms"]
            }
        }),
    )
}

#[test]
fn profile_basics_shows_equipment_and_the_schedule_but_no_food_needs() {
    let records = vec![profile()];
    let id = "01930000-0000-7000-8000-000000000081";
    let access = coach(vec![read(Category::ProfileBasics, DetailLevel::Summary)]);
    let filtered = shown(&access, &records, id).unwrap();
    let data = &filtered["data"];
    assert_eq!(data["equipment"][0]["name"], "dumbbells");
    assert_eq!(data["training_schedule"]["days_per_week"], 4);
    assert_eq!(data["preferences"]["main_sports"][0], "rowing");
    assert!(data.get("nutrition").is_none(), "an object left with no part is left out");
    assert!(!text(&Some(filtered.clone())).contains("MARKER"), "{filtered}");
}

#[test]
fn food_allergies_need_clinical_records_and_the_rest_needs_nutrition() {
    let records = vec![profile()];
    let id = "01930000-0000-7000-8000-000000000081";
    let nutrition = coach(vec![
        read(Category::ProfileBasics, DetailLevel::Summary),
        read(Category::Nutrition, DetailLevel::Summary),
    ]);
    let output = text(&shown(&nutrition, &records, id));
    assert!(output.contains("MARKER-DIET") && output.contains("MARKER-AVOIDED"), "{output}");
    assert!(!output.contains("MARKER-ALLERGY") && !output.contains("MARKER-INTOLERANCE"), "{output}");

    let mut clinical = read(Category::ClinicalRecords, DetailLevel::Summary);
    clinical.ends_at = Some("2027-01-01T00:00:00.000Z".into());
    let health = coach(vec![read(Category::ProfileBasics, DetailLevel::Summary), clinical]);
    let output = text(&shown(&health, &records, id));
    assert!(output.contains("MARKER-ALLERGY") && output.contains("MARKER-INTOLERANCE"), "{output}");
    assert!(!output.contains("MARKER-DIET") && !output.contains("MARKER-AVOIDED"), "{output}");

    // Every part also needs the profile's own category (D340).
    let without_basics = coach(vec![read(Category::Nutrition, DetailLevel::Summary)]);
    assert!(shown(&without_basics, &records, id).is_none());
}

#[test]
fn the_schedule_note_and_communication_are_personal_notes() {
    let records = vec![profile()];
    let id = "01930000-0000-7000-8000-000000000081";
    let mut notes = read(Category::PersonalNotes, DetailLevel::Summary);
    notes.ends_at = Some("2027-01-01T00:00:00.000Z".into());
    let access = coach(vec![read(Category::ProfileBasics, DetailLevel::Summary), notes]);
    let output = text(&shown(&access, &records, id));
    assert!(output.contains("MARKER-SCHEDULE-NOTE") && output.contains("MARKER-COMMUNICATION"), "{output}");
}

#[test]
fn a_nutrition_target_is_nutrition_and_a_coach_may_write_their_own() {
    let target = |coach_id: &str| {
        json!({
            "authorship": authorship(json!({ "author_type": "coach", "coach": "C", "coach_id": coach_id }), json!([])),
            "nutrient_name": "protein", "amount": 140, "unit": "g", "effective_date": "2026-11-20"
        })
    };
    let records = vec![record("01930000-0000-7000-8000-000000000082", "nutrition_target", target(COACH))];
    let id = "01930000-0000-7000-8000-000000000082";
    assert!(shown(&coach(vec![read(Category::Nutrition, DetailLevel::Summary)]), &records, id).is_some());
    let other = AccessDescription {
        author_id: Some(OTHER_COACH.into()),
        ..coach(vec![read(Category::GoalsAndEvents, DetailLevel::Detail)])
    };
    assert!(shown(&other, &records, id).is_none());

    let mut write = read(Category::Nutrition, DetailLevel::Summary);
    write.operations = vec![AccessOperation::Read, AccessOperation::Add, AccessOperation::Change];
    let access = coach(vec![write]);
    let target_type = crate::model::RecordType::NutritionTarget;
    assert!(check_write(&access, AccessOperation::Add, target_type, &target(COACH), None, NOW).is_ok());
    assert!(check_write(&access, AccessOperation::Add, target_type, &target(OTHER_COACH), None, NOW).is_err());
    let profile_data = profile()["data"].clone();
    let profile_type = crate::model::RecordType::AthleteProfile;
    assert!(
        check_write(&access, AccessOperation::Change, profile_type, &profile_data, Some(&profile_data), NOW).is_err()
    );
}

fn app(permissions: Vec<CategoryPermission>) -> AccessDescription {
    AccessDescription { recipient_kind: RecipientKind::App, permissions, ends_at: None, full: None, author_id: None }
}

#[test]
fn an_apps_change_keeps_the_parts_it_cannot_read() {
    let mut basics = read(Category::ProfileBasics, DetailLevel::Summary);
    basics.operations = vec![AccessOperation::Read, AccessOperation::Change];
    let access = app(vec![basics, read(Category::Nutrition, DetailLevel::Summary)]);
    let profile_type = crate::model::RecordType::AthleteProfile;
    let existing = profile()["data"].clone();

    // The app sends back what it read, with new units and one more food avoided.
    let lookup = MemoryLookup::new([profile()]);
    let mut sent = Filter::new(&access, NOW, &lookup).record(&profile()).unwrap()["data"].clone();
    assert!(sent["nutrition"].get("food_allergies").is_none(), "the app cannot read allergies");
    sent["display_units"] = json!("imperial");
    sent["nutrition"]["foods_avoided"] = json!(["MARKER-AVOIDED mushrooms", "olives"]);
    let kept = keep_unread_parts(&access, profile_type, &sent, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["display_units"], "imperial");
    assert_eq!(kept["nutrition"]["foods_avoided"][1], "olives");
    assert_eq!(kept["nutrition"]["food_allergies"], existing["nutrition"]["food_allergies"]);
    assert_eq!(kept["nutrition"]["food_intolerances"], existing["nutrition"]["food_intolerances"]);
    assert_eq!(kept["training_schedule"]["note"], existing["training_schedule"]["note"]);
    assert_eq!(kept["preferences"]["communication"], existing["preferences"]["communication"]);
    assert_eq!(kept["default_time_zone"], existing["default_time_zone"]);

    // A part the app cannot read cannot be changed, added, or emptied by it.
    let mut changed = sent.clone();
    changed["nutrition"]["food_allergies"] = json!(["shellfish"]);
    let refused = keep_unread_parts(&access, profile_type, &changed, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot read nutrition.food_allergies, so it cannot change it");
    let mut note = sent.clone();
    note["training_schedule"]["note"] = json!("Evenings");
    assert!(keep_unread_parts(&access, profile_type, &note, &existing, NOW, &lookup).is_err());

    // Leaving out the whole object keeps the hidden parts and drops the rest.
    let mut without = sent.clone();
    without.as_object_mut().unwrap().remove("nutrition");
    let kept = keep_unread_parts(&access, profile_type, &without, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["nutrition"].as_object().unwrap().len(), 2, "{}", kept["nutrition"]);

    // The owner and a coach are unchanged.
    assert_eq!(
        keep_unread_parts(&AccessDescription::full(), profile_type, &sent, &existing, NOW, &lookup).unwrap(),
        sent
    );
    assert_eq!(keep_unread_parts(&coach(vec![]), profile_type, &sent, &existing, NOW, &lookup).unwrap(), sent);
}

fn change(category: Category, detail: DetailLevel) -> CategoryPermission {
    let mut permission = read(category, detail);
    permission.operations = vec![AccessOperation::Read, AccessOperation::Change];
    permission
}

fn attachment(id: &str, deleted: bool) -> Value {
    let mut attachment = record(
        id,
        "attachment",
        json!({ "file_name": "photo.png", "media_type": "image/png", "byte_count": 10, "sha256": "0".repeat(64) }),
    );
    attachment["is_deleted"] = json!(deleted);
    attachment
}

#[test]
fn an_apps_change_keeps_links_to_records_it_cannot_see() {
    const SEEN: &str = "01930000-0000-7000-8000-0000000000c1";
    const GONE: &str = "01930000-0000-7000-8000-0000000000c2";
    const NEW: &str = "01930000-0000-7000-8000-0000000000c3";
    const WORKOUT: &str = "01930000-0000-7000-8000-000000000001";
    let access = app(vec![
        change(Category::SessionFeedback, DetailLevel::Summary),
        read(Category::AttachmentsAndFiles, DetailLevel::Summary),
    ]);
    let soreness = report(
        "01930000-0000-7000-8000-0000000000c9",
        "soreness",
        json!({ "rating": 3, "attachment_ids": [SEEN, GONE], "workout_session_id": WORKOUT }),
    );
    let records =
        vec![workout(), attachment(SEEN, false), attachment(GONE, true), attachment(NEW, false), soreness.clone()];
    let lookup = MemoryLookup::new(records);
    let shown = Filter::new(&access, NOW, &lookup).record(&soreness).unwrap()["data"].clone();
    assert_eq!(shown["attachment_ids"], json!([SEEN]), "a deleted photo is not shown");
    assert!(shown.get("workout_session_id").is_none(), "the app cannot see workouts");
    let report_type = crate::model::RecordType::AthleteReport;
    let existing = soreness["data"].clone();

    // A new rating and one more photo: the hidden photo and the workout stay linked.
    let mut sent = shown.clone();
    sent["rating"] = json!(4);
    sent["attachment_ids"] = json!([SEEN, NEW]);
    let kept = keep_unread_parts(&access, report_type, &sent, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["rating"], 4);
    assert_eq!(kept["attachment_ids"], json!([SEEN, NEW, GONE]));
    assert_eq!(kept["workout_session_id"], WORKOUT);
    assert_eq!(kept["note"], existing["note"], "the note is free text the app cannot read");

    // Removing the photo it sees keeps only the hidden one.
    let mut fewer = shown.clone();
    fewer.as_object_mut().unwrap().remove("attachment_ids");
    let kept = keep_unread_parts(&access, report_type, &fewer, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["attachment_ids"], json!([GONE]));

    // The app cannot link to a record it cannot see, or replace a hidden link.
    let mut hidden = shown.clone();
    hidden["attachment_ids"] = json!([SEEN, GONE]);
    let refused = keep_unread_parts(&access, report_type, &hidden, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot see the record named in attachment_ids, so it cannot link to it");
    let mut relinked = shown.clone();
    relinked["workout_session_id"] = json!(NEW);
    let refused = keep_unread_parts(&access, report_type, &relinked, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot see all of workout_session_id, so it cannot change it");
}

#[test]
fn an_apps_change_keeps_hidden_supplied_fields_and_summaries() {
    let access = app(vec![
        change(Category::CompletedWorkouts, DetailLevel::Summary),
        read(Category::TrainingPerformance, DetailLevel::Summary),
    ]);
    let stored = workout();
    let existing = stored["data"].clone();
    let lookup = MemoryLookup::new([stored.clone()]);
    let shown = Filter::new(&access, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    assert_eq!(shown["supplied_fields"], json!({ "resting_heart_rate_setting_bpm": 52 }));
    let workout_type = crate::model::RecordType::WorkoutSession;

    // Sent back as shown, with a new activity type: every hidden part stays.
    let mut sent = shown.clone();
    sent["activity_type"] = json!("Rowing");
    let kept = keep_unread_parts(&access, workout_type, &sent, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["activity_type"], "Rowing");
    for field in
        ["supplied_fields", "source_reported_summaries", "route", "heart_rate_samples", "name", "input_start_timestamp"]
    {
        assert_eq!(kept[field], existing[field], "{field}");
    }

    // A visible supplied field and a visible summary change; the hidden ones stay.
    let mut edited = sent.clone();
    edited["supplied_fields"] = json!({ "resting_heart_rate_setting_bpm": 50 });
    edited["source_reported_summaries"] =
        json!([{ "standard_value": 10500, "standard_unit": "m", "summary_type": "distance" }]);
    let kept = keep_unread_parts(&access, workout_type, &edited, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["supplied_fields"]["resting_heart_rate_setting_bpm"], 50);
    assert_eq!(kept["supplied_fields"]["home_gym_gps"], existing["supplied_fields"]["home_gym_gps"]);
    let summaries = kept["source_reported_summaries"].as_array().unwrap();
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0]["standard_value"], 10500);
    assert_eq!(summaries[1]["summary_type"], "MARKER-UNKNOWN-SUMMARY");

    // The app cannot add a supplied field or a summary it cannot read.
    let mut supplied = sent.clone();
    supplied["supplied_fields"]["home_gym_gps"] = json!("somewhere else");
    let refused = keep_unread_parts(&access, workout_type, &supplied, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot read supplied_fields.home_gym_gps, so it cannot change it");
    let mut summary = sent.clone();
    summary["source_reported_summaries"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "standard_value": 1, "standard_unit": "x", "summary_type": "MARKER-UNKNOWN-SUMMARY" }));
    assert!(keep_unread_parts(&access, workout_type, &summary, &existing, NOW, &lookup).is_err());

    // A field with a hidden part, the start time's named time zone, cannot be replaced.
    let mut start = sent.clone();
    start["input_start_timestamp"]["timestamp_text"] = json!("2026-11-20T08:00:00+01:00");
    let refused = keep_unread_parts(&access, workout_type, &start, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot see all of input_start_timestamp, so it cannot change it");
}

#[test]
fn an_apps_change_keeps_each_laps_hidden_summaries_in_place() {
    let access = app(vec![change(Category::CompletedWorkouts, DetailLevel::Summary)]);
    let mut stored = workout();
    stored["data"]["segments"] = json!([
        { "label": "lap 1", "source_reported_summaries": [
            { "standard_value": 5000, "standard_unit": "m", "summary_type": "distance" },
            { "standard_value": 7, "standard_unit": "x", "summary_type": "MARKER-UNKNOWN-SUMMARY" }
        ] },
        { "label": "lap 2", "source_reported_summaries": [
            { "standard_value": 5000, "standard_unit": "m", "summary_type": "distance" }
        ] }
    ]);
    let existing = stored["data"].clone();
    let lookup = MemoryLookup::new([stored.clone()]);
    let shown = Filter::new(&access, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    assert_eq!(shown["segments"][0]["source_reported_summaries"].as_array().unwrap().len(), 1);
    let workout_type = crate::model::RecordType::WorkoutSession;

    // Renaming a lap keeps its hidden summary at the same lap.
    let mut renamed = shown.clone();
    renamed["segments"][0]["label"] = json!("warm-up");
    let kept = keep_unread_parts(&access, workout_type, &renamed, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["segments"][0]["label"], "warm-up");
    assert_eq!(kept["segments"][0]["source_reported_summaries"], existing["segments"][0]["source_reported_summaries"]);
    assert_eq!(kept["segments"][1], existing["segments"][1]);

    // While a lap holds a hidden summary, the app cannot add or remove laps.
    let mut fewer = shown.clone();
    fewer["segments"].as_array_mut().unwrap().pop();
    let refused = keep_unread_parts(&access, workout_type, &fewer, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot read every summary in segments, so it cannot add or remove laps");
}
