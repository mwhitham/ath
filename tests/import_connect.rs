//! The live-connection readers on invented pages (D356, D357, D360; #53, #73).
//!
//! Each provider's pages become records from a `connector` source, received
//! by the connector, with the provider's meaning kept. A page read twice is
//! matched, not stored twice. Every value is invented.

mod connect_support;
mod import_support;

use athleticstandard::import::{self, ImportOptions};
use athleticstandard::json::Value;
use athleticstandard::model::*;
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::Store;
use athleticstandard_connect::Page;
use connect_support::page;
use import_support::{new_store, TempDir};

const RECEIVED_AT: &str = "2026-08-12T09:00:00.000Z";

fn options() -> ImportOptions {
    ImportOptions { received_at: Some(RECEIVED_AT.into()) }
}

/// Preview and write one page. Returns the written report.
fn pull(store: &mut Store, page: Page) -> Value {
    let preview = import::preview_page(store, page, &options()).unwrap();
    assert!(preview.conflicts.is_empty(), "{:?}", preview.conflicts);
    preview.apply(store).unwrap();
    preview.report_value(true).unwrap()
}

fn values(store: &Store, record_type: RecordType) -> Vec<Value> {
    store
        .list_records(&ListOptions { record_type: Some(record_type), include_deleted: false, limit: 10_000 })
        .unwrap()
        .into_iter()
        .map(|record| record.data.to_value())
        .collect()
}

fn summary(store: &Store, name: &str) -> Vec<Value> {
    values(store, RecordType::ProviderSummary).into_iter().filter(|data| data["summary_type"] == name).collect()
}

fn score(store: &Store, metric: &str) -> Vec<Value> {
    values(store, RecordType::ProviderScore).into_iter().filter(|data| data["metric"] == metric).collect()
}

fn points(store: &Store, quantity: &str) -> Vec<Value> {
    values(store, RecordType::PointMeasurement).into_iter().filter(|data| data["quantity"] == quantity).collect()
}

fn left_out(report: &Value) -> Vec<String> {
    report["left_out"].as_array().unwrap().iter().map(|line| line.as_str().unwrap().to_string()).collect()
}

/// Every measured record names a connector source, was received by the
/// connector, and keeps the provider's meaning, unless the athlete typed it.
fn assert_connector_records(store: &Store, data_route: &str) {
    let sources: std::collections::BTreeMap<String, Value> = store
        .list_records(&ListOptions { record_type: Some(RecordType::Source), include_deleted: false, limit: 100 })
        .unwrap()
        .into_iter()
        .map(|record| (record.record_id.clone(), record.data.to_value()))
        .collect();
    for record_type in [
        RecordType::ProviderSummary,
        RecordType::ProviderScore,
        RecordType::PointMeasurement,
        RecordType::SleepSession,
        RecordType::WorkoutSession,
        RecordType::DeviceRecording,
        RecordType::MeasurementSample,
    ] {
        for data in values(store, record_type) {
            let source = &sources[data["source_id"].as_str().unwrap()];
            if source["source_type"] == "manual" {
                assert_eq!(data["field_basis"]["value"], "entered_by_hand", "{record_type}");
                continue;
            }
            assert_eq!(source["source_type"], "connector", "{record_type}");
            assert_eq!(source["data_route"], data_route, "{record_type}");
            assert_eq!(data["received_at_basis"], "connector_received_time", "{record_type}: {data}");
            assert_eq!(data["field_basis"]["value"], "provider", "{record_type}");
        }
    }
}

/// Every page read a second time is matched.
fn assert_repeat_matches(store: &mut Store, provider: &str, kinds: &[&str]) {
    for kind in kinds {
        let preview = import::preview_page(store, page(provider, kind), &options()).unwrap();
        assert_eq!(preview.new_record_count(), 0, "{provider} {kind}: a repeat made new records");
        assert_eq!(preview.changed_record_count(), 0, "{provider} {kind}: a repeat changed records");
    }
}

