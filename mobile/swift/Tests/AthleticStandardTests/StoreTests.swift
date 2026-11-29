import AthleticStandard
import Foundation
import Testing

/// The storage steps mobile/tests/store.rs runs, through the Swift package (D327).
@Suite(.serialized)
struct StoreTests {
    static let sourceID = "01890f3e-e7d3-7cc0-88c8-000000000003"
    static let workoutID = "01890f3e-e7d3-7cc0-88c8-000000000064"

    static func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("athleticstandard-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    static func workoutData(endAt: String) -> String {
        #"{"source_id":"\#(sourceID)","received_at":"2026-01-02T03:04:05.678Z","received_at_basis":"import_time","start_at":"2026-01-02T03:04:05.678Z","end_at":"\#(endAt)","input_start_timestamp":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"input_end_timestamp":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"source_reported_summaries":[]}"#
    }

    static func create(_ url: URL) throws -> Database {
        try Database.create(
            path: url.path,
            options: CreateDatabaseOptions(
                databaseId: "01890f3e-e7d3-7cc0-88c8-0000000000aa", createdAt: "2026-01-02T03:04:05.678Z"))
    }

    static func writeWorkout(_ database: Database) throws {
        let request = #"{"inputs":[{"record_id":"\#(sourceID)","record_type":"source","created_at":"2026-01-02T03:04:05.678Z","data":{"source_type":"wearable","data_writer":"Example Band","data_route":"provider_export"},"changed_by":{"author_type":"athlete"}},{"record_id":"\#(workoutID)","record_type":"workout_session","created_at":"2026-01-02T03:04:05.678Z","data":\#(workoutData(endAt: "2026-01-02T04:04:05.678Z")),"changed_by":{"author_type":"athlete"}}]}"#
        _ = try database.writeRecords(request: Data(request.utf8))
    }

    @discardableResult
    static func correctWorkout(_ database: Database, expectedRevision: Int, endAt: String) throws -> Data {
        let request = #"{"record_id":"\#(workoutID)","expected_revision":\#(expectedRevision),"data":\#(workoutData(endAt: endAt)),"changed_by":{"author_type":"athlete"},"became_known_at":"2026-01-03T00:00:00.000Z"}"#
        return try database.correctRecord(request: Data(request.utf8))
    }

    static func object(_ data: Data) throws -> [String: Any] {
        try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    @Test func createEditCloseAndReopen() throws {
        let url = try Self.folder().appendingPathComponent("athlete.ath.sqlite")
        let database = try Self.create(url)
        #expect(try database.info().databaseRevision == 0)
        #expect(try database.info().writable)
        try Self.writeWorkout(database)
        try Self.correctWorkout(database, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
        #expect(try database.info().databaseRevision == 2)
        try database.close()
        #expect(database.isClosed())
        #expect(throws: AthleticStandardError.self) { try database.info() }

        let reopened = try Database.open(path: url.path, options: OpenDatabaseOptions())
        let record = try Self.object(try #require(try reopened.getRecord(recordId: Self.workoutID)))
        #expect(record["current_revision"] as? Int == 2)
        #expect((record["data"] as? [String: Any])?["end_at"] as? String == "2026-01-02T04:30:05.678Z")
        let revisions = try JSONSerialization.jsonObject(with: try reopened.recordRevisions(recordId: Self.workoutID))
        #expect((revisions as? [Any])?.count == 2)
        try reopened.close()
    }

    @Test func staleCorrectionIsRefused() throws {
        let database = try Self.create(try Self.folder().appendingPathComponent("athlete.ath.sqlite"))
        try Self.writeWorkout(database)
        try Self.correctWorkout(database, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
        do {
            try Self.correctWorkout(database, expectedRevision: 1, endAt: "2026-01-02T04:45:05.678Z")
            Issue.record("a stale correction was accepted")
        } catch let error as AthleticStandardError {
            #expect(error.code == "stale")
            #expect(error.detail == "Record \(Self.workoutID) is at revision 2, not expected revision 1")
        }
        #expect(try database.info().databaseRevision == 2)
    }

    @Test func readOnlyOpenRefusesWrites() throws {
        let url = try Self.folder().appendingPathComponent("athlete.ath.sqlite")
        let database = try Self.create(url)
        try Self.writeWorkout(database)
        try database.close()
        let readOnly = try Database.open(path: url.path, options: OpenDatabaseOptions(readOnly: true))
        #expect(try !readOnly.info().writable)
        do {
            try Self.correctWorkout(readOnly, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
            Issue.record("a read-only database accepted a write")
        } catch let error as AthleticStandardError {
            #expect(error.code == "refused")
        }
    }

    @Test func outdatedFileNeedsMigrationWithBackup() throws {
        let fixture = try FixtureBundle.file("outdated-2-1-0.ath.sqlite")
        let folder = try Self.folder()
        let url = folder.appendingPathComponent("outdated.ath.sqlite")
        try FileManager.default.copyItem(at: fixture, to: url)
        do {
            _ = try Database.open(path: url.path, options: OpenDatabaseOptions())
            Issue.record("an outdated database opened without a migration")
        } catch let error as AthleticStandardError {
            #expect(error.code == "migration_required")
        }
        let outdated = try Database.open(path: url.path, options: OpenDatabaseOptions(allowOutdatedSchema: true))
        let backup = folder.appendingPathComponent("before-migration.ath.sqlite")
        let result = try Self.object(try outdated.migrate(backupPath: backup.path))
        #expect(result["migrated"] as? Bool == true)
        try outdated.close()
        #expect(FileManager.default.fileExists(atPath: backup.path))
        let migrated = try Database.open(path: url.path, options: OpenDatabaseOptions())
        let step = try #require(try FixtureBundle.suite("library")["sql_schema_version"] as? Int)
        #expect(try migrated.info().sqlSchemaVersion == UInt32(step))
    }

    @Test func savedCopyHoldsEditsStillInTheLog() throws {
        let folder = try Self.folder()
        let url = folder.appendingPathComponent("athlete.ath.sqlite")
        let database = try Self.create(url)
        try Self.writeWorkout(database)
        try Self.correctWorkout(database, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
        #expect(FileManager.default.fileExists(atPath: url.path + "-wal"))
        let saved = try database.saveCopy(destination: folder.appendingPathComponent("saved.ath.sqlite").path)
        #expect(saved.databaseRevision == 2)
        #expect(saved.sha256 == (try fileSha256(path: saved.path)))
        #expect(!FileManager.default.fileExists(atPath: saved.path + "-wal"))
        let copy = try Database.open(path: saved.path, options: OpenDatabaseOptions(readOnly: true))
        let record = try Self.object(try #require(try copy.getRecord(recordId: Self.workoutID)))
        #expect(record["current_revision"] as? Int == 2)
    }
}
