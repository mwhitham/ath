import AthleticStandard
import Foundation
import Testing

/// The checks the Rust tests in mobile/tests/validate.rs run, through the Swift
/// package. The fixture bundle runs every recorded vector (D333).
struct ValidationTests {
    static let measurement = #"{"record_id":"01890f3e-e7d3-7cc0-88c8-000000000064","record_type":"point_measurement","created_at":"2026-01-02T03:04:05.678Z","current_revision":1,"is_deleted":false,"data":{"source_id":"01890f3e-e7d3-7cc0-88c8-000000000003","received_at":"2026-01-02T03:04:05.678Z","received_at_basis":"import_time","quantity":"hrv_rmssd","input_timestamp":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"value":{"standard_value":42,"standard_unit":"ms","input_value_missing_reason":"not_provided_by_source","input_unit_missing_reason":"not_provided_by_source"}}}"#

    static let report = #"{"record_id":"01890f3e-e7d3-7cc0-88c8-000000000065","record_type":"athlete_report","created_at":"2026-01-02T03:04:05.678Z","current_revision":1,"is_deleted":false,"data":{"report_type":"note","reported_at":"2026-01-02T03:04:05.678Z","input_reported_at":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"reported_via":"text"}}"#

    func issues(_ body: () throws -> Data) -> [ValidationIssue] {
        do {
            _ = try body()
        } catch let error as AthleticStandardError {
            #expect(error.code == "invalid")
            return error.issues
        } catch {
            Issue.record("unexpected error \(error)")
        }
        return []
    }

    @Test func libraryReportsItsVersion() throws {
        let expected = try FixtureBundle.suite("library")["version"] as? String
        #expect(libraryVersion() == expected)
    }

    @Test func measuredRecordWithSourceIsAccepted() throws {
        let checked = try validateCurrentRecord(json: Data(Self.measurement.utf8))
        let expected = Self.measurement
            .replacingOccurrences(of: #""record_type":"point_measurement","#, with: "")
            .replacingOccurrences(
                of: #""is_deleted":false,"#, with: #""is_deleted":false,"record_type":"point_measurement","#)
        #expect(String(decoding: checked, as: UTF8.self) == expected)
    }

    @Test func measuredRecordWithoutSourceIsRefused() {
        let missing = Self.measurement.replacingOccurrences(
            of: #""source_id":"01890f3e-e7d3-7cc0-88c8-000000000003","#, with: "")
        let found = issues { try validateCurrentRecord(json: Data(missing.utf8)) }
        #expect(found.map(\.pathText) == ["data.source_id"])
        #expect(found.map(\.code) == ["invalid_type"])
        #expect(found.map(\.message) == ["Invalid input: expected string, received undefined"])
    }

    @Test func athleteReportCannotClaimSource() {
        let claimed = Self.report.replacingOccurrences(
            of: #""report_type":"note","#,
            with: #""report_type":"note","source_id":"01890f3e-e7d3-7cc0-88c8-000000000003","#)
        let found = issues { try validateCurrentRecord(json: Data(claimed.utf8)) }
        #expect(found.map(\.pathText) == ["data"])
        #expect(found.map(\.code) == ["unrecognized_keys"])
        #expect(found.map(\.message) == [#"Unrecognized key: "source_id""#])
    }

    @Test func pathsKeepFieldNamesAndPositionsApart() {
        let data = #"{"report_type":"note","reported_at":"2026-01-02T03:04:05.678Z","input_reported_at":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"reported_via":"text","attachment_ids":[7]}"#
        let found = issues { try validate(shape: "AthleteReportData", json: Data(data.utf8)) }
        #expect(found.first?.path == [.field(name: "attachment_ids"), .position(index: 0)])
    }

    @Test func malformedJsonAndUnknownShapesHaveTheirOwnFailures() {
        #expect(throws: AthleticStandardError.self) { try validate(shape: "CurrentRecord", json: Data("{".utf8)) }
        do {
            _ = try validate(shape: "CurrentRecord", json: Data([0xff]))
        } catch let error as AthleticStandardError {
            #expect(error.code == "malformed_json")
        } catch {
            Issue.record("unexpected error \(error)")
        }
        do {
            _ = try validate(shape: "NoSuchShape", json: Data("{}".utf8))
        } catch let error as AthleticStandardError {
            #expect(error.code == "unknown_shape")
            #expect(error.detail == "no published shape named NoSuchShape")
        } catch {
            Issue.record("unexpected error \(error)")
        }
    }
}