#[test]
fn garmin_pages_become_summaries_sleep_naps_body_battery_hrv_and_workouts() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    for kind in ["daily", "sleep", "stress", "hrv", "activities"] {
        pull(&mut store, page("garmin", kind));
    }
    assert_connector_records(&store, "garmin_api");

    // Daily totals, placed at the start of Garmin's day; -1 is not a value.
    let steps = summary(&store, "steps");
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0]["recorded_at"], "2026-08-09T06:00:00.000Z");
    assert_eq!(steps[0]["value"]["standard_value"], 9120.0);
    assert_eq!(summary(&store, "average_stress_level").len(), 1);
    let intensity = &summary(&store, "vigorous_intensity_seconds")[0];
    assert_eq!(
        (intensity["value"]["standard_value"].as_f64(), intensity["value"]["input_unit"].as_str()),
        (Some(1860.0), Some("min"))
    );

    // The night and its nap. A stage Garmin left out is absent.
    let sleeps = values(&store, RecordType::SleepSession);
    assert_eq!(sleeps.len(), 3);
    let night = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "1786240800000").unwrap();
    assert_eq!(night["start_at"], "2026-08-09T02:00:00.000Z");
    assert_eq!(night["stage_minutes"]["deep"], 90.0);
    let nap = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "nap-2026-08-09T20:10:00.000Z").unwrap();
    assert_eq!(nap["supplied_fields"]["nap"], true);
    let bare = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "1786327200000").unwrap();
    assert!(bare.get("stage_minutes").is_none(), "an unreported stage is absent, not 0");
    assert_eq!(score(&store, "sleep_score")[0]["value"]["standard_value"], 81.0);

    // The day's highest Body Battery value, from its readings.
    assert_eq!(summary(&store, "body_battery_highest")[0]["value"]["standard_value"], 92.0);
    assert_eq!(summary(&store, "body_battery_lowest")[0]["value"]["standard_value"], 67.0);

    // Garmin's overnight HRV stays under its own name: no hrv_rmssd or hrv_sdnn.
    assert_eq!(summary(&store, "last_night_hrv_average")[0]["value"]["standard_value"], 49.0);
    assert!(points(&store, "hrv_rmssd").is_empty() && points(&store, "hrv_sdnn").is_empty());

    // Activities: sport, machine, and Garmin's label; the FIT file's readings.
    let workouts = values(&store, RecordType::WorkoutSession);
    let ride = workouts.iter().find(|workout| workout["provider_record_id"] == "70001").unwrap();
    assert_eq!((ride["sport"].as_str(), ride["machine"].as_str()), (Some("cycling"), Some("none")));
    assert_eq!(ride["activity_type"], "road_biking");
    assert_eq!(ride["name"], "Invented Lake Ride");
    assert_eq!(ride["original_file"]["entry"], "70001_ACTIVITY.fit");
    let treadmill = workouts.iter().find(|workout| workout["provider_record_id"] == "70002").unwrap();
    assert_eq!((treadmill["sport"].as_str(), treadmill["machine"].as_str()), (Some("running"), Some("treadmill")));
    assert_eq!(treadmill["start_at"], "2026-08-09T22:00:00.000Z", "a GMT time is read as UTC");
    let quantities: Vec<String> = values(&store, RecordType::DeviceRecording)
        .iter()
        .map(|recording| recording["quantity"].as_str().unwrap().to_string())
        .collect();
    for quantity in ["position", "heart_rate", "power", "cadence", "speed", "distance", "altitude"] {
        assert!(quantities.iter().any(|known| known == quantity), "no {quantity} recording: {quantities:?}");
    }
    // The device's zone settings arrive as intensity references (#53).
    let settings: Vec<(String, f64)> = values(&store, RecordType::IntensityReference)
        .iter()
        .map(|setting| (setting["quantity"].as_str().unwrap().to_string(), setting["value"].as_f64().unwrap()))
        .collect();
    assert!(settings.contains(&("threshold_power".into(), 250.0)), "{settings:?}");
    assert!(settings.contains(&("maximum_heart_rate".into(), 188.0)), "{settings:?}");

    assert_repeat_matches(&mut store, "garmin", &["daily", "sleep", "stress", "hrv", "activities"]);
}

/// The position recording a page's workout gets, compared with its golden
/// file in `tests/golden/connect/`. `ATH_WRITE_GOLDEN=1` writes the file.
fn assert_route_golden(provider: &str, kind: &str, golden: &str) {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    pull(&mut store, page(provider, kind));
    let position = store
        .list_records(&ListOptions {
            record_type: Some(RecordType::DeviceRecording),
            include_deleted: false,
            limit: 100,
        })
        .unwrap()
        .into_iter()
        .find(|record| record.data.to_value()["quantity"] == "position")
        .unwrap_or_else(|| panic!("{provider} {kind}: no position recording"));
    let readings = store.recording_readings(&position.record_id, None).unwrap();
    let points: Vec<Value> = readings
        .iter()
        .map(|reading| match reading.value {
            ReadingValue::Position(latitude, longitude) => serde_json::json!({
                "offset_ms": reading.offset_ms,
                "latitude": (latitude * 1e6).round() / 1e6,
                "longitude": (longitude * 1e6).round() / 1e6,
            }),
            ReadingValue::Number(_) => panic!("a position reading holds a number"),
        })
        .collect();
    let data = position.data.to_value();
    assert!(data["workout_session_id"].is_string(), "the route is linked to its workout");
    let found = serde_json::json!({
        "start_at": data["start_at"],
        "input_start_timestamp": data["input_start_timestamp"],
        "points": points,
    });
    let golden_path = connect_support::folder().join("../../../golden/connect").join(golden);
    if std::env::var("ATH_WRITE_GOLDEN").as_deref() == Ok("1") {
        std::fs::create_dir_all(golden_path.parent().unwrap()).unwrap();
        std::fs::write(&golden_path, format!("{}\n", athleticstandard::json::to_pretty(&found))).unwrap();
    }
    let expected: Value = serde_json::from_str(&std::fs::read_to_string(&golden_path).unwrap()).unwrap();
    assert_eq!(found, expected, "{golden}");
}

