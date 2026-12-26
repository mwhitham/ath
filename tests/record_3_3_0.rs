//! The 3.3.0 additions: the athlete profile's equipment, training schedule,
//! and food needs (D371), the `nutrition_target` record (D372), the package
//! version check (D370), and their typed rows. Every value is invented.

// The maintenance helpers own this program's temporary folders.
mod maintenance_support;

use athleticstandard::json;
use athleticstandard::model::{registry, RecordActor, RecordData, RecordType};
use athleticstandard::store::check::check_database;
use athleticstandard::store::{Changes, CreateOptions, NewRecord, Store};
use maintenance_support::{inspect, temporary_dir};
use serde_json::{json, Value};

const PROFILE_ID: &str = "01890f3e-e7d3-7cc0-88c8-0000000000f1";
const TARGET_ID: &str = "01890f3e-e7d3-7cc0-88c8-0000000000f2";
const AT: &str = "2026-11-20T12:00:00.000Z";

fn issues(shape: &str, data: Value) -> Vec<String> {
    let value = json::parse(&data.to_string()).unwrap();
    registry::shape(shape)
        .unwrap_or_else(|| panic!("no shape {shape}"))
        .issues(&value)
        .iter()
        .map(|issue| issue.message.clone())
        .collect()
}

fn profile() -> Value {
    json!({
        "display_units": "metric",
        "equipment": [
            { "name": "barbell and plates", "detail": "plates to 140 kg", "place": "gym" },
            { "name": "dumbbells", "detail": "pairs from 5 to 25 kg", "place": "home" },
            { "name": "dumbbells", "place": "gym" },
            { "name": "jump rope" }
        ],
        "training_schedule": {
            "days_per_week": 4,
            "session_duration_s": 3600,
            "preferred_days": ["monday", "wednesday", "friday", "saturday"],
            "note": "Mornings before work"
        },
        "nutrition": {
            "diets": ["vegetarian"],
            "food_allergies": ["peanuts"],
            "food_intolerances": ["lactose"],
            "foods_avoided": ["peanuts", "mushrooms"]
        }
    })
}

fn authorship(author: Value) -> Value {
    json!({ "author": author, "authored_at": AT, "evidence": [], "content_version": 1, "status": "active" })
}

fn target(author: Value) -> Value {
    json!({
        "authorship": authorship(author),
        "nutrient_name": "energy",
        "amount": 2400,
        "unit": "kcal",
        "effective_date": "2026-11-20",
        "note": "For the build block."
    })
}

fn coach() -> Value {
    json!({ "author_type": "coach", "coach": "Example Coach", "coach_id": "6f1c2e4a-3b5d-4c7e-9f80-1a2b3c4d5e6f" })
}

#[test]
fn the_profile_accepts_equipment_a_schedule_and_food_needs() {
    assert_eq!(issues("AthleteProfileData", profile()), Vec::<String>::new());
    // Each part is optional on its own.
    assert_eq!(issues("AthleteProfileData", json!({ "equipment": [{ "name": "kettlebell" }] })), Vec::<String>::new());
    assert_eq!(
        issues("AthleteProfileData", json!({ "training_schedule": { "days_per_week": 7 } })),
        Vec::<String>::new()
    );
    assert_eq!(issues("AthleteProfileData", json!({ "nutrition": { "diets": ["vegan"] } })), Vec::<String>::new());
}

