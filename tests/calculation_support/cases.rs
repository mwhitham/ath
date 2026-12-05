//! Synthetic cases that exercise every filter the calculation readers apply
//! (D326, D333). `tests/calculate_readers.rs` runs each case through the
//! SQLite reader and a memory snapshot of the same records and compares the
//! complete results. The phone fixture exporter runs the same cases through
//! the phone bindings.
//!
//! Each case has short-form records (see the parent module) and requests:
//! `{"apply": <shipped skill>, "target": <id>}`, `{"apply_text": <skill text>,
//! "target": <id>}`, or `{"calculate": <short range request>}`.

use serde_json::{json, Value};

pub struct Case {
    pub name: &'static str,
    pub records: Vec<Value>,
    pub requests: Vec<Value>,
}

fn sample(id: &str, quantity: &str, at: &str, value: f64) -> Value {
    json!({ "id": id, "record_type": "measurement_sample", "quantity": quantity, "at": at, "value": value })
}

fn point(id: &str, quantity: &str, at: &str, value: f64) -> Value {
    json!({ "id": id, "record_type": "point_measurement", "quantity": quantity, "at": at, "value": value })
}

fn calculate(request: Value) -> Value {
    json!({ "calculate": request })
}

/// Every reader case.
pub fn all() -> Vec<Case> {
    vec![
        ties_deletions_and_sources(),
        clock_changes(),
        provider_periods(),
        session_summaries(),
        workouts(),
        one_record_lookups(),
        receipt_cap(),
        day_bounds(),
    ]
}

/// A calendar-day bound on a calculation without calendar grouping covers that
/// whole day, in the request's time zone or else the profile's (D335). Exact
/// instants stay as given.
fn day_bounds() -> Case {
    let summary = |extra: Value| {
        let mut request = json!({ "operation": "summary", "quantity": "hrv_rmssd" });
        request.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        calculate(request)
    };
    Case {
        name: "calendar-day bounds",
        records: vec![
            json!({ "id": "profile", "record_type": "athlete_profile", "default_time_zone": "America/Chicago" }),
            // 1 October 22:00 in Chicago.
            point("before", "hrv_rmssd", "2026-10-02T03:00:00.000Z", 40.0),
            point("first", "hrv_rmssd", "2026-10-02T06:00:00.000Z", 50.0),
            // 3 October 22:00 in Chicago.
            point("last", "hrv_rmssd", "2026-10-04T03:00:00.000Z", 60.0),
            point("after", "hrv_rmssd", "2026-10-04T06:00:00.000Z", 70.0),
        ],
        requests: vec![
            summary(json!({ "from": "2026-10-02", "to": "2026-10-03" })),
            summary(json!({ "from": "2026-10-02", "to": "2026-10-03", "time_zone": "UTC" })),
            summary(json!({ "to": "2026-10-03" })),
            summary(json!({ "from": "2026-10-02T06:00:00.000Z", "to": "2026-10-04T03:00:00.000Z" })),
            calculate(json!({ "operation": "baseline", "quantity": "hrv_rmssd", "from": "2026-10-02" })),
            calculate(json!({ "operation": "trend", "quantity": "hrv_rmssd", "to": "2026-10-03" })),
        ],
    }
}