#[test]
fn a_garmin_route_matches_its_golden_file() {
    assert_route_golden("garmin", "activities", "garmin-route.json");
}

/// #73: a Polar exercise's route, requested with `route=true`, is a position
/// recording linked to the workout, at Polar's local time less its offset.
#[test]
fn a_polar_route_matches_its_golden_file() {
    assert_route_golden("polar", "exercises", "polar-route.json");
}

#[test]
fn polar_pages_keep_local_time_sleep_ids_rmssd_and_settings() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let mut reports = Vec::new();
    for kind in ["exercises", "sleep", "nightly_recharge", "activity", "cardio_load", "physical_info"] {
        reports.push(pull(&mut store, page("polar", kind)));
    }
    assert_connector_records(&store, "polar_accesslink");

    // Polar's local time with its offset subtracted.
    let workouts = values(&store, RecordType::WorkoutSession);
    let run = workouts.iter().find(|workout| workout["provider_record_id"] == "ex-invented-1").unwrap();
    assert_eq!(run["start_at"], "2026-08-09T06:00:00.000Z");
    assert_eq!(run["end_at"], "2026-08-09T06:00:10.000Z");
    assert_eq!(run["input_start_timestamp"]["utc_offset_text"], "+02:00");
    assert_eq!((run["sport"].as_str(), run["machine"].as_str()), (Some("running"), Some("unknown")));
    let spin = workouts.iter().find(|workout| workout["provider_record_id"] == "ex-invented-2").unwrap();
    assert_eq!(spin["machine"], "stationary_bike");

    // Per-second heart rate, speed, cadence, and power (#53). Speed is m/s.
    let recordings = values(&store, RecordType::DeviceRecording);
    let quantity = |name: &str| recordings.iter().find(|recording| recording["quantity"] == name).cloned();
    assert_eq!(quantity("heart_rate").unwrap()["reading_count"], 10);
    assert_eq!(quantity("speed").unwrap()["unit"], "m/s");
    assert_eq!(quantity("cadence").unwrap()["unit"], "steps/min");
    assert_eq!(quantity("power").unwrap()["reading_count"], 1, "empty samples are gaps, not zeros");
    assert!(left_out(&reports[0]).iter().any(|line| line.contains("sample type 11")));

    // Sleep keyed by its date, with sleep Polar could not stage counted as sleep.
    let sleeps = values(&store, RecordType::SleepSession);
    let night = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "sleep-2026-08-09").unwrap();
    assert_eq!(night["asleep_seconds"], 25200.0);
    assert_eq!(night["start_at"], "2026-08-08T21:10:00.000Z");
    let thin = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "sleep-2026-08-10").unwrap();
    assert!(thin["stage_minutes"].get("deep").is_none(), "an unreported stage is absent, not 0");
    assert_eq!(score(&store, "sleep_charge")[0]["value"]["standard_value"], 4.0);

    // Nightly Recharge HRV is RMSSD.
    assert_eq!(points(&store, "hrv_rmssd")[0]["value"]["standard_value"], 46.0);
    assert_eq!(points(&store, "respiratory_rate")[0]["value"]["standard_value"], 13.8);

    // Cardio load that Polar could not work out is left out.
    assert_eq!(summary(&store, "cardio_load").len(), 1);

    // Thresholds and maximum as device settings; the typed weight as manual.
    let settings: Vec<String> = values(&store, RecordType::IntensityReference)
        .iter()
        .map(|setting| {
            format!(
                "{} {} {}",
                setting["quantity"].as_str().unwrap(),
                setting["value"],
                setting["basis"].as_str().unwrap()
            )
        })
        .collect();
    assert!(settings.contains(&"maximum_heart_rate 191.0 device".to_string()), "{settings:?}");
    assert_eq!(settings.len(), 1, "{settings:?}");
    let physical = left_out(&reports[5]);
    assert!(physical.iter().any(|line| line.contains("threshold heart rate setting was not saved")), "{physical:?}");
    assert_eq!(points(&store, "body_weight")[0]["field_basis"]["value"], "entered_by_hand");
    assert_eq!(points(&store, "vo2_max")[0]["value"]["standard_value"], 54.0);

    assert_repeat_matches(
        &mut store,
        "polar",
        &["exercises", "sleep", "nightly_recharge", "activity", "cardio_load", "physical_info"],
    );
}