#[test]
fn the_profile_refuses_empty_repeated_or_out_of_range_parts() {
    let check = |data: Value| issues("AthleteProfileData", data);
    assert_eq!(check(json!({ "equipment": [] })), ["equipment needs at least one item when present"]);
    assert_eq!(
        check(
            json!({ "equipment": [{ "name": "kettlebell", "place": "home" }, { "name": "kettlebell", "place": "home" }] })
        ),
        ["equipment names kettlebell at home twice"]
    );
    assert_eq!(
        check(json!({ "equipment": [{ "name": "kettlebell" }, { "name": "kettlebell" }] })),
        ["equipment names kettlebell twice"]
    );
    assert_eq!(check(json!({ "equipment": [{ "name": "kettlebell", "place": "hotel" }] })).len(), 1);
    assert_eq!(check(json!({ "equipment": [{ "name": "" }] })).len(), 1);
    assert_eq!(check(json!({ "equipment": [{ "name": "kettlebell", "address": "somewhere" }] })).len(), 1);

    assert_eq!(
        check(json!({ "training_schedule": {} })),
        ["training_schedule needs at least one of days_per_week, session_duration_s, preferred_days, or note"]
    );
    for days in [0, 8] {
        assert_eq!(check(json!({ "training_schedule": { "days_per_week": days } })).len(), 1, "{days}");
    }
    assert_eq!(check(json!({ "training_schedule": { "days_per_week": 3.5 } })).len(), 1);
    assert_eq!(check(json!({ "training_schedule": { "session_duration_s": 0 } })).len(), 1);
    assert_eq!(
        check(json!({ "training_schedule": { "preferred_days": ["monday", "monday"] } })),
        ["preferred_days names monday twice"]
    );
    assert_eq!(
        check(json!({ "training_schedule": { "preferred_days": [] } })),
        ["preferred_days needs at least one item when present"]
    );
    assert_eq!(check(json!({ "training_schedule": { "preferred_days": ["someday"] } })).len(), 1);

    assert_eq!(
        check(json!({ "nutrition": {} })),
        ["nutrition needs at least one of diets, food_allergies, food_intolerances, or foods_avoided"]
    );
    assert_eq!(check(json!({ "nutrition": { "diets": [] } })), ["diets needs at least one item when present"]);
    assert_eq!(
        check(json!({ "nutrition": { "food_allergies": ["peanuts", "peanuts"] } })),
        ["food_allergies names peanuts twice"]
    );
    assert_eq!(check(json!({ "nutrition": { "foods_avoided": [""] } })).len(), 1);
    // Daily targets are their own record, not part of the profile (D372).
    assert_eq!(check(json!({ "nutrition": { "daily_targets": [] } })).len(), 1);
}

#[test]
fn a_nutrition_target_is_set_by_the_athlete_or_a_coach() {
    let check = |data: Value| issues("NutritionTargetData", data);
    assert_eq!(check(target(json!({ "author_type": "athlete" }))), Vec::<String>::new());
    assert_eq!(check(target(coach())), Vec::<String>::new());
    let agent = json!({ "author_type": "agent", "agent": "planner", "model": "example-model" });
    assert_eq!(check(target(agent)), ["A nutrition target is set by the athlete or a coach, not by an agent"]);
    let tool = json!({ "author_type": "tool", "tool": "ath", "tool_version": "3.3.0", "calculation_version": "x-v1" });
    assert_eq!(check(target(tool)), ["A nutrition target is set by the athlete or a coach, not by a tool"]);

    let mut zero = target(coach());
    zero["amount"] = json!(0);
    assert_eq!(check(zero).len(), 1);
    let mut no_unit = target(coach());
    no_unit["unit"] = json!("");
    assert_eq!(check(no_unit).len(), 1);
    let mut bad_date = target(coach());
    bad_date["effective_date"] = json!("2026-11-31");
    assert_eq!(check(bad_date).len(), 1);
    assert!(RecordType::NutritionTarget.coach_may_write());
}

fn package_at(version: &str, record_type: &str, data: Value) -> Value {
    json!({
        "athleticstandard_version": version,
        "database_id": "01890f3e-e7d3-7cc0-88c8-000000000001",
        "database_revision": 1,
        "records": [{ "record_id": PROFILE_ID, "created_at": AT, "current_revision": 1, "is_deleted": false,
                      "record_type": record_type, "data": data }],
        "record_revisions": [{ "record_id": PROFILE_ID, "revision": 1, "previous_revision": null,
                               "became_known_at": AT, "became_known_at_basis": "local_write",
                               "changed_by": { "author_type": "athlete" }, "record_type": record_type, "data": data }],
        "record_deletions": [],
        "record_erasure_markers": [],
        "record_import_keys": [],
        "measurement_series_files": []
    })
}

