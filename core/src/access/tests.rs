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

    // The app sends back what it read, with new units.
    let lookup = MemoryLookup::new([profile()]);
    let mut sent = Filter::new(&access, NOW, &lookup).record(&profile()).unwrap()["data"].clone();
    assert!(sent["nutrition"].get("food_allergies").is_none(), "the app cannot read allergies");
    sent["display_units"] = json!("imperial");
    let kept = keep_unread_parts(&access, profile_type, &sent, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["display_units"], "imperial");
    assert_eq!(kept["nutrition"]["foods_avoided"], existing["nutrition"]["foods_avoided"]);
    assert_eq!(kept["nutrition"]["food_allergies"], existing["nutrition"]["food_allergies"]);
    assert_eq!(kept["nutrition"]["food_intolerances"], existing["nutrition"]["food_intolerances"]);
    assert_eq!(kept["training_schedule"]["note"], existing["training_schedule"]["note"]);
    assert_eq!(kept["preferences"]["communication"], existing["preferences"]["communication"]);
    assert_eq!(kept["default_time_zone"], existing["default_time_zone"]);

    // With read-only nutrition, the app cannot change the foods avoided.
    let mut avoided = sent.clone();
    avoided["nutrition"]["foods_avoided"] = json!(["MARKER-AVOIDED mushrooms", "olives"]);
    let refused = keep_unread_parts(&access, profile_type, &avoided, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app may not change nutrition, so it cannot change nutrition.foods_avoided");

    // A part the app cannot read cannot be changed, added, or emptied by it.
    let mut changed = sent.clone();
    changed["nutrition"]["food_allergies"] = json!(["shellfish"]);
    let refused = keep_unread_parts(&access, profile_type, &changed, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot read nutrition.food_allergies, so it cannot change it");
    let mut note = sent.clone();
    note["training_schedule"]["note"] = json!("Evenings");
    assert!(keep_unread_parts(&access, profile_type, &note, &existing, NOW, &lookup).is_err());

    // With change access to nutrition, one more food avoided is saved, and
    // the hidden parts stay.
    let mut basics = read(Category::ProfileBasics, DetailLevel::Summary);
    basics.operations = vec![AccessOperation::Read, AccessOperation::Change];
    let changer = app(vec![basics, change(Category::Nutrition, DetailLevel::Summary)]);
    let kept = keep_unread_parts(&changer, profile_type, &avoided, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["display_units"], "imperial");
    assert_eq!(kept["nutrition"]["foods_avoided"][1], "olives");
    assert_eq!(kept["nutrition"]["food_allergies"], existing["nutrition"]["food_allergies"]);
    assert_eq!(kept["nutrition"]["food_intolerances"], existing["nutrition"]["food_intolerances"]);

    // Leaving out the whole object keeps the hidden parts and drops the rest.
    let mut without = sent.clone();
    without.as_object_mut().unwrap().remove("nutrition");
    let kept = keep_unread_parts(&changer, profile_type, &without, &existing, NOW, &lookup).unwrap();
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

/// Data for an app's change that is not a record of its type is refused in the
/// decoder's words, before any part is put back and before any permission is
/// checked: a misspelled field, and a value of the wrong kind where an object, a
/// list, or a record ID belongs.
#[test]
fn an_apps_change_with_data_of_the_wrong_shape_is_refused_in_the_decoders_words() {
    use crate::model::{RecordData, RecordType};
    let access = app(vec![change(Category::ProfileBasics, DetailLevel::Summary)]);
    let stamp = json!({ "timestamp_text": "2026-11-20T06:00:00Z", "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" });
    let soreness = report(
        "01930000-0000-7000-8000-0000000000c9",
        "soreness",
        json!({ "rating": 3, "rating_scale": "zero_to_ten", "input_reported_at": stamp }),
    );
    let workout = record(
        "01930000-0000-7000-8000-000000000001",
        "workout_session",
        json!({
            "source_id": "01930000-0000-7000-8000-0000000000aa", "received_at": "2026-11-20T09:00:00.000Z",
            "received_at_basis": "import_time", "start_at": "2026-11-20T06:00:00.000Z", "end_at": "2026-11-20T07:00:00.000Z",
            "input_start_timestamp": stamp, "input_end_timestamp": stamp, "activity_type": "Running",
            "source_reported_summaries": [], "sport": "running", "machine": "none"
        }),
    );
    let lookup = MemoryLookup::new([profile(), workout.clone(), soreness.clone()]);
    type Edit = fn(&mut Value);
    let cases: [(RecordType, Value, Edit, &str); 10] = [
        (
            RecordType::AthleteProfile,
            profile(),
            |data| data["nutrtion"] = json!({}),
            "record: Unrecognized key: \"nutrtion\"",
        ),
        (
            RecordType::AthleteProfile,
            profile(),
            |data| {
                data["nutrtion"] = json!({});
                data["diet"] = json!([]);
            },
            "record: Unrecognized keys: \"nutrtion\", \"diet\"",
        ),
        (
            RecordType::AthleteProfile,
            profile(),
            |data| data["nutrition"]["alergies"] = json!(["peanuts"]),
            "nutrition: Unrecognized key: \"alergies\"",
        ),
        (
            RecordType::AthleteProfile,
            profile(),
            |data| data["training_schedule"] = json!("four days"),
            "training_schedule: Invalid input: expected object, received string",
        ),
        (
            RecordType::WorkoutSession,
            workout.clone(),
            |data| data["supplied_fields"] = json!([]),
            "supplied_fields: Invalid input: expected record, received array",
        ),
        (
            RecordType::WorkoutSession,
            workout.clone(),
            |data| data["source_reported_summaries"] = json!([5]),
            "source_reported_summaries.0: Invalid input: expected object, received number",
        ),
        (
            RecordType::WorkoutSession,
            workout.clone(),
            |data| data["segments"] = json!("laps"),
            "segments: Invalid input: expected array, received string",
        ),
        (
            RecordType::WorkoutSession,
            workout.clone(),
            |data| data["segments"] = json!([{ "label": "lap 1", "source_reported_summaries": {} }]),
            "segments.0.source_reported_summaries: Invalid input: expected array, received object",
        ),
        (
            RecordType::AthleteReport,
            soreness.clone(),
            |data| data["attachment_ids"] = json!([5]),
            "attachment_ids.0: Invalid input: expected string, received number",
        ),
        (
            RecordType::AthleteReport,
            soreness.clone(),
            |data| data["workout_session_id"] = json!(5),
            "workout_session_id: Invalid input: expected string, received number",
        ),
    ];
    for (record_type, stored, edit, message) in cases {
        let existing = stored["data"].clone();
        RecordData::decode(record_type, &existing).unwrap_or_else(|error| panic!("{record_type}: {error}"));
        let mut sent = existing.clone();
        edit(&mut sent);
        let decoded = RecordData::decode(record_type, &sent).unwrap_err().to_string();
        assert_eq!(decoded, message, "the decoder's words");
        assert_eq!(check_sent_shape(&access, record_type, &sent).unwrap_err(), message);
        assert_eq!(keep_unread_parts(&access, record_type, &sent, &existing, NOW, &lookup).unwrap_err(), message);
    }

    // Data that is not an object at all.
    let refused = check_sent_shape(&access, RecordType::AthleteProfile, &json!("metric")).unwrap_err();
    assert_eq!(refused, "record: Invalid input: expected object, received string");

    // Null is no value, as in the merge, and other recipients' data is decoded whole.
    let mut cleared = profile()["data"].clone();
    cleared["training_schedule"] = Value::Null;
    assert!(check_sent_shape(&access, RecordType::AthleteProfile, &cleared).is_ok());
    let mut misspelled = profile()["data"].clone();
    misspelled["nutrtion"] = json!({});
    assert!(check_sent_shape(&AccessDescription::full(), RecordType::AthleteProfile, &misspelled).is_ok());
    assert!(check_sent_shape(&coach(vec![]), RecordType::AthleteProfile, &misspelled).is_ok());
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

    // A visible supplied field and a visible summary change; the hidden ones
    // stay. The supplied setting is training_performance, so changing it needs
    // change access to that category too.
    let mut edited = sent.clone();
    edited["supplied_fields"] = json!({ "resting_heart_rate_setting_bpm": 50 });
    edited["source_reported_summaries"] =
        json!([{ "standard_value": 10500, "standard_unit": "m", "summary_type": "distance" }]);
    let refused = keep_unread_parts(&access, workout_type, &edited, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(
        refused,
        "this app may not change training_performance, so it cannot change supplied_fields.resting_heart_rate_setting_bpm"
    );
    let mut removed = sent.clone();
    removed.as_object_mut().unwrap().remove("supplied_fields");
    assert!(keep_unread_parts(&access, workout_type, &removed, &existing, NOW, &lookup).is_err(), "removed too");
    let access = app(vec![
        change(Category::CompletedWorkouts, DetailLevel::Summary),
        change(Category::TrainingPerformance, DetailLevel::Summary),
    ]);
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

/// Adding, changing, and removing a part that has its own category each need
/// change access to that category; sending a part back unchanged never does.
#[test]
fn an_apps_change_needs_change_access_to_each_part_it_adds_changes_or_removes() {
    let profile_type = crate::model::RecordType::AthleteProfile;
    let basics = change(Category::ProfileBasics, DetailLevel::Summary);
    let reader = app(vec![basics.clone(), read(Category::Nutrition, DetailLevel::Summary)]);
    let changer = app(vec![basics, change(Category::Nutrition, DetailLevel::Summary)]);
    let mut stored = profile();
    stored["data"]["nutrition"].as_object_mut().unwrap().remove("diets");
    let existing = stored["data"].clone();
    let lookup = MemoryLookup::new([stored.clone()]);
    let shown = Filter::new(&reader, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    assert_eq!(
        keep_unread_parts(&reader, profile_type, &shown, &existing, NOW, &lookup).unwrap(),
        existing,
        "sent back unchanged, every part stays"
    );

    let mut added = shown.clone();
    added["nutrition"]["diets"] = json!(["vegan"]);
    let mut changed = shown.clone();
    changed["nutrition"]["foods_avoided"] = json!(["olives"]);
    let mut removed = shown.clone();
    removed["nutrition"].as_object_mut().unwrap().remove("foods_avoided");
    for (sent, part) in [(&added, "diets"), (&changed, "foods_avoided"), (&removed, "foods_avoided")] {
        let refused = keep_unread_parts(&reader, profile_type, sent, &existing, NOW, &lookup).unwrap_err();
        assert_eq!(refused, format!("this app may not change nutrition, so it cannot change nutrition.{part}"));
        let kept = keep_unread_parts(&changer, profile_type, sent, &existing, NOW, &lookup).unwrap();
        assert_eq!(kept["nutrition"].get(part), sent["nutrition"].get(part), "{part}");
        assert_eq!(kept["nutrition"]["food_allergies"], existing["nutrition"]["food_allergies"], "{part}");
    }
}

fn sleep() -> Value {
    record(
        "01930000-0000-7000-8000-000000000091",
        "sleep_session",
        json!({
            "source_id": "01930000-0000-7000-8000-0000000000aa",
            "received_at": "2026-11-20T09:00:00.000Z",
            "received_at_basis": "import_time",
            "start_at": "2026-11-19T22:00:00.000Z",
            "end_at": "2026-11-20T06:00:00.000Z",
            "input_start_timestamp": timestamp(None),
            "input_end_timestamp": timestamp(None),
            "source_reported_summaries": [
                { "standard_value": 25200, "standard_unit": "s", "summary_type": "asleep_seconds" },
                { "standard_value": 48.0, "standard_unit": "bpm", "summary_type": "lowest_heart_rate" },
                { "standard_value": 3, "standard_unit": "x", "summary_type": "MARKER-UNKNOWN-SUMMARY" }
            ]
        }),
    )
}

/// A summary named into its own category, such as a night's lowest heart rate,
/// needs change access to that category to be added, changed, or removed.
#[test]
fn an_apps_change_to_a_summary_needs_change_access_to_its_category() {
    let sleep_type = crate::model::RecordType::SleepSession;
    let reader =
        app(vec![change(Category::DailySleep, DetailLevel::Summary), read(Category::DailyHeart, DetailLevel::Summary)]);
    let changer = app(vec![
        change(Category::DailySleep, DetailLevel::Summary),
        change(Category::DailyHeart, DetailLevel::Summary),
    ]);
    let stored = sleep();
    let existing = stored["data"].clone();
    let lookup = MemoryLookup::new([stored.clone()]);
    let shown = Filter::new(&reader, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    assert_eq!(shown["source_reported_summaries"].as_array().unwrap().len(), 2);
    assert_eq!(keep_unread_parts(&reader, sleep_type, &shown, &existing, NOW, &lookup).unwrap(), existing);
    // An app's JSON writes 48.0 as 48. That is the same value, so it is no change.
    let mut written = shown.clone();
    written["source_reported_summaries"][1]["standard_value"] = json!(48);
    written["end_at"] = json!("2026-11-20T06:30:00.000Z");
    let kept = keep_unread_parts(&reader, sleep_type, &written, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["end_at"], "2026-11-20T06:30:00.000Z");
    assert!(crate::json::semantic_eq(&kept["source_reported_summaries"], &existing["source_reported_summaries"]));

    // A summary that stays with the sleep changes with daily_sleep alone.
    let mut asleep = shown.clone();
    asleep["source_reported_summaries"][0]["standard_value"] = json!(25500);
    let kept = keep_unread_parts(&reader, sleep_type, &asleep, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["source_reported_summaries"][0]["standard_value"], 25500);
    assert_eq!(kept["source_reported_summaries"][1], existing["source_reported_summaries"][1]);
    assert_eq!(kept["source_reported_summaries"][2], existing["source_reported_summaries"][2], "the hidden one stays");

    let mut changed = shown.clone();
    changed["source_reported_summaries"][1]["standard_value"] = json!(46);
    let mut removed = shown.clone();
    removed["source_reported_summaries"].as_array_mut().unwrap().remove(1);
    let mut added = shown.clone();
    added["source_reported_summaries"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "standard_value": 55, "standard_unit": "bpm", "summary_type": "average_heart_rate" }));
    for (sent, name) in
        [(&changed, "lowest_heart_rate"), (&removed, "lowest_heart_rate"), (&added, "average_heart_rate")]
    {
        let refused = keep_unread_parts(&reader, sleep_type, sent, &existing, NOW, &lookup).unwrap_err();
        assert_eq!(
            refused,
            format!(
                "this app may not change daily_heart, so it cannot change the {name} summary in source_reported_summaries"
            )
        );
        let kept = keep_unread_parts(&changer, sleep_type, sent, &existing, NOW, &lookup).unwrap();
        let summaries = kept["source_reported_summaries"].as_array().unwrap();
        assert!(summaries.iter().any(|summary| summary["summary_type"] == "MARKER-UNKNOWN-SUMMARY"), "{name}");
    }
}

/// A new value the read filter would cut is refused: here a named time zone
/// the app may not see without `location`. Numbers sent as `2` and stored as
/// `2.0` are the same value.
#[test]
fn an_apps_change_cannot_save_a_part_the_app_could_not_read_back() {
    let meal_type = crate::model::RecordType::NutritionEntry;
    let access = app(vec![change(Category::Nutrition, DetailLevel::Summary)]);
    let meal = record(
        "01930000-0000-7000-8000-000000000092",
        "nutrition_entry",
        json!({
            "reported_at": "2026-11-20T12:00:00.000Z",
            "input_reported_at": timestamp(None),
            "reported_via": "text",
            "athlete_description": "MARKER-MEAL two eggs at the cafe by work",
            "reported_items": [{ "food_description": "eggs", "amount": 2.0, "amount_unit": "count" }]
        }),
    );
    let existing = meal["data"].clone();
    let lookup = MemoryLookup::new([meal.clone()]);
    let mut shown = Filter::new(&access, NOW, &lookup).record(&meal).unwrap()["data"].clone();
    assert!(shown.get("athlete_description").is_none(), "the description is free text");
    shown["reported_items"][0]["amount"] = json!(2);
    let kept = keep_unread_parts(&access, meal_type, &shown, &existing, NOW, &lookup).unwrap();
    assert!(crate::json::semantic_eq(&kept["reported_items"], &existing["reported_items"]), "{kept}");
    assert_eq!(kept["athlete_description"], existing["athlete_description"]);

    let mut amount = shown.clone();
    amount["reported_items"][0]["amount"] = json!(3);
    let kept = keep_unread_parts(&access, meal_type, &amount, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["reported_items"][0]["amount"], 3);
    assert_eq!(kept["athlete_description"], existing["athlete_description"], "the hidden description stays");

    let mut zone = amount.clone();
    zone["input_reported_at"] = timestamp(Some("Europe/Paris"));
    let refused = keep_unread_parts(&access, meal_type, &zone, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(refused, "this app cannot read every part of the new input_reported_at, so it cannot save it");
    // Reading location is not enough to write a time zone name: that needs
    // change access to location.
    let reads_location =
        app(vec![change(Category::Nutrition, DetailLevel::Summary), read(Category::Location, DetailLevel::Summary)]);
    let refused = keep_unread_parts(&reads_location, meal_type, &zone, &existing, NOW, &lookup).unwrap_err();
    assert_eq!(
        refused,
        "this app may not change location, so it cannot change the time zone name in input_reported_at"
    );
    let changes_location =
        app(vec![change(Category::Nutrition, DetailLevel::Summary), change(Category::Location, DetailLevel::Summary)]);
    let kept = keep_unread_parts(&changes_location, meal_type, &zone, &existing, NOW, &lookup).unwrap();
    assert_eq!(kept["input_reported_at"]["source_time_zone"], "Europe/Paris");
}

/// A change that moves a record into another category, here a heart-rate
/// recording taken out of its workout, needs change access to both.
#[test]
fn a_change_that_moves_a_record_to_another_category_needs_both() {
    const WORKOUT: &str = "01930000-0000-7000-8000-000000000001";
    let recording_type = crate::model::RecordType::DeviceRecording;
    let access = app(vec![
        read(Category::CompletedWorkouts, DetailLevel::Summary),
        change(Category::WorkoutStreams, DetailLevel::Detail),
        read(Category::ContinuousHeart, DetailLevel::Detail),
    ]);
    let stored = recording("01930000-0000-7000-8000-000000000093", "heart_rate", Some(WORKOUT));
    let existing = stored["data"].clone();
    let lookup = MemoryLookup::new([workout(), stored.clone()]);
    let mut sent = Filter::new(&access, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    sent.as_object_mut().unwrap().remove("workout_session_id");
    let kept = keep_unread_parts(&access, recording_type, &sent, &existing, NOW, &lookup).unwrap();
    let refused =
        check_write(&access, AccessOperation::Change, recording_type, &kept, Some(&existing), NOW).unwrap_err();
    assert_eq!(refused, "this permission does not let you change continuous_heart records");
}

fn workout_with_laps(laps: Value) -> Value {
    let mut stored = workout();
    stored["data"]["segments"] = laps;
    stored
}

fn lap(label: &str, times: Option<(u64, u64)>, distance: u64, hidden: Option<u64>) -> Value {
    let mut summaries = vec![json!({ "standard_value": distance, "standard_unit": "m", "summary_type": "distance" })];
    if let Some(hidden) = hidden {
        summaries
            .push(json!({ "standard_value": hidden, "standard_unit": "x", "summary_type": "MARKER-UNKNOWN-SUMMARY" }));
    }
    let mut lap = json!({ "label": label, "source_reported_summaries": summaries });
    if let Some((start, end)) = times {
        lap["start_offset_ms"] = json!(start);
        lap["end_offset_ms"] = json!(end);
    }
    lap
}

/// The hidden summary of each lap, by the lap's label.
fn hidden_by_label(kept: &Value) -> Vec<(String, Option<Value>)> {
    kept["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|lap| {
            let hidden = lap["source_reported_summaries"]
                .as_array()
                .unwrap()
                .iter()
                .find(|summary| summary["summary_type"] == "MARKER-UNKNOWN-SUMMARY")
                .map(|summary| summary["standard_value"].clone());
            (lap["label"].as_str().unwrap().to_string(), hidden)
        })
        .collect()
}

/// Laps the app moves keep their own hidden summaries: each sent lap is matched
/// to one stored lap by its start and end times, or by its label.
#[test]
fn an_apps_change_keeps_each_laps_hidden_summaries_with_that_lap() {
    let access = app(vec![change(Category::CompletedWorkouts, DetailLevel::Summary)]);
    let workout_type = crate::model::RecordType::WorkoutSession;
    let shown_of = |stored: &Value| {
        let lookup = MemoryLookup::new([stored.clone()]);
        Filter::new(&access, NOW, &lookup).record(stored).unwrap()["data"].clone()
    };
    let merge = |stored: &Value, sent: &Value| {
        let lookup = MemoryLookup::new([stored.clone()]);
        keep_unread_parts(&access, workout_type, sent, &stored["data"], NOW, &lookup)
    };

    // Swapped laps with times keep their own readings.
    let timed = workout_with_laps(json!([
        lap("lap 1", Some((0, 600000)), 5000, Some(7)),
        lap("lap 2", Some((600000, 1200000)), 5000, Some(9))
    ]));
    let mut swapped = shown_of(&timed);
    swapped["segments"].as_array_mut().unwrap().swap(0, 1);
    let kept = merge(&timed, &swapped).unwrap();
    assert_eq!(
        hidden_by_label(&kept),
        vec![("lap 2".to_string(), Some(json!(9))), ("lap 1".to_string(), Some(json!(7)))]
    );

    // Swapped laps whose times were all removed, or all shifted, are matched by
    // their labels, because each label is unique.
    let mut untimed = shown_of(&timed);
    untimed["segments"].as_array_mut().unwrap().swap(0, 1);
    let mut shifted = untimed.clone();
    for lap in untimed["segments"].as_array_mut().unwrap() {
        let lap = lap.as_object_mut().unwrap();
        lap.remove("start_offset_ms");
        lap.remove("end_offset_ms");
    }
    for lap in shifted["segments"].as_array_mut().unwrap() {
        for key in ["start_offset_ms", "end_offset_ms"] {
            lap[key] = json!(lap[key].as_u64().unwrap() + 30000);
        }
    }
    for sent in [&untimed, &shifted] {
        let kept = merge(&timed, sent).unwrap();
        assert_eq!(
            hidden_by_label(&kept),
            vec![("lap 2".to_string(), Some(json!(9))), ("lap 1".to_string(), Some(json!(7)))],
            "{sent}"
        );
    }

    // A lap with neither its times nor its label, now where another lap's
    // label is, cannot be placed.
    let mut lost = untimed.clone();
    lost["segments"][1]["label"] = json!("cool-down");
    let refused = merge(&timed, &lost).unwrap_err();
    assert_eq!(
        refused,
        "this app cannot read every summary in segments, and segments[0] now has the times or label of another lap, so its hidden summaries cannot be placed"
    );
    // Two laps with the same label and no times cannot be told apart.
    let mut twins = untimed.clone();
    twins["segments"][0]["label"] = json!("lap 1");
    let refused = merge(&timed, &twins).unwrap_err();
    assert_eq!(
        refused,
        "this app cannot read every summary in segments, and segments[0] has the same times or label as another lap, so it cannot be moved or changed"
    );

    // Laps re-timed in place keep their readings, even when their labels repeat.
    let repeated = workout_with_laps(json!([
        lap("Lap", Some((0, 600000)), 5000, Some(7)),
        lap("Lap", Some((600000, 1200000)), 5000, Some(9))
    ]));
    let mut retimed = shown_of(&repeated);
    retimed["segments"][0]["end_offset_ms"] = json!(610000);
    retimed["segments"][1]["start_offset_ms"] = json!(610000);
    let kept = merge(&repeated, &retimed).unwrap();
    assert_eq!(hidden_by_label(&kept), vec![("Lap".to_string(), Some(json!(7))), ("Lap".to_string(), Some(json!(9)))]);
    assert_eq!(kept["segments"][0]["end_offset_ms"], 610000);

    // Swapped laps without times are matched by their labels.
    let labelled = workout_with_laps(json!([lap("lap 1", None, 5000, Some(7)), lap("lap 2", None, 4000, None)]));
    let mut swapped = shown_of(&labelled);
    swapped["segments"].as_array_mut().unwrap().swap(0, 1);
    let kept = merge(&labelled, &swapped).unwrap();
    assert_eq!(hidden_by_label(&kept), vec![("lap 2".to_string(), None), ("lap 1".to_string(), Some(json!(7)))]);

    // Editing one visible summary in place still works.
    let mut edited = shown_of(&timed);
    edited["segments"][0]["source_reported_summaries"][0]["standard_value"] = json!(5100);
    let kept = merge(&timed, &edited).unwrap();
    assert_eq!(kept["segments"][0]["source_reported_summaries"][0]["standard_value"], 5100);
    assert_eq!(hidden_by_label(&kept)[0], ("lap 1".to_string(), Some(json!(7))));

    // A lap renamed in place, and moved onto another lap's label, cannot be placed.
    let mut renamed = shown_of(&labelled);
    renamed["segments"][0]["label"] = json!("lap 2");
    renamed["segments"][1]["label"] = json!("cool-down");
    let refused = merge(&labelled, &renamed).unwrap_err();
    assert_eq!(
        refused,
        "this app cannot read every summary in segments, and segments[0] now has the times or label of another lap, so its hidden summaries cannot be placed"
    );

    // Laps with the same label and no times cannot be told apart, so a lap with
    // a hidden summary must come back as it was shown, where it was.
    let alike = workout_with_laps(json!([lap("interval", None, 400, Some(1)), lap("interval", None, 800, Some(2))]));
    let mut reordered = shown_of(&alike);
    reordered["segments"].as_array_mut().unwrap().swap(0, 1);
    let mut relabelled = shown_of(&alike);
    relabelled["segments"][0]["label"] = json!("interval A");
    for sent in [&reordered, &relabelled] {
        let refused = merge(&alike, sent).unwrap_err();
        assert_eq!(
            refused,
            "this app cannot read every summary in segments, and segments[0] has the same times or label as another lap, so it cannot be moved or changed"
        );
    }
    let mut other = shown_of(&alike);
    other["activity_type"] = json!("Rowing");
    let kept = merge(&alike, &other).unwrap();
    assert_eq!(kept["segments"], alike["data"]["segments"], "sent back as shown, the laps stay");

    // Laps with nothing hidden stay freely editable.
    let open = workout_with_laps(json!([lap("lap 1", None, 5000, None), lap("lap 2", None, 4000, None)]));
    let mut more = shown_of(&open);
    more["segments"].as_array_mut().unwrap().push(lap("lap 3", None, 3000, None));
    more["segments"].as_array_mut().unwrap().swap(0, 2);
    let kept = merge(&open, &more).unwrap();
    assert_eq!(kept["segments"], more["segments"]);
}

fn add(category: Category, detail: DetailLevel) -> CategoryPermission {
    let mut permission = read(category, detail);
    permission.operations = vec![AccessOperation::Read, AccessOperation::Add];
    permission
}

/// An app's add needs add access to the category of every part it holds, not
/// only the record's main category. Its own words are free text it may write.
#[test]
fn an_apps_add_needs_add_access_to_each_part_it_holds() {
    let workout_type = crate::model::RecordType::WorkoutSession;
    let workouts = app(vec![add(Category::CompletedWorkouts, DetailLevel::Summary)]);
    let plain = json!({
        "source_id": "01930000-0000-7000-8000-0000000000aa",
        "received_at": "2026-11-20T09:00:00.000Z",
        "received_at_basis": "import_time",
        "start_at": "2026-11-20T06:00:00.000Z",
        "end_at": "2026-11-20T07:00:00.000Z",
        "input_start_timestamp": timestamp(None),
        "input_end_timestamp": timestamp(None),
        "activity_type": "Running",
        "name": "Morning run",
        "source_reported_summaries": [{ "standard_value": 10000, "standard_unit": "m", "summary_type": "distance" }],
        "segments": [{ "label": "lap 1", "source_reported_summaries": [] }],
        "sport": "running",
        "machine": "none"
    });
    assert!(check_write(&workouts, AccessOperation::Add, workout_type, &plain, None, NOW).is_ok());
    let with = |field: &str, value: Value| {
        let mut data = plain.clone();
        data[field] = value;
        data
    };
    let route = with(
        "route",
        json!([{ "recorded_at": "2026-11-20T06:00:00.000Z", "latitude_deg": 51.5007, "longitude_deg": -0.1246 }]),
    );
    let samples = with("heart_rate_samples", json!([{ "offset_ms": 0, "bpm": 140 }]));
    let maximum = with("maximum_heart_rate_bpm", json!(190));
    let supplied = with("supplied_fields", json!({ "WorkoutRoute": "51.5007,-0.1246" }));
    let zone = with("input_start_timestamp", timestamp(Some("Europe/London")));
    let refusals = [
        (&route, "this app may not add location, so it cannot add route"),
        (&samples, "this app may not add workout_streams, so it cannot add heart_rate_samples"),
        (&maximum, "this app may not add training_performance, so it cannot add maximum_heart_rate_bpm"),
        (&supplied, "this app may not add location, so it cannot add supplied_fields.WorkoutRoute"),
        (&zone, "this app may not add location, so it cannot add the time zone name in input_start_timestamp"),
    ];
    for (data, message) in refusals {
        assert_eq!(check_write(&workouts, AccessOperation::Add, workout_type, data, None, NOW).unwrap_err(), message);
    }
    let unnamed = with("supplied_fields", json!({ "home_gym_gps": "51.5007,-0.1246" }));
    assert_eq!(
        check_write(&workouts, AccessOperation::Add, workout_type, &unnamed, None, NOW).unwrap_err(),
        "supplied_fields.home_gym_gps is a name Athletic Standard has not classified, so an app cannot add it"
    );
    let mut lap_summary = plain.clone();
    lap_summary["segments"][0]["source_reported_summaries"] =
        json!([{ "standard_value": 1, "standard_unit": "x", "summary_type": "MARKER-UNKNOWN-SUMMARY" }]);
    assert_eq!(
        check_write(&workouts, AccessOperation::Add, workout_type, &lap_summary, None, NOW).unwrap_err(),
        "the MARKER-UNKNOWN-SUMMARY summary in segments[0].source_reported_summaries is a name Athletic Standard has not classified, so an app cannot add it"
    );

    // With those categories, each is added.
    let everything = app(vec![
        add(Category::CompletedWorkouts, DetailLevel::Summary),
        add(Category::Location, DetailLevel::Detail),
        add(Category::WorkoutStreams, DetailLevel::Detail),
        add(Category::TrainingPerformance, DetailLevel::Summary),
    ]);
    for data in [&route, &samples, &maximum, &supplied, &zone] {
        assert!(check_write(&everything, AccessOperation::Add, workout_type, data, None, NOW).is_ok(), "{data}");
    }

    // A service is unchanged: it adds what its provider sent in its categories.
    let service = AccessDescription {
        recipient_kind: RecipientKind::Service,
        permissions: vec![add(Category::CompletedWorkouts, DetailLevel::Summary)],
        ends_at: None,
        full: None,
        author_id: None,
    };
    assert!(check_write(&service, AccessOperation::Add, workout_type, &route, None, NOW).is_ok());
}

/// A lap with a hidden summary that its times and its label no longer name
/// cannot be placed when another lap lost its own too: the change is refused
/// with the reason, never placed by position.
#[test]
fn laps_that_lost_their_times_and_labels_together_are_refused() {
    let access = app(vec![change(Category::CompletedWorkouts, DetailLevel::Summary)]);
    let workout_type = crate::model::RecordType::WorkoutSession;
    let shown_of = |stored: &Value| {
        let lookup = MemoryLookup::new([stored.clone()]);
        Filter::new(&access, NOW, &lookup).record(stored).unwrap()["data"].clone()
    };
    let merge = |stored: &Value, sent: &Value| {
        let lookup = MemoryLookup::new([stored.clone()]);
        keep_unread_parts(&access, workout_type, sent, &stored["data"], NOW, &lookup)
    };
    let lost = "this app cannot read every summary in segments, and more than one lap has neither the times nor the label it was known by, so the hidden summaries of segments[0] cannot be placed. Change the times or the label of one lap at a time";

    // Laps with the same label, every time shifted by 30 seconds, then swapped
    // or left in place: nothing tells them apart.
    let repeated = workout_with_laps(json!([
        lap("Lap", Some((0, 600000)), 5000, Some(7)),
        lap("Lap", Some((600000, 1200000)), 4000, Some(9))
    ]));
    let mut shifted = shown_of(&repeated);
    for lap in shifted["segments"].as_array_mut().unwrap() {
        for key in ["start_offset_ms", "end_offset_ms"] {
            lap[key] = json!(lap[key].as_u64().unwrap() + 30000);
        }
    }
    let mut swapped = shifted.clone();
    swapped["segments"].as_array_mut().unwrap().swap(0, 1);
    for sent in [&shifted, &swapped] {
        assert_eq!(merge(&repeated, sent).unwrap_err(), lost, "{sent}");
    }

    // Laps without times, each renamed, then swapped.
    let labelled = workout_with_laps(json!([lap("lap 1", None, 5000, Some(7)), lap("lap 2", None, 4000, Some(9))]));
    let mut renamed = shown_of(&labelled);
    renamed["segments"][0]["label"] = json!("warm-up");
    renamed["segments"][1]["label"] = json!("cool-down");
    renamed["segments"].as_array_mut().unwrap().swap(0, 1);
    assert_eq!(merge(&labelled, &renamed).unwrap_err(), lost);

    // One lap at a time still works: a lap keeps its start or its end, or it
    // is the only lap left.
    let mut boundary = shown_of(&repeated);
    boundary["segments"][0]["end_offset_ms"] = json!(610000);
    boundary["segments"][1]["start_offset_ms"] = json!(610000);
    boundary["segments"].as_array_mut().unwrap().swap(0, 1);
    let kept = merge(&repeated, &boundary).unwrap();
    let distance = |lap: &Value| lap["source_reported_summaries"][0]["standard_value"].clone();
    let hidden = hidden_by_label(&kept);
    assert_eq!((distance(&kept["segments"][0]), hidden[0].1.clone()), (json!(4000), Some(json!(9))));
    assert_eq!((distance(&kept["segments"][1]), hidden[1].1.clone()), (json!(5000), Some(json!(7))));
    let mut one = shown_of(&labelled);
    one["segments"][1]["label"] = json!("cool-down");
    let kept = merge(&labelled, &one).unwrap();
    assert_eq!(
        hidden_by_label(&kept),
        vec![("lap 1".to_string(), Some(json!(7))), ("cool-down".to_string(), Some(json!(9)))]
    );
}

/// An app's add needs the detail level each part is at, not only the category:
/// a route is location at the detail level, a time zone name at the summary
/// level.
#[test]
fn an_apps_add_needs_the_level_of_each_part() {
    let workout_type = crate::model::RecordType::WorkoutSession;
    let summary_location = app(vec![
        add(Category::CompletedWorkouts, DetailLevel::Summary),
        add(Category::Location, DetailLevel::Summary),
    ]);
    let mut workout = workout()["data"].clone();
    for field in ["supplied_fields", "heart_rate_samples", "source_reported_summaries"] {
        workout.as_object_mut().unwrap().remove(field);
    }
    let mut zone_only = workout.clone();
    zone_only.as_object_mut().unwrap().remove("route");
    assert!(check_write(&summary_location, AccessOperation::Add, workout_type, &zone_only, None, NOW).is_ok());
    assert_eq!(
        check_write(&summary_location, AccessOperation::Add, workout_type, &workout, None, NOW).unwrap_err(),
        "this app may add location only at the summary level, so it cannot add route"
    );
    let detail_location =
        app(vec![add(Category::CompletedWorkouts, DetailLevel::Summary), add(Category::Location, DetailLevel::Detail)]);
    assert!(check_write(&detail_location, AccessOperation::Add, workout_type, &workout, None, NOW).is_ok());

    // The record's own category needs its level too: a position recording is
    // location at the detail level.
    let position = recording("01930000-0000-7000-8000-000000000094", "position", None)["data"].clone();
    let recording_type = crate::model::RecordType::DeviceRecording;
    let only_summary = app(vec![add(Category::Location, DetailLevel::Summary)]);
    assert_eq!(
        check_write(&only_summary, AccessOperation::Add, recording_type, &position, None, NOW).unwrap_err(),
        "this permission does not let you add location records at the detail level"
    );
    let detail = app(vec![add(Category::Location, DetailLevel::Detail)]);
    assert!(check_write(&detail, AccessOperation::Add, recording_type, &position, None, NOW).is_ok());
}

fn delete(category: Category, detail: DetailLevel) -> CategoryPermission {
    let mut permission = read(category, detail);
    permission.operations = vec![AccessOperation::Read, AccessOperation::Delete];
    permission
}

/// A deletion takes every part of the record with it, so an app needs to read
/// each part that has its own category and to delete in that category. Free
/// text and links go with the record.
#[test]
fn an_apps_delete_needs_each_part_it_takes() {
    let workout_type = crate::model::RecordType::WorkoutSession;
    let workouts = app(vec![delete(Category::CompletedWorkouts, DetailLevel::Summary)]);
    let mut plain = workout()["data"].clone();
    for field in ["supplied_fields", "heart_rate_samples", "route", "source_reported_summaries"] {
        plain.as_object_mut().unwrap().remove(field);
    }
    plain["input_start_timestamp"] = timestamp(None);
    let delete_of = |access: &AccessDescription, data: &Value| {
        check_write(access, AccessOperation::Delete, workout_type, data, Some(data), NOW)
    };
    assert!(delete_of(&workouts, &plain).is_ok(), "the name and description are free text, which goes with it");

    let with = |field: &str, value: Value| {
        let mut data = plain.clone();
        data[field] = value;
        data
    };
    let route = with(
        "route",
        json!([{ "recorded_at": "2026-11-20T06:00:00.000Z", "latitude_deg": 51.5007, "longitude_deg": -0.1246 }]),
    );
    let zone = with("input_start_timestamp", timestamp(Some("Europe/London")));
    let unnamed = with("supplied_fields", json!({ "home_gym_gps": "51.5007,-0.1246" }));
    let samples = with("heart_rate_samples", json!([{ "offset_ms": 0, "bpm": 140 }]));
    assert_eq!(
        delete_of(&workouts, &samples).unwrap_err(),
        "this app cannot read heart_rate_samples, so it cannot delete this record"
    );
    // A stored workout keeps no route, which a write moves into a recording of
    // its own (D350), but an older revision or package can hold one.
    assert_eq!(
        delete_of(&workouts, &route).unwrap_err(),
        "this app cannot read route, so it cannot delete this record"
    );
    assert_eq!(
        delete_of(&workouts, &zone).unwrap_err(),
        "this app cannot read the time zone name in input_start_timestamp, so it cannot delete this record"
    );
    assert_eq!(
        delete_of(&workouts, &unnamed).unwrap_err(),
        "this app cannot read supplied_fields.home_gym_gps, so it cannot delete this record"
    );

    // Reading location is not enough: the app needs to delete in it, at the
    // level of the part.
    let reads_location = app(vec![
        delete(Category::CompletedWorkouts, DetailLevel::Summary),
        read(Category::Location, DetailLevel::Detail),
    ]);
    assert_eq!(
        delete_of(&reads_location, &route).unwrap_err(),
        "this app may not delete location, so it cannot delete a record that holds route"
    );
    let mut summary_location = delete(Category::Location, DetailLevel::Summary);
    summary_location.operations.push(AccessOperation::Add);
    let summary_only = app(vec![delete(Category::CompletedWorkouts, DetailLevel::Summary), summary_location]);
    assert_eq!(
        delete_of(&summary_only, &route).unwrap_err(),
        "this app cannot read route, so it cannot delete this record"
    );
    assert!(delete_of(&summary_only, &zone).is_ok());
    let location = app(vec![
        delete(Category::CompletedWorkouts, DetailLevel::Summary),
        delete(Category::Location, DetailLevel::Detail),
    ]);
    assert!(delete_of(&location, &route).is_ok());
    assert!(delete_of(&location, &zone).is_ok());

    // A link goes with the record; the linked record stays.
    let report_type = crate::model::RecordType::AthleteReport;
    let soreness = report(
        "01930000-0000-7000-8000-0000000000ca",
        "soreness",
        json!({ "rating": 3, "workout_session_id": "01930000-0000-7000-8000-000000000001" }),
    )["data"]
        .clone();
    let feedback = app(vec![delete(Category::SessionFeedback, DetailLevel::Summary)]);
    assert!(check_write(&feedback, AccessOperation::Delete, report_type, &soreness, Some(&soreness), NOW).is_ok());

    // A coach, a service, and full access are unchanged.
    assert!(delete_of(&AccessDescription::full(), &route).is_ok());
    let service = AccessDescription {
        recipient_kind: RecipientKind::Service,
        permissions: vec![delete(Category::CompletedWorkouts, DetailLevel::Summary)],
        ends_at: None,
        full: None,
        author_id: None,
    };
    assert!(delete_of(&service, &route).is_ok());
}

/// An app's add links only to records the app can see: a link field, and a
/// `{record_id, revision}` reference anywhere in the data. A hidden record
/// and a missing one get the same answer.
#[test]
fn an_apps_add_links_only_to_records_it_can_see() {
    const WORKOUT: &str = "01930000-0000-7000-8000-000000000001";
    const PHOTO: &str = "01930000-0000-7000-8000-0000000000c1";
    const MISSING: &str = "01930000-0000-7000-8000-0000000000cf";
    let report_type = crate::model::RecordType::AthleteReport;
    let feedback = app(vec![add(Category::SessionFeedback, DetailLevel::Summary)]);
    let lookup = MemoryLookup::new([workout(), attachment(PHOTO, false)]);
    let soreness = |extra: Value| report("01930000-0000-7000-8000-0000000000cb", "soreness", extra)["data"].clone();
    let linked = |access: &AccessDescription, data: &Value| check_added_links(access, report_type, data, NOW, &lookup);
    assert!(linked(&feedback, &soreness(json!({ "rating": 3 }))).is_ok());
    for id in [WORKOUT, MISSING] {
        assert_eq!(
            linked(&feedback, &soreness(json!({ "rating": 3, "workout_session_id": id }))).unwrap_err(),
            "this app cannot see the record named in workout_session_id, so it cannot link to it"
        );
    }
    assert_eq!(
        linked(&feedback, &soreness(json!({ "rating": 3, "attachment_ids": [PHOTO] }))).unwrap_err(),
        "this app cannot see the record named in attachment_ids, so it cannot link to it"
    );
    let sees = app(vec![
        add(Category::SessionFeedback, DetailLevel::Summary),
        read(Category::CompletedWorkouts, DetailLevel::Summary),
        read(Category::AttachmentsAndFiles, DetailLevel::Summary),
    ]);
    let both = soreness(json!({ "rating": 3, "workout_session_id": WORKOUT, "attachment_ids": [PHOTO] }));
    assert!(linked(&sees, &both).is_ok());

    // A reference to an exact revision, here a goal's evidence.
    let goal_type = crate::model::RecordType::Goal;
    let goal = json!({
        "authorship": authorship(json!({ "author_type": "athlete" }), json!([{ "record_id": WORKOUT, "revision": 1 }])),
        "title": "Run 10 km"
    });
    let goals = app(vec![add(Category::GoalsAndEvents, DetailLevel::Detail)]);
    assert_eq!(
        check_added_links(&goals, goal_type, &goal, NOW, &lookup).unwrap_err(),
        "this app cannot see the record named in authorship, so it cannot link to it"
    );
    let goals_and_workouts = app(vec![
        add(Category::GoalsAndEvents, DetailLevel::Detail),
        read(Category::CompletedWorkouts, DetailLevel::Summary),
    ]);
    assert!(check_added_links(&goals_and_workouts, goal_type, &goal, NOW, &lookup).is_ok());

    // Full access and a coach are not checked here.
    assert!(linked(&AccessDescription::full(), &both).is_ok());
    assert!(linked(&coach(vec![]), &both).is_ok());
}

/// A permission whose data window holds only the days from `start` to `end`.
fn windowed(mut permission: CategoryPermission, start: Option<&str>, end: Option<&str>) -> CategoryPermission {
    permission.window_start = start.map(str::to_string);
    permission.window_end = end.map(str::to_string);
    permission
}

/// A plain workout that starts at `start`, with a route when `route` is true.
fn dated_workout(start: &str, route: bool) -> Value {
    let end = start.replace("T06:00", "T07:00");
    let mut data = json!({
        "source_id": "01930000-0000-7000-8000-0000000000aa",
        "received_at": end,
        "received_at_basis": "import_time",
        "start_at": start,
        "end_at": end,
        "input_start_timestamp": timestamp(None),
        "input_end_timestamp": timestamp(None),
        "activity_type": "Running",
        "source_reported_summaries": [],
        "sport": "running",
        "machine": "none"
    });
    if route {
        data["route"] = json!([{ "recorded_at": start, "latitude_deg": 51.5007, "longitude_deg": -0.1246 }]);
    }
    data
}

/// An app adds a record only on a day its data window holds, so it can read the
/// record back. Each part in a category of its own needs that category's
/// window too. A record with no day of its own, such as a source, is in every
/// window, and an attachment's day is the day it is added.
#[test]
fn an_apps_add_stays_in_its_data_window() {
    let workout_type = crate::model::RecordType::WorkoutSession;
    let workout = dated_workout("2026-11-20T06:00:00.000Z", false);
    let added = |access: &AccessDescription, data: &Value| {
        check_write(access, AccessOperation::Add, workout_type, data, None, NOW)
    };
    let workouts = |start: Option<&str>, end: Option<&str>| {
        app(vec![windowed(add(Category::CompletedWorkouts, DetailLevel::Summary), start, end)])
    };
    assert!(added(&workouts(Some("2026-11-01"), Some("2026-11-30")), &workout).is_ok());
    assert!(
        added(&workouts(Some("2026-11-20"), Some("2026-11-20")), &workout).is_ok(),
        "the first and last days count"
    );
    assert_eq!(
        added(&workouts(Some("2026-11-21"), None), &workout).unwrap_err(),
        "this app may add completed_workouts only for days from 2026-11-21 on, so it cannot add this workout_session on 2026-11-20"
    );
    assert_eq!(
        added(&workouts(None, Some("2026-11-19")), &workout).unwrap_err(),
        "this app may add completed_workouts only for days up to 2026-11-19, so it cannot add this workout_session on 2026-11-20"
    );
    assert_eq!(
        added(&workouts(Some("2026-10-01"), Some("2026-10-31")), &workout).unwrap_err(),
        "this app may add completed_workouts only for days from 2026-10-01 to 2026-10-31, so it cannot add this workout_session on 2026-11-20"
    );

    // A route is location, so it needs location's window.
    let routed = dated_workout("2026-11-20T06:00:00.000Z", true);
    let late_location = app(vec![
        add(Category::CompletedWorkouts, DetailLevel::Summary),
        windowed(add(Category::Location, DetailLevel::Detail), Some("2026-11-21"), None),
    ]);
    assert_eq!(
        added(&late_location, &routed).unwrap_err(),
        "this app may add location only for days from 2026-11-21 on, so it cannot add route on 2026-11-20"
    );
    assert!(added(&late_location, &workout).is_ok(), "the same workout without a route is in the window");

    // An attachment is about the day it is added, which is today.
    let attachment_type = crate::model::RecordType::Attachment;
    let photo = attachment("01930000-0000-7000-8000-0000000000c2", false)["data"].clone();
    let files =
        |end: &str| app(vec![windowed(add(Category::AttachmentsAndFiles, DetailLevel::Summary), None, Some(end))]);
    assert!(check_write(&files("2026-11-30"), AccessOperation::Add, attachment_type, &photo, None, NOW).is_ok());
    assert_eq!(
        check_write(&files("2026-11-29"), AccessOperation::Add, attachment_type, &photo, None, NOW).unwrap_err(),
        "this app may add attachments_and_files only for days up to 2026-11-29, so it cannot add this attachment on 2026-11-30"
    );

    // A source has no day of its own.
    let source_type = crate::model::RecordType::Source;
    let source = json!({ "source_type": "wearable", "data_writer": "Invented Watch", "data_route": "invented_route" });
    let sources =
        app(vec![windowed(add(Category::DevicesAndConnections, DetailLevel::Summary), Some("2026-12-01"), None)]);
    assert!(check_write(&sources, AccessOperation::Add, source_type, &source, None, NOW).is_ok());

    // A coach and a service are unchanged, and so is full access.
    let service = AccessDescription {
        recipient_kind: RecipientKind::Service,
        permissions: vec![windowed(add(Category::CompletedWorkouts, DetailLevel::Summary), Some("2026-11-21"), None)],
        ends_at: None,
        full: None,
        author_id: None,
    };
    assert!(added(&service, &workout).is_ok());
    assert!(added(&AccessDescription::full(), &workout).is_ok());
}

/// An app's change keeps the record on a day its data window holds: a change
/// that moves it to another day needs that day in the window of the record's
/// category, and in the window of each part's category that the change
/// changes. A part sent back as it was shown moves with the record.
#[test]
fn an_apps_change_keeps_the_record_in_its_data_window() {
    let workout_type = crate::model::RecordType::WorkoutSession;
    let stored = record(
        "01930000-0000-7000-8000-000000000095",
        "workout_session",
        dated_workout("2026-11-20T06:00:00.000Z", true),
    );
    let existing = stored["data"].clone();
    let lookup = MemoryLookup::new([stored.clone()]);
    let saved = |access: &AccessDescription, sent: &Value| {
        let kept = keep_unread_parts(access, workout_type, sent, &existing, NOW, &lookup)?;
        check_write(access, AccessOperation::Change, workout_type, &kept, Some(&existing), NOW)
    };
    let moved = |data: &Value, start: &str| {
        let mut data = data.clone();
        data["start_at"] = json!(start);
        data["end_at"] = json!(start.replace("T06:00", "T07:00"));
        data
    };
    let workouts =
        app(vec![windowed(change(Category::CompletedWorkouts, DetailLevel::Summary), Some("2026-11-15"), None)]);
    let shown = Filter::new(&workouts, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    assert!(shown.get("route").is_none(), "{shown}");
    assert!(saved(&workouts, &moved(&shown, "2026-11-16T06:00:00.000Z")).is_ok(), "the new day is in the window");
    let mut renamed = shown.clone();
    renamed["activity_type"] = json!("Trail running");
    assert!(saved(&workouts, &renamed).is_ok(), "a change on the same day");
    assert_eq!(
        saved(&workouts, &moved(&shown, "2026-11-10T06:00:00.000Z")).unwrap_err(),
        "this app may change completed_workouts only for days from 2026-11-15 on, so it cannot move this workout_session to 2026-11-10"
    );

    // A route the change changes needs location's window on the new day.
    let with_location = app(vec![
        windowed(change(Category::CompletedWorkouts, DetailLevel::Summary), Some("2026-11-01"), None),
        windowed(change(Category::Location, DetailLevel::Detail), Some("2026-11-18"), None),
    ]);
    let shown = Filter::new(&with_location, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    assert!(shown.get("route").is_some(), "{shown}");
    let mut rerouted = moved(&shown, "2026-11-16T06:00:00.000Z");
    rerouted["route"][0]["latitude_deg"] = json!(51.6);
    assert_eq!(
        saved(&with_location, &rerouted).unwrap_err(),
        "this app may change location only for days from 2026-11-18 on, so it cannot change route on 2026-11-16"
    );
    // A route sent back as it was shown must still be one the app reads on the
    // new day, or the app could not read it back.
    assert_eq!(
        saved(&with_location, &moved(&shown, "2026-11-16T06:00:00.000Z")).unwrap_err(),
        "this app may read location only for days from 2026-11-18 on, so it cannot move route to 2026-11-16"
    );
    assert!(
        saved(&with_location, &moved(&shown, "2026-11-19T06:00:00.000Z")).is_ok(),
        "the route moves inside location's window"
    );
    let mut here = shown.clone();
    here["route"][0]["latitude_deg"] = json!(51.6);
    assert!(saved(&with_location, &here).is_ok(), "a new route on the same day");

    // A route hidden from the app on the old day stays hidden: a move that
    // would show it is refused, without naming the route.
    let early_location = app(vec![
        windowed(change(Category::CompletedWorkouts, DetailLevel::Summary), Some("2026-11-01"), None),
        windowed(change(Category::Location, DetailLevel::Detail), None, Some("2026-11-18")),
    ]);
    let shown = Filter::new(&early_location, NOW, &lookup).record(&stored).unwrap()["data"].clone();
    assert!(shown.get("route").is_none(), "{shown}");
    assert_eq!(
        saved(&early_location, &moved(&shown, "2026-11-16T06:00:00.000Z")).unwrap_err(),
        "this app cannot see all of this workout_session, so it cannot move it to 2026-11-16"
    );
    assert!(saved(&early_location, &moved(&shown, "2026-11-19T06:00:00.000Z")).is_ok(), "the route stays hidden");

    // Full access, a coach, and a service are unchanged.
    let far = moved(&existing, "2026-01-01T06:00:00.000Z");
    assert!(check_write(&AccessDescription::full(), AccessOperation::Change, workout_type, &far, Some(&existing), NOW)
        .is_ok());
}

/// A saved calculation is shown under its inputs' categories, on its own day
/// (D341). So an app adds one, or moves one, only on a day the window of each
/// input's category holds, or it could not read the calculation back. A
/// change on the same day is unchanged, whatever training load's window.
#[test]
fn a_saved_calculation_stays_in_its_inputs_windows() {
    let calculation_type = crate::model::RecordType::CalculationResult;
    let workout_id = "01930000-0000-7000-8000-000000000096";
    let workout = record(workout_id, "workout_session", dated_workout("2026-11-20T06:00:00.000Z", false));
    let calculation = |period_end: &str| {
        json!({
            "authorship": authorship(
                json!({ "author_type": "tool", "tool": "ath", "tool_version": "3.3.0", "calculation_version": "load-v1" }),
                json!([{ "record_id": workout_id, "revision": 1 }])
            ),
            "calculation": "training-load",
            "method": "training_load_v1",
            "parameters": [],
            "period_end": period_end,
            "results": [{ "name": "load", "value": 42, "unit": "au" }]
        })
    };
    let lookup = MemoryLookup::new([workout.clone()]);
    let added = |access: &AccessDescription, data: &Value| {
        check_write(access, AccessOperation::Add, calculation_type, data, None, NOW)?;
        check_added_links(access, calculation_type, data, NOW, &lookup)
    };
    // The app reads workouts up to 2026-11-25, and adds training load on any day.
    let short_workouts = app(vec![
        add(Category::TrainingLoad, DetailLevel::Summary),
        windowed(read(Category::CompletedWorkouts, DetailLevel::Summary), None, Some("2026-11-25")),
    ]);
    assert!(added(&short_workouts, &calculation("2026-11-25")).is_ok());
    assert_eq!(
        added(&short_workouts, &calculation("2026-11-28")).unwrap_err(),
        "this app may read completed_workouts only for days up to 2026-11-25, so it cannot add this calculation_result on 2026-11-28"
    );
    // Training load's own window still limits the days the app adds it.
    let short_load = app(vec![
        windowed(add(Category::TrainingLoad, DetailLevel::Summary), None, Some("2026-11-25")),
        read(Category::CompletedWorkouts, DetailLevel::Summary),
    ]);
    assert_eq!(
        added(&short_load, &calculation("2026-11-28")).unwrap_err(),
        "this app may add training_load only for days up to 2026-11-25, so it cannot add this calculation_result on 2026-11-28"
    );

    let stored = record("01930000-0000-7000-8000-000000000097", "calculation_result", calculation("2026-11-28"));
    let existing = stored["data"].clone();
    let lookup = MemoryLookup::new([workout, stored.clone()]);
    let saved = |access: &AccessDescription, sent: &Value| {
        let kept = keep_unread_parts(access, calculation_type, sent, &existing, NOW, &lookup)?;
        check_write(access, AccessOperation::Change, calculation_type, &kept, Some(&existing), NOW)
    };

    // The app sees this calculation through its input, so a change on the
    // same day is saved, though training load's window ends earlier.
    let short_load = app(vec![
        windowed(change(Category::TrainingLoad, DetailLevel::Summary), None, Some("2026-11-25")),
        read(Category::CompletedWorkouts, DetailLevel::Summary),
    ]);
    let shown = Filter::new(&short_load, NOW, &lookup).record(&stored).expect("shown under its input's category");
    let mut corrected = shown["data"].clone();
    corrected["results"][0]["value"] = json!(43);
    assert!(saved(&short_load, &corrected).is_ok(), "a change on the same day");

    // A move needs the new day in the window of each input's category.
    let short_workouts = app(vec![
        change(Category::TrainingLoad, DetailLevel::Summary),
        windowed(read(Category::CompletedWorkouts, DetailLevel::Summary), None, Some("2026-11-28")),
    ]);
    let shown = Filter::new(&short_workouts, NOW, &lookup).record(&stored).expect("shown on its day")["data"].clone();
    let mut later = shown.clone();
    later["period_end"] = json!("2026-11-29");
    assert_eq!(
        saved(&short_workouts, &later).unwrap_err(),
        "this app may read completed_workouts only for days up to 2026-11-28, so it cannot move this calculation_result to 2026-11-29"
    );
    let mut earlier = shown;
    earlier["period_end"] = json!("2026-11-27");
    assert!(saved(&short_workouts, &earlier).is_ok(), "the new day is in the input's window");

    // A change on the same day that adds an input needs that input's
    // category on the calculation's day too.
    let hrv_id = "01930000-0000-7000-8000-000000000098";
    let lookup = MemoryLookup::new([
        record(workout_id, "workout_session", dated_workout("2026-11-20T06:00:00.000Z", false)),
        point(hrv_id, "hrv_rmssd"),
        stored.clone(),
    ]);
    let short_heart = app(vec![
        change(Category::TrainingLoad, DetailLevel::Summary),
        read(Category::CompletedWorkouts, DetailLevel::Summary),
        windowed(read(Category::DailyHeart, DetailLevel::Summary), None, Some("2026-11-25")),
    ]);
    let filter = Filter::new(&short_heart, NOW, &lookup);
    assert!(filter.sees(hrv_id), "the app sees the heart rate variability from 2026-11-20");
    let mut more = filter.record(&stored).expect("shown on its day")["data"].clone();
    more["authorship"]["evidence"].as_array_mut().unwrap().push(json!({ "record_id": hrv_id, "revision": 1 }));
    assert_eq!(
        keep_unread_parts(&short_heart, calculation_type, &more, &existing, NOW, &lookup).unwrap_err(),
        "this app may read daily_heart only for days up to 2026-11-25, so it cannot save this calculation_result on 2026-11-28"
    );
}