#[test]
fn whoop_pages_put_cycles_on_their_local_day_and_keep_rmssd() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let mut reports = Vec::new();
    for kind in ["cycles", "recovery", "sleep", "workouts", "body"] {
        reports.push(pull(&mut store, page("whoop", kind)));
    }
    assert_connector_records(&store, "whoop_api");

    // One scored, finished cycle; its day is the local day of its midpoint.
    let strain = score(&store, "strain");
    assert_eq!(strain.len(), 1);
    assert_eq!(strain[0]["value"]["standard_value"], 12.46);
    let period = &strain[0]["provider_reporting_periods"][0];
    assert_eq!(period["period_type"], "whoop_physiological_cycle");
    assert_eq!(period["provider_date"], "2026-08-09");
    assert!(left_out(&reports[0]).iter().any(|line| line.contains("still running")));
    assert!(left_out(&reports[0]).iter().any(|line| line.contains("not scored")));

    // Recovery: the same names as the WHOOP export, and HRV as RMSSD.
    assert_eq!(score(&store, "recovery")[0]["value"]["standard_value"], 66.0);
    assert_eq!(points(&store, "hrv_rmssd")[0]["value"]["standard_value"], 61.234);
    assert_eq!(points(&store, "skin_temperature").len(), 1);

    // Sleep stages; a pending nap keeps no stages and no scores.
    let sleeps = values(&store, RecordType::SleepSession);
    assert_eq!(sleeps.len(), 2);
    let night = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "sleep-invented-1").unwrap();
    assert_eq!(night["stage_minutes"]["deep"], 90.0);
    assert_eq!(night["interruptions"], 7);
    let nap = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "nap-invented-2").unwrap();
    assert!(nap.get("stage_minutes").is_none());
    assert_eq!(score(&store, "sleep_performance").len(), 1);

    // A workout in kilocalories, with WHOOP's kilojoules beside it.
    let spin = &values(&store, RecordType::WorkoutSession)[0];
    assert_eq!((spin["sport"].as_str(), spin["machine"].as_str()), (Some("cycling"), Some("stationary_bike")));
    let energy = spin["source_reported_summaries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|total| total["summary_type"] == "energy")
        .unwrap();
    assert_eq!((energy["standard_value"].as_f64(), energy["input_unit"].as_str()), (Some(478.0), Some("kJ")));
    assert_eq!(score(&store, "activity_strain")[0]["value"]["standard_value"], 11.2);

    // The maximum heart rate setting; height and weight are the athlete's.
    let settings = values(&store, RecordType::IntensityReference);
    assert_eq!(settings[0]["quantity"], "maximum_heart_rate");
    assert_eq!(settings[0]["value"], 193.0);
    assert_eq!(points(&store, "height")[0]["value"]["standard_value"], 180.0);
    assert_eq!(points(&store, "height")[0]["field_basis"]["value"], "entered_by_hand");

    assert_repeat_matches(&mut store, "whoop", &["cycles", "recovery", "sleep", "workouts", "body"]);
}

