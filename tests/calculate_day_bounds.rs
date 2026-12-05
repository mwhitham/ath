//! A calendar-day bound on a range calculation without calendar grouping
//! covers that whole day, in the request's time zone or else the profile's
//! (D335). Before 3.1.0 such a bound was compared as text, so readings during
//! the last day were left out. `tests/calculate_readers.rs` runs the same case
//! through both readers.

mod calculation_support;

use calculation_support::Lab;
use serde_json::{json, Value};

/// Readings around 2 and 3 October, two of them on the edge of a Chicago day.
fn readings(lab: &mut Lab) {
    lab.write(&[
        // 1 October 22:00 in Chicago.
        json!({ "id": "before", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-02T03:00:00.000Z", "value": 40.0 }),
        json!({ "id": "first", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-02T06:00:00.000Z", "value": 50.0 }),
        // 3 October 22:00 in Chicago.
        json!({ "id": "last", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-04T03:00:00.000Z", "value": 60.0 }),
        json!({ "id": "after", "record_type": "point_measurement", "quantity": "hrv_rmssd", "at": "2026-10-04T06:00:00.000Z", "value": 70.0 }),
    ]);
}

fn summary(lab: &mut Lab, extra: Value) -> Value {
    let mut request = json!({ "operation": "summary", "quantity": "hrv_rmssd" });
    request.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    lab.calculate(&request)
}

#[test]
fn the_last_day_is_read_in_the_profile_time_zone() {
    let mut lab = Lab::new();
    lab.write_one(
        &json!({ "id": "profile", "record_type": "athlete_profile", "default_time_zone": "America/Chicago" }),
    );
    readings(&mut lab);
    let receipt = summary(&mut lab, json!({ "from": "2026-10-02", "to": "2026-10-03" }));
    assert_eq!(
        receipt["range"],
        json!({ "from": "2026-10-02T05:00:00.000Z", "to": "2026-10-04T04:59:59.999Z", "time_zone": "America/Chicago" })
    );
    // `first` and `last` fall on 2 and 3 October in Chicago.
    assert_eq!(receipt["input"]["record_count"], 2, "{receipt}");
    assert_eq!(receipt["result"][0]["mean"], 55.0, "{receipt}");
}

#[test]
fn a_given_time_zone_comes_first() {
    let mut lab = Lab::new();
    lab.write_one(
        &json!({ "id": "profile", "record_type": "athlete_profile", "default_time_zone": "America/Chicago" }),
    );
    readings(&mut lab);
    let receipt = summary(&mut lab, json!({ "from": "2026-10-02", "to": "2026-10-03", "time_zone": "UTC" }));
    assert_eq!(
        receipt["range"],
        json!({ "from": "2026-10-02T00:00:00.000Z", "to": "2026-10-03T23:59:59.999Z", "time_zone": "UTC" })
    );
    // `before` and `first` fall on 2 October in UTC; `last` is on 4 October.
    assert_eq!(receipt["result"][0]["mean"], 45.0, "{receipt}");
}

#[test]
fn a_day_bound_without_a_time_zone_is_refused() {
    let mut lab = Lab::new();
    readings(&mut lab);
    for request in [
        json!({ "operation": "summary", "quantity": "hrv_rmssd", "to": "2026-10-03" }),
        json!({ "operation": "trend", "quantity": "hrv_rmssd", "from": "2026-10-02" }),
    ] {
        let answer = lab.calculate(&request);
        assert_eq!(
            answer["error"],
            "a calendar-day series view needs --timezone <IANA name> or a default timezone in the athlete profile",
            "{request}"
        );
    }
}

#[test]
fn exact_instants_need_no_time_zone_and_stay_as_given() {
    let mut lab = Lab::new();
    readings(&mut lab);
    let receipt = summary(&mut lab, json!({ "from": "2026-10-02T06:00:00.000Z", "to": "2026-10-04T03:00:00.000Z" }));
    assert_eq!(receipt["range"], json!({ "from": "2026-10-02T06:00:00.000Z", "to": "2026-10-04T03:00:00.000Z" }));
    assert_eq!(receipt["result"][0]["mean"], 55.0, "{receipt}");
}