/// Equal times, deleted records, a deleted source, a manual source, and a
/// corrected record.
fn ties_deletions_and_sources() -> Case {
    let mut records = vec![
        point("p1", "hrv_rmssd", "2026-10-01T06:00:00.000Z", 50.0),
        point("p2", "hrv_rmssd", "2026-10-01T06:00:00.000Z", 54.0),
        json!({ "id": "p3", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-02T06:00:00.000Z", "value": 60, "deleted": true }),
        json!({ "id": "p4", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-02T06:00:00.000Z", "value": 40, "source": "manual" }),
        json!({ "id": "p5", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-03T06:00:00.000Z", "value": 58, "source": "b" }),
        json!({ "id": "p6", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-04T06:00:00.000Z", "value": 62, "source": "b" }),
        json!({ "id": "p7", "record_type": "point_measurement", "quantity": "hrv_sdnn", "at": "2026-10-01T06:00:00.000Z", "value": 70 }),
        point("r1", "resting_heart_rate", "2026-10-01T06:00:00.000Z", 52.0),
        point("r2", "resting_heart_rate", "2026-10-02T06:00:00.000Z", 50.0),
        point("r3", "resting_heart_rate", "2026-10-03T06:00:00.000Z", 49.0),
        point("p8", "hrv_rmssd", "2026-10-02T07:00:00.000Z", 56.0),
        point("p9", "hrv_rmssd", "2026-10-03T07:00:00.000Z", 59.0),
        json!({ "correct": "p8", "data": { "value": { "standard_value": 57, "standard_unit": "ms", "input_value": 57, "input_unit": "ms" } } }),
        json!({ "delete": "source:b" }),
    ];
    records.push(json!({ "id": "profile", "record_type": "athlete_profile", "default_time_zone": "America/Chicago" }));
    let requests = vec![
        calculate(json!({ "operation": "summary", "quantity": "hrv_rmssd" })),
        calculate(json!({ "operation": "summary", "quantity": "hrv_sdnn" })),
        calculate(json!({ "operation": "summary", "quantity": "hrv_rmssd", "source": "a" })),
        calculate(
            json!({ "operation": "summary", "quantity": "hrv_rmssd", "from": "2026-10-01T06:00:00.000Z", "to": "2026-10-01T06:00:00.000Z" }),
        ),
        calculate(
            json!({ "operation": "summary", "quantity": "hrv_rmssd", "group": "day", "time_zone": "America/Chicago" }),
        ),
        calculate(json!({ "operation": "summary", "quantity": "hrv_rmssd", "group": "week" })),
        calculate(json!({ "operation": "baseline", "quantity": "hrv_rmssd" })),
        calculate(json!({ "operation": "trend", "quantity": "hrv_rmssd" })),
        calculate(
            json!({ "operation": "coverage", "quantity": "hrv_rmssd", "time_zone": "UTC", "from": "2026-09-30", "to": "2026-10-05" }),
        ),
        calculate(
            json!({ "operation": "compare-sources", "quantity": "hrv_rmssd", "source": "a", "compare_source": "b" }),
        ),
        calculate(
            json!({ "operation": "compare-sources", "quantity": "hrv_rmssd", "source": "a", "compare_source": "b", "time_zone": "UTC" }),
        ),
        calculate(
            json!({ "operation": "correlation", "quantity": "hrv_rmssd", "other_quantity": "resting_heart_rate", "time_zone": "UTC" }),
        ),
        calculate(json!({ "operation": "summary", "quantity": "hrv_rmssd", "source": "manual" })),
        calculate(json!({ "operation": "summary", "quantity": "body_weight" })),
        calculate(json!({ "operation": "summary", "quantity": "not_a_quantity" })),
        calculate(
            json!({ "operation": "summary", "quantity": "hrv_rmssd", "from": "2026-10-04", "to": "2026-10-01", "time_zone": "UTC", "group": "day" }),
        ),
        json!({ "apply": "hrv-change", "target": "p9" }),
        json!({ "apply": "hrv-change", "target": "p8" }),
        json!({ "apply": "hrv-change", "target": "p3" }),
    ];
    Case { name: "ties, deletions, and sources", records, requests }
}

/// Calendar days across both clock changes in Chicago, with and without a
/// saved profile timezone.
fn clock_changes() -> Case {
    let mut records = Vec::new();
    for (index, at) in [
        "2026-03-08T05:30:00.000Z",
        "2026-03-08T06:30:00.000Z",
        "2026-03-08T07:30:00.000Z",
        "2026-03-09T04:59:59.999Z",
        "2026-03-09T05:00:00.000Z",
        "2026-11-01T04:30:00.000Z",
        "2026-11-01T05:30:00.000Z",
        "2026-11-01T06:30:00.000Z",
        "2026-11-02T05:59:59.999Z",
        "2026-11-02T06:00:00.000Z",
    ]
    .iter()
    .enumerate()
    {
        records.push(sample(&format!("h{index}"), "heart_rate", at, 60.0 + index as f64));
    }
    let requests = vec![
        calculate(
            json!({ "operation": "summary", "quantity": "heart_rate", "group": "day", "time_zone": "America/Chicago" }),
        ),
        calculate(
            json!({ "operation": "summary", "quantity": "heart_rate", "group": "month", "time_zone": "America/Chicago" }),
        ),
        calculate(
            json!({ "operation": "coverage", "quantity": "heart_rate", "time_zone": "America/Chicago", "from": "2026-03-07", "to": "2026-03-10" }),
        ),
        calculate(
            json!({ "operation": "summary", "quantity": "heart_rate", "from": "2026-11-01", "to": "2026-11-01", "time_zone": "America/Chicago" }),
        ),
        // No timezone and no profile: the daily-mean summary is left out.
        calculate(json!({ "operation": "baseline", "quantity": "heart_rate" })),
        calculate(json!({ "operation": "coverage", "quantity": "heart_rate" })),
        calculate(json!({ "operation": "baseline", "quantity": "heart_rate", "time_zone": "+05:30" })),
        calculate(json!({ "operation": "baseline", "quantity": "heart_rate", "time_zone": "Not/AZone" })),
    ];
    Case { name: "clock changes", records, requests }
}

/// Provider scores and summaries with reporting periods: ties inside one
/// record, periods that start before local midnight, bounds, mixed units.
fn provider_periods() -> Case {
    let day = |date: &str| json!({ "period_type": "oura_sleep_day", "provider_date": date });
    let cycle = |start: &str, end: &str| json!({ "period_type": "whoop_physiological_cycle", "start_at": start, "end_at": end });
    let records = vec![
        json!({ "id": "s1", "record_type": "provider_score", "metric": "readiness", "value": 80, "unit": "score", "at": "2026-10-03T07:00:00.000Z", "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "s2", "record_type": "provider_score", "metric": "readiness", "value": 70, "unit": "score", "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "s3", "record_type": "provider_score", "metric": "readiness", "value": 90, "unit": "score", "at": "2026-10-04T07:00:00.000Z", "provider_reporting_periods": [day("2026-10-04"), day("2026-10-05")] }),
        json!({ "id": "s4", "record_type": "provider_score", "metric": "readiness", "value": 60, "unit": "score", "source": "b", "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "s5", "record_type": "provider_score", "metric": "readiness", "value": 65, "unit": "score", "source": "manual", "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "s6", "record_type": "provider_score", "metric": "strain", "value": 12, "unit": "strain", "provider_reporting_periods": [cycle("2026-10-03T03:30:00.000Z", "2026-10-04T03:00:00.000Z")] }),
        json!({ "id": "s7", "record_type": "provider_score", "metric": "strain", "value": 14, "unit": "strain", "provider_reporting_periods": [cycle("2026-10-04T04:30:00.000Z", "2026-10-05T03:30:00.000Z")] }),
        json!({ "id": "s8", "record_type": "provider_score", "metric": "mixed", "value": 1, "unit": "a", "at": "2026-10-03T07:00:00.000Z" }),
        json!({ "id": "s9", "record_type": "provider_score", "metric": "mixed", "value": 2, "unit": "b", "at": "2026-10-04T07:00:00.000Z" }),
        json!({ "id": "m1", "record_type": "provider_summary", "summary_type": "sleep_need", "value": 480, "unit": "min", "at": "2026-10-03T07:00:00.000Z", "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "m2", "record_type": "provider_summary", "summary_type": "sleep_need", "value": 450, "unit": "min", "deleted": true, "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "p1", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-03T06:00:00.000Z", "value": 48, "provider_reporting_periods": [day("2026-10-03")] }),
    ];
    let requests = vec![
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "readiness", "record_kind": "provider-score", "period_type": "oura_sleep_day" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "readiness", "record_kind": "provider-score", "period_type": "oura_sleep_day", "source": "a" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "readiness", "record_kind": "provider-score", "period_type": "oura_sleep_day", "from": "2026-10-04", "to": "2026-10-05" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "strain", "record_kind": "provider-score", "period_type": "whoop_physiological_cycle" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "strain", "record_kind": "provider-score", "period_type": "whoop_physiological_cycle", "from": "2026-10-04T00:00:00.000Z" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "readiness", "record_kind": "provider-score", "period_type": "whoop_physiological_cycle" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "sleep_need", "record_kind": "provider-summary", "period_type": "oura_sleep_day" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "hrv_rmssd", "period_type": "oura_sleep_day" }),
        ),
        calculate(json!({ "operation": "summary", "quantity": "readiness", "record_kind": "provider-score" })),
        calculate(json!({ "operation": "summary", "quantity": "mixed", "record_kind": "provider-score" })),
        calculate(json!({ "operation": "summary", "quantity": "sleep_need", "record_kind": "provider-summary" })),
        calculate(json!({ "operation": "summary", "quantity": "readiness", "record_kind": "session-summary" })),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "readiness", "record_kind": "provider-score" }),
        ),
    ];
    Case { name: "provider periods", records, requests }
}

/// Summaries a session reported, two of one type in one session.
fn session_summaries() -> Case {
    let summary = |kind: &str, value: f64, unit: &str| json!({ "summary_type": kind, "standard_value": value, "standard_unit": unit, "input_value": value, "input_unit": unit });
    let day = |date: &str| json!({ "period_type": "oura_activity_day", "provider_date": date });
    let records = vec![
        json!({ "id": "w1", "record_type": "workout_session", "start": "2026-10-03T17:00:00.000Z", "end": "2026-10-03T18:00:00.000Z",
                "source_reported_summaries": [summary("total_distance", 5000.0, "m"), summary("total_distance", 5100.0, "m"), summary("calories", 400.0, "kcal")],
                "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "n1", "record_type": "sleep_session", "start": "2026-10-02T23:00:00.000Z", "end": "2026-10-03T06:00:00.000Z",
                "source_reported_summaries": [summary("total_distance", 10.0, "m")],
                "provider_reporting_periods": [day("2026-10-03")] }),
        json!({ "id": "w2", "record_type": "workout_session", "start": "2026-10-04T17:00:00.000Z", "end": "2026-10-04T18:00:00.000Z", "source": "b",
                "source_reported_summaries": [summary("total_distance", 3000.0, "m")],
                "provider_reporting_periods": [day("2026-10-04")] }),
    ];
    let requests = vec![
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "total_distance", "record_kind": "session-summary", "period_type": "oura_activity_day" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "calories", "record_kind": "session-summary", "period_type": "oura_activity_day" }),
        ),
        calculate(
            json!({ "operation": "provider-period-summary", "quantity": "steps", "record_kind": "session-summary", "period_type": "oura_activity_day" }),
        ),
    ];
    Case { name: "session summaries", records, requests }
}

/// Workout drift on a current, a deleted, and a sparse session.
fn workouts() -> Case {
    let mut records = vec![
        json!({ "id": "w1", "record_type": "workout_session", "start": "2026-10-05T17:00:00.000Z", "end": "2026-10-05T17:40:00.000Z" }),
        json!({ "id": "w2", "record_type": "workout_session", "start": "2026-10-06T17:00:00.000Z", "end": "2026-10-06T17:40:00.000Z", "deleted": true }),
        json!({ "id": "w3", "record_type": "workout_session", "start": "2026-10-07T17:00:00.000Z", "end": "2026-10-07T17:40:00.000Z" }),
        sample("x1", "heart_rate", "2026-10-07T17:10:00.000Z", 140.0),
    ];
    for minute in 0..=40 {
        records.push(sample(
            &format!("hr{minute}"),
            "heart_rate",
            &format!("2026-10-05T17:{minute:02}:00.000Z"),
            120.0 + minute as f64,
        ));
        if minute % 10 == 0 {
            records.push(json!({ "id": format!("hb{minute}"), "record_type": "measurement_sample", "quantity": "heart_rate",
                                 "at": format!("2026-10-05T17:{minute:02}:00.000Z"), "value": 100.0 + minute as f64, "source": "b" }));
        }
    }
    let requests = vec![
        calculate(json!({ "operation": "workout-drift", "quantity": "heart_rate", "session": "w1" })),
        calculate(json!({ "operation": "workout-drift", "quantity": "heart_rate", "session": "w1", "source": "a" })),
        calculate(json!({ "operation": "workout-drift", "quantity": "heart_rate", "session": "w2" })),
        calculate(json!({ "operation": "workout-drift", "quantity": "heart_rate", "session": "w3" })),
        calculate(json!({ "operation": "workout-drift", "quantity": "heart_rate", "session": "hr1" })),
        calculate(json!({ "operation": "workout-drift", "quantity": "heart_rate" })),
    ];
    Case { name: "workouts", records, requests }
}

/// One-record methods that read more than the target: a linked workout, a
/// removed one, earlier windows, same-source sessions, the profile, and
/// heart-rate samples inside a session. Edited, malformed, coaching, and
/// range skill text.
fn one_record_lookups() -> Case {
    let mut records = vec![
        json!({ "id": "profile", "record_type": "athlete_profile", "default_time_zone": "America/Chicago", "sex": "female" }),
        json!({ "id": "w", "record_type": "workout_session", "start": "2026-10-02T17:00:00.000Z", "end": "2026-10-02T17:45:00.000Z" }),
        json!({ "id": "gone", "record_type": "workout_session", "start": "2026-10-03T17:00:00.000Z", "end": "2026-10-03T17:30:00.000Z", "deleted": true }),
        json!({ "id": "rpe", "record_type": "athlete_report", "report_type": "session_effort", "at": "2026-10-02T18:15:00.000Z", "rating": 15, "rating_scale": "6-20", "workout": "w" }),
        json!({ "id": "rpe-gone", "record_type": "athlete_report", "report_type": "session_effort", "at": "2026-10-03T18:15:00.000Z", "rating": 7, "rating_scale": "0-10", "workout": "gone" }),
        json!({ "id": "night", "record_type": "sleep_session", "start": "2026-10-01T23:00:00.000Z", "end": "2026-10-02T07:00:00.000Z", "asleep_seconds": 25200, "in_bed_seconds": 28800 }),
        json!({ "id": "night2", "record_type": "sleep_session", "start": "2026-10-02T23:10:00.000Z", "end": "2026-10-03T07:05:00.000Z", "asleep_seconds": 25000, "in_bed_seconds": 28500 }),
        json!({ "id": "night-b", "record_type": "sleep_session", "start": "2026-10-02T22:00:00.000Z", "end": "2026-10-03T06:00:00.000Z", "source": "b" }),
    ];
    for minute in 0..12 {
        records.push(sample(
            &format!("h{minute}"),
            "heart_rate",
            &format!("2026-10-02T02:{minute:02}:00.000Z"),
            58.0 - (minute.min(6)) as f64,
        ));
    }
    for day in 1..=9 {
        records.push(point(
            &format!("v{day}"),
            "hrv_rmssd",
            &format!("2026-09-{:02}T06:00:00.000Z", day + 20),
            50.0 + day as f64,
        ));
    }
    let edited =
        "```ath-calculation\nname: hrv-change\nuse: earlier_window_change\nwindow_days: 5\nminimum_days: 3\n```\n";
    // The 2.1.2 zone and load blocks read the workout's own fields and the
    // profile. Their operations keep their arithmetic (D230); the shipped
    // 3.0.0 files read intensity references, which need a database (D326).
    let zones_2_1_2 = "```ath-calculation\nname: heart-rate-zones\nuse: time_in_zones\nsample_field: heart_rate_samples\nmaximum_field: maximum_heart_rate_bpm\nmax_gap_ms: 60000\nzone: 0.60\nzone: 0.70\nzone: 0.80\nzone: 0.90\n```\n";
    let load_2_1_2 = "```ath-calculation\nname: training-load-heart-rate\nuse: banister_trimp\nsample_field: heart_rate_samples\nrest_field: resting_heart_rate_bpm\nmaximum_field: maximum_heart_rate_bpm\nmax_gap_ms: 60000\nmale_coefficient: 0.64\nmale_exponent: 1.92\nfemale_coefficient: 0.86\nfemale_exponent: 1.67\n```\n";
    let requests = vec![
        json!({ "apply": "training-load-effort", "target": "rpe" }),
        json!({ "apply": "training-load-effort", "target": "rpe-gone" }),
        json!({ "apply": "hrv-change", "target": "v9" }),
        json!({ "apply_text": edited, "target": "v9" }),
        json!({ "apply": "sleep-regularity", "target": "night2" }),
        json!({ "apply": "sleep-timing", "target": "night2" }),
        json!({ "apply": "sleep-efficiency", "target": "night" }),
        json!({ "apply": "resting-heart-rate", "target": "night" }),
        json!({ "apply": "heart-rate-zones", "target": "w" }),
        json!({ "apply": "training-load-heart-rate", "target": "w" }),
        json!({ "apply_text": zones_2_1_2, "target": "w" }),
        json!({ "apply_text": load_2_1_2, "target": "w" }),
        json!({ "apply": "sleep-change", "target": "night2" }),
        json!({ "apply": "summary", "target": "v9" }),
        json!({ "apply": "crossfit", "target": "w" }),
        json!({ "apply": "no-such-skill", "target": "w" }),
        json!({ "apply": "hrv-change", "target": "not-written" }),
        json!({ "apply_text": "no block here", "target": "v9" }),
        json!({ "apply_text": "```ath-calculation\nname: later\nuse: a_newer_operation\n```\n", "target": "v9" }),
        json!({ "apply_text": "```ath-calculation\nname: broken\nuse: field\n", "target": "v9" }),
    ];
    Case { name: "one-record lookups", records, requests }
}

/// The receipt lists at most 1,000 input references: 1,000 inputs list all,
/// 1,001 inputs list 1,000 and say so.
fn receipt_cap() -> Case {
    let mut records = Vec::new();
    for index in 0..1_001 {
        let source = if index < 1_000 { "a" } else { "b" };
        records.push(json!({ "id": format!("c{index}"), "record_type": "measurement_sample", "quantity": "heart_rate",
                             "at": format!("2026-10-10T{:02}:{:02}:{:02}.000Z", index / 3600, (index / 60) % 60, index % 60),
                             "value": 60 + index % 7, "source": source }));
    }
    let requests = vec![
        calculate(json!({ "operation": "summary", "quantity": "heart_rate", "source": "a" })),
        calculate(json!({ "operation": "summary", "quantity": "heart_rate" })),
    ];
    Case { name: "receipt cap", records, requests }
}