#[test]
fn a_package_before_3_3_0_cannot_hold_the_new_data() {
    let check = |package: Value| issues("AthleticStandardPackage", package);
    assert_eq!(check(package_at("3.3.0", "athlete_profile", profile())), Vec::<String>::new());
    let older = check(package_at("3.2.0", "athlete_profile", profile()));
    assert_eq!(older.len(), 6, "{older:?}");
    for field in ["equipment", "training_schedule", "nutrition"] {
        let message = format!("{field} needs Athletic Standard 3.3.0 or later; this package declares 3.2.0");
        assert_eq!(older.iter().filter(|issue| **issue == message).count(), 2, "{older:?}");
    }
    assert_eq!(
        check(package_at("3.2.0", "athlete_profile", json!({ "display_units": "metric" }))),
        Vec::<String>::new()
    );

    let athlete_target = target(json!({ "author_type": "athlete" }));
    assert_eq!(check(package_at("3.3.0", "nutrition_target", athlete_target.clone())), Vec::<String>::new());
    let older = check(package_at("3.2.0", "nutrition_target", athlete_target));
    assert_eq!(
        older,
        [
            "A nutrition_target record needs Athletic Standard 3.3.0 or later; this package declares 3.2.0",
            "A nutrition_target record needs Athletic Standard 3.3.0 or later; this package declares 3.2.0"
        ]
    );
}

fn record(record_type: RecordType, record_id: &str, data: Value) -> NewRecord {
    NewRecord {
        record_id: Some(record_id.to_string()),
        created_at: Some(AT.to_string()),
        ..NewRecord::new(
            RecordData::decode(record_type, &json::parse(&data.to_string()).unwrap()).unwrap(),
            RecordActor::Athlete,
        )
    }
}

#[test]
fn the_new_data_is_stored_with_its_typed_row_and_checks_clean() {
    let directory = temporary_dir("ath-3-3-0-");
    let path = directory.join("athlete.ath.sqlite");
    let mut store = Store::create(&path, CreateOptions::default()).unwrap();
    store
        .apply(Changes {
            creates: vec![
                record(RecordType::AthleteProfile, PROFILE_ID, profile()),
                record(RecordType::NutritionTarget, TARGET_ID, target(json!({ "author_type": "athlete" }))),
            ],
            ..Changes::default()
        })
        .unwrap();
    let report = check_database(&store).unwrap();
    assert!(report.valid && report.issues.is_empty(), "{:?}", report.issues);

    let saved = store.get_record(PROFILE_ID).unwrap().unwrap();
    let RecordData::AthleteProfile(data) = &saved.data else { panic!("a profile") };
    assert_eq!(data.equipment.as_ref().map(Vec::len), Some(4));
    assert_eq!(data.training_schedule.as_ref().and_then(|schedule| schedule.days_per_week), Some(4));
    assert_eq!(
        data.nutrition.as_ref().and_then(|nutrition| nutrition.food_allergies.clone()),
        Some(vec!["peanuts".to_string()])
    );
    // The stored JSON keeps every part in published order.
    assert_eq!(saved.data.to_json(), json::to_string(&json::parse(&profile().to_string()).unwrap()));
    store.close().unwrap();

    let connection = inspect(&path);
    let row: (String, f64, String, String, String) = connection
        .query_row(
            "SELECT nutrient_name, amount, unit, effective_date, author_type FROM nutrition_targets WHERE record_id = ?1",
            [TARGET_ID],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .unwrap();
    assert_eq!(row, ("energy".into(), 2400.0, "kcal".into(), "2026-11-20".into(), "athlete".into()));
    let listed: i64 = connection
        .query_row("SELECT count(*) FROM record_types WHERE record_type = 'nutrition_target'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(listed, 1);
    drop(connection);
    std::fs::remove_dir_all(directory).unwrap();
}
