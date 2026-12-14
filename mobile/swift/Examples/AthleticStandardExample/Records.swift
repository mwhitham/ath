// Records on one file in the app's own storage. The iPhone guide
// (docs/developers/mobile/iphone/) shows each `guide:` region; mobile/tests/guides.rs
// checks that the guide and this file agree.

import AthleticStandard
import Foundation

enum Records {
    // guide: open-file
    /// Open the athlete's file in `folder`, or create it the first time.
    static func openFile(in folder: URL) throws -> Database {
        let file = folder.appendingPathComponent("athlete.ath.sqlite")
        if FileManager.default.fileExists(atPath: file.path) {
            return try Database.open(path: file.path, options: OpenDatabaseOptions())
        }
        return try Database.create(path: file.path, options: CreateDatabaseOptions())
    }
    // end guide

    // guide: open-outdated
    /// Open a file an older version wrote. The library refuses to open it until it is
    /// migrated, and migrates only after it makes a verified backup.
    static func openOlderFile(at path: String, backupFolder: URL) throws -> Database {
        do {
            return try Database.open(path: path, options: OpenDatabaseOptions())
        } catch AthleticStandardError.MigrationRequired(_, let preview) {
            // Show `preview.compatibilityEffect` and ask the person before going on.
            let outdated = try Database.open(path: path, options: OpenDatabaseOptions(allowOutdatedSchema: true))
            let backup = backupFolder.appendingPathComponent("before-step-\(preview.targetSqlSchemaVersion).ath.sqlite")
            _ = try outdated.migrate(backupPath: backup.path)
            try outdated.close()
            return try Database.open(path: path, options: OpenDatabaseOptions())
        }
    }
    // end guide

    // guide: add-source
    /// Every measured record names the source it came from. Readings the app takes
    /// from a heart rate strap and workouts the person types in have different
    /// sources, and calculations keep them apart: values typed in never enter a
    /// device calculation.
    static let strap = SourceData(sourceType: .wearable, dataWriter: "Example app", dataRoute: "bluetooth_strap")
    static let typedIn = SourceData(sourceType: .manual, dataWriter: "Example app", dataRoute: "manual_entry")

    /// The ID of `source` in the file. It is written the first time it is needed.
    static func sourceID(_ database: Database, for source: SourceData) throws -> String {
        for record in try database.listRecords(options: ListRecordsOptions(recordType: .source)) {
            if case let .source(existing) = record.data, existing == source {
                return record.recordId
            }
        }
        let written = try database.writeRecords(records: [NewRecord(data: .source(source), changedBy: .athlete)])
        return written.records[0].recordId
    }
    // end guide

    // guide: add-reading
    /// A morning heart rate variability reading from the strap, in milliseconds.
    static func addReading(_ database: Database, sourceID: String, milliseconds: Double, at time: String) throws
        -> CurrentRecord
    {
        let reading = PointMeasurementData(
            sourceId: sourceID, receivedAt: time, receivedAtBasis: .localWriteTime, quantity: .hrvRmssd,
            recordedAt: time,
            inputTimestamp: InputTimestampReceipt(
                timestampMissingReason: .notProvidedBySource, utcOffsetMissingReason: .notProvidedBySource),
            value: SourceValue(standardValue: milliseconds, standardUnit: "ms", inputValue: milliseconds, inputUnit: "ms"))
        let written = try database.writeRecords(records: [
            NewRecord(data: .pointMeasurement(reading), changedBy: .athlete)
        ])
        return written.records[0]
    }
    // end guide

    // guide: add-workout
    /// A workout the person logged, from its start and end times.
    static func addWorkout(_ database: Database, sourceID: String, name: String, start: String, end: String) throws
        -> CurrentRecord
    {
        let notReported = InputTimestampReceipt(
            timestampMissingReason: .notProvidedBySource, utcOffsetMissingReason: .notProvidedBySource)
        let workout = WorkoutSessionData(
            sourceId: sourceID, receivedAt: end, receivedAtBasis: .localWriteTime, startAt: start, endAt: end,
            inputStartTimestamp: notReported, inputEndTimestamp: notReported, name: name, sourceReportedSummaries: [])
        let written = try database.writeRecords(records: [NewRecord(data: .workoutSession(workout), changedBy: .athlete)])
        return written.records[0]
    }
    // end guide

    // guide: list-records
    /// Every reading's value, oldest first. A list holds 100 records unless
    /// `limit` asks for up to 10,000.
    static func readings(_ database: Database) throws -> [(id: String, milliseconds: Double)] {
        let records = try database.listRecords(options: ListRecordsOptions(recordType: .pointMeasurement, limit: 10_000))
        return records.compactMap { record in
            guard case let .pointMeasurement(reading) = record.data else { return nil }
            return (record.recordId, reading.value.standardValue)
        }
    }
    // end guide

    // guide: correct-record
    /// Rename a workout. `record` is the copy the person edited. When the file changed
    /// after they opened it, the library refuses the edit and changes nothing.
    static func rename(_ database: Database, workout record: CurrentRecord, to name: String) throws -> CurrentRecord? {
        guard case var .workoutSession(workout) = record.data else { return nil }
        workout.name = name
        let correction = RecordCorrection(
            recordId: record.recordId, expectedRevision: record.currentRevision, data: .workoutSession(workout),
            changedBy: .athlete)
        do {
            return try database.correctRecord(correction: correction).record
        } catch AthleticStandardError.Stale {
            // Read the record again and show the person both versions.
            return nil
        }
    }
    // end guide

    // guide: delete-record
    /// Delete a record. Its earlier revisions stay in the file.
    static func delete(_ database: Database, _ record: CurrentRecord) throws {
        _ = try database.deleteRecord(
            deletion: DeleteRequest(recordId: record.recordId, expectedRevision: record.currentRevision, deletedBy: .athlete))
    }
    // end guide

    // guide: history
    /// Every revision of a record, oldest first.
    static func history(_ database: Database, recordID: String) throws -> [String] {
        try database.recordRevisions(recordId: recordID).map { revision in
            "revision \(revision.revision), known from \(revision.becameKnownAt)"
        }
    }
    // end guide

    // guide: check-form
    /// The problems with a form before it is saved, each with the field it is about.
    static func problems(with data: RecordData) -> [String] {
        do {
            try checkRecordData(data: data)
            return []
        } catch let error as AthleticStandardError {
            return error.issues.map { issue in "\(issue.pathText): \(issue.message)" }
        } catch {
            return ["\(error)"]
        }
    }
    // end guide
}

extension ISO8601DateFormatter {
    /// The stored UTC form, such as `2026-11-28T16:05:07.123Z`.
    static func withMilliseconds() -> ISO8601DateFormatter {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter
    }
}