#[test]
fn withings_pages_name_rmssd_and_sdnn_and_keep_typed_measures_manual() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let mut reports = Vec::new();
    for kind in ["measures", "activity", "sleep", "sleep_hrv", "workouts"] {
        reports.push(pull(&mut store, page("withings", kind)));
    }
    assert_connector_records(&store, "withings_api");

    // value × 10^unit, and the time with Withings' zone offset.
    let weight = &points(&store, "body_weight")[0];
    assert_eq!(weight["value"]["standard_value"], 72.45);
    assert_eq!(weight["input_timestamp"]["utc_offset_text"], "+02:00");
    assert_eq!(points(&store, "blood_pressure_systolic")[0]["value"]["standard_value"], 118.0);
    assert!(left_out(&reports[0]).iter().any(|line| line.contains("measure type 76")));
    // A height the athlete typed in is under the manual source.
    assert_eq!(points(&store, "height")[0]["field_basis"]["value"], "entered_by_hand");

    // Daily activity from Withings' own devices only.
    assert_eq!(summary(&store, "steps").len(), 1);
    assert_eq!(summary(&store, "steps")[0]["recorded_at"], "2026-08-08T22:00:00.000Z");

    // Sleep: total time asleep falls back when stages are empty.
    let sleeps = values(&store, RecordType::SleepSession);
    let second = sleeps.iter().find(|sleep| sleep["provider_record_id"] == "7770002").unwrap();
    assert_eq!(second["asleep_seconds"], 24000.0);
    assert!(second.get("stage_minutes").is_none());
    assert_eq!(score(&store, "sleep_score")[0]["value"]["standard_value"], 83.0);

    // HRV as RMSSD and SDNN, never mixed; 0 is a missed reading.
    assert_eq!(points(&store, "hrv_rmssd").len(), 2);
    assert_eq!(points(&store, "hrv_sdnn").len(), 2);

    // Workouts; the "no activity" marker is not one.
    let workouts = values(&store, RecordType::WorkoutSession);
    assert_eq!(workouts.len(), 1);
    assert_eq!(workouts[0]["sport"], "cycling");

    assert_repeat_matches(&mut store, "withings", &["measures", "activity", "sleep", "sleep_hrv", "workouts"]);
}

#[test]
fn ultrahuman_pages_store_hrv_as_rmssd_and_keep_its_scores() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    let report = pull(&mut store, page("ultrahuman", "metrics"));
    assert_connector_records(&store, "ultrahuman_api");
    let sleeps = values(&store, RecordType::SleepSession);
    assert_eq!(sleeps[0]["provider_record_id"], "sleep-2026-08-09");
    assert_eq!(sleeps[0]["asleep_seconds"], 24300.0);
    assert_eq!(points(&store, "hrv_rmssd").len(), 1, "a 0 ms reading is left out");
    assert_eq!(points(&store, "temperature_deviation")[0]["value"]["standard_value"], -0.2);
    assert_eq!(score(&store, "recovery_index")[0]["value"]["standard_value"], 77.0);
    let samples = values(&store, RecordType::MeasurementSample);
    assert_eq!(samples.iter().filter(|sample| sample["quantity"] == "steps").count(), 1);
    assert_eq!(samples.iter().filter(|sample| sample["quantity"] == "heart_rate").count(), 2);
    assert!(left_out(&report).iter().any(|line| line.contains("glucose")));
    assert_repeat_matches(&mut store, "ultrahuman", &["metrics"]);
}

#[test]
fn google_pages_read_millimetres_and_name_each_hrv_statistic() {
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    for kind in ["daily_activity", "daily_heart", "hrv", "vitals", "body", "sleep", "exercise"] {
        pull(&mut store, page("google", kind));
    }
    assert_connector_records(&store, "google_health_api");

    // Distance arrives in millimetres.
    let distance = &summary(&store, "distance")[0];
    assert_eq!(
        (distance["value"]["standard_value"].as_f64(), distance["value"]["input_unit"].as_str()),
        (Some(7812.345), Some("mm"))
    );
    // The daily average and the sample field are RMSSD; SDNN of 0 is not measured.
    let rmssd = points(&store, "hrv_rmssd");
    assert_eq!(rmssd.len(), 3);
    assert_eq!(points(&store, "hrv_sdnn").len(), 1);
    assert_eq!(
        rmssd.iter().find(|point| point["value"]["standard_value"] == 36.5).unwrap()["input_timestamp"]
            ["utc_offset_text"],
        "-07:00"
    );
    // Weight in grams.
    assert_eq!(points(&store, "body_weight")[0]["value"]["standard_value"], 70.25);
    let workout = &values(&store, RecordType::WorkoutSession)[0];
    assert_eq!((workout["sport"].as_str(), workout["machine"].as_str()), (Some("running"), Some("unknown")));
    let sleep = &values(&store, RecordType::SleepSession)[0];
    assert_eq!(sleep["stage_minutes"]["deep"], 90.0);
    assert_repeat_matches(
        &mut store,
        "google",
        &["daily_activity", "daily_heart", "hrv", "vitals", "body", "sleep", "exercise"],
    );
}

#[test]
fn a_page_of_an_unknown_kind_is_refused() {
    let directory = TempDir::new();
    let store = new_store(directory.path());
    let mut wrong = page("polar", "sleep");
    wrong.kind = "cycles";
    let error = import::preview_page(&store, wrong, &options()).unwrap_err().to_string();
    assert_eq!(error, "Polar has no data kind cycles");
}
