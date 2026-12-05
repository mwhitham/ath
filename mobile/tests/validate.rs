//! The binding's record checks agree with the desktop validator on the cases
//! the phone tests also run (D329). The fixture bundle covers every vector.

use athleticstandard_mobile::{validate, validate_current_record, AthleticStandardError, PathSegment};

const MEASUREMENT: &str = r#"{"record_id":"01890f3e-e7d3-7cc0-88c8-000000000064","record_type":"point_measurement","created_at":"2026-01-02T03:04:05.678Z","current_revision":1,"is_deleted":false,"data":{"source_id":"01890f3e-e7d3-7cc0-88c8-000000000003","received_at":"2026-01-02T03:04:05.678Z","received_at_basis":"import_time","quantity":"hrv_rmssd","input_timestamp":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"value":{"standard_value":42,"standard_unit":"ms","input_value_missing_reason":"not_provided_by_source","input_unit_missing_reason":"not_provided_by_source"}}}"#;

const REPORT: &str = r#"{"record_id":"01890f3e-e7d3-7cc0-88c8-000000000065","record_type":"athlete_report","created_at":"2026-01-02T03:04:05.678Z","current_revision":1,"is_deleted":false,"data":{"report_type":"note","reported_at":"2026-01-02T03:04:05.678Z","input_reported_at":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"reported_via":"text"}}"#;

fn issues(error: AthleticStandardError) -> Vec<(String, String, String)> {
    match error {
        AthleticStandardError::Invalid { issues, .. } => {
            issues.into_iter().map(|issue| (issue.path_text, issue.code, issue.message)).collect()
        }
        other => panic!("expected an invalid record, got {other:?}"),
    }
}

#[test]
fn a_measured_record_with_a_source_is_accepted() {
    // The checked JSON uses the order the desktop stores and exports.
    let expected = MEASUREMENT
        .replace(r#""record_type":"point_measurement","#, "")
        .replace(r#""is_deleted":false,"#, r#""is_deleted":false,"record_type":"point_measurement","#);
    let checked = validate_current_record(MEASUREMENT.as_bytes().to_vec()).unwrap();
    assert_eq!(String::from_utf8(checked).unwrap(), expected);
    let checked = validate("CurrentRecord".into(), MEASUREMENT.as_bytes().to_vec()).unwrap();
    assert_eq!(String::from_utf8(checked).unwrap(), expected);
}

#[test]
fn a_measured_record_without_its_source_is_refused() {
    let missing = MEASUREMENT.replace(r#""source_id":"01890f3e-e7d3-7cc0-88c8-000000000003","#, "");
    let found = issues(validate_current_record(missing.into_bytes()).unwrap_err());
    assert_eq!(
        found,
        vec![(
            "data.source_id".into(),
            "invalid_type".into(),
            "Invalid input: expected string, received undefined".into()
        )]
    );
}

#[test]
fn an_athlete_report_cannot_claim_a_source() {
    let claimed = REPORT.replace(
        r#""report_type":"note","#,
        r#""report_type":"note","source_id":"01890f3e-e7d3-7cc0-88c8-000000000003","#,
    );
    let found = issues(validate_current_record(claimed.into_bytes()).unwrap_err());
    assert_eq!(found, vec![("data".into(), "unrecognized_keys".into(), r#"Unrecognized key: "source_id""#.into())]);
}

#[test]
fn paths_keep_field_names_and_list_positions_apart() {
    let error = validate("AthleteReportData".into(), br#"{"report_type":"note","reported_at":"2026-01-02T03:04:05.678Z","input_reported_at":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"reported_via":"text","attachment_ids":[7]}"#.to_vec()).unwrap_err();
    let AthleticStandardError::Invalid { issues, .. } = error else { panic!("expected invalid") };
    assert_eq!(
        issues[0].path,
        vec![PathSegment::Field { name: "attachment_ids".into() }, PathSegment::Position { index: 0 }]
    );
}

#[test]
fn malformed_json_and_unknown_shapes_have_their_own_failures() {
    let error = validate("CurrentRecord".into(), b"{".to_vec()).unwrap_err();
    assert_eq!(error.code(), "malformed_json");
    let error = validate("CurrentRecord".into(), vec![0xff]).unwrap_err();
    assert_eq!(error.code(), "malformed_json");
    let error = validate("NoSuchShape".into(), b"{}".to_vec()).unwrap_err();
    assert_eq!(error, AthleticStandardError::UnknownShape { detail: "no published shape named NoSuchShape".into() });
}
