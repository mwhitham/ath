import AthleticStandard
import Foundation
import Testing

@testable import AthleticStandardExample

/// The example's code, which the Swift guide shows, run on a temporary folder.
@Suite(.serialized)
struct ExampleTests {
    static func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("athleticstandard-example-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    @Test func theOfflineWorkRunsTwiceOnTheSameFile() throws {
        let folder = try Self.folder()
        let first = try Example.offlineSummary(in: folder)
        #expect(first.contains("1 readings"))
        #expect(first.contains("feeling: rested"))
        #expect(first.contains("revision 1, known from"))
        let second = try Example.offlineSummary(in: folder)
        #expect(second.contains("2 readings"))
        let database = try Records.openFile(in: folder)
        #expect(try Records.readings(database).count == 2)
        // One source for the strap's readings and one for typed-in workouts.
        #expect(try database.listRecords(options: ListRecordsOptions(recordType: .source)).count == 2)
        try database.close()
    }

    @Test func aStaleRenameChangesNothing() throws {
        let database = try Records.openFile(in: try Self.folder())
        let sourceID = try Records.sourceID(database, for: Records.typedIn)
        let workout = try Records.addWorkout(
            database, sourceID: sourceID, name: "Row", start: "2026-01-02T06:00:00.000Z", end: "2026-01-02T07:00:00.000Z")
        #expect(try Records.rename(database, workout: workout, to: "Morning row") != nil)
        // The same, older copy again: the file changed since, so it is refused.
        #expect(try Records.rename(database, workout: workout, to: "Evening row") == nil)
        guard case let .workoutSession(saved) = try database.getRecord(recordId: workout.recordId)?.data else {
            Issue.record("expected a workout")
            return
        }
        #expect(saved.name == "Morning row")
        try Records.delete(database, try #require(try database.getRecord(recordId: workout.recordId)))
        #expect(try database.getRecord(recordId: workout.recordId)?.isDeleted == true)
        try database.close()
    }

    @Test func aFormThatEndsBeforeItStartsHasAProblem() throws {
        let notReported = InputTimestampReceipt(
            timestampMissingReason: .notProvidedBySource, utcOffsetMissingReason: .notProvidedBySource)
        let workout = WorkoutSessionData(
            sourceId: "01890f3e-e7d3-7cc0-88c8-000000000003", receivedAt: "2026-01-02T06:00:00.000Z",
            receivedAtBasis: .localWriteTime, startAt: "2026-01-02T06:00:00.000Z", endAt: "2026-01-02T05:00:00.000Z",
            inputStartTimestamp: notReported, inputEndTimestamp: notReported, sourceReportedSummaries: [])
        let problems = Records.problems(with: .workoutSession(workout))
        #expect(problems == ["end_at: Workout session end cannot precede its start"], "\(problems)")
    }

    @Test func anOlderFileIsMigratedAfterABackup() throws {
        let fixtures = try #require(ProcessInfo.processInfo.environment["ATH_MOBILE_FIXTURES"])
        let folder = try Self.folder()
        let path = folder.appendingPathComponent("older.ath.sqlite").path
        try FileManager.default.copyItem(atPath: fixtures + "/outdated-2-1-0.ath.sqlite", toPath: path)
        let database = try Records.openOlderFile(at: path, backupFolder: folder)
        #expect(try database.info().writable)
        try database.close()
        let backups = try FileManager.default.contentsOfDirectory(atPath: folder.path).filter { $0.hasPrefix("before-step-") }
        #expect(backups.count == 1)
    }

    @Test func aPickedFileGetsTheReading() throws {
        let provider = try Self.folder()
        let seed = try Records.openFile(in: provider)
        try seed.close()
        let document = provider.appendingPathComponent("athlete.ath.sqlite")
        #expect(try Documents.addReading(toPicked: document, milliseconds: 58) == "Saved to athlete.ath.sqlite.")
        let database = try Database.open(path: document.path, options: OpenDatabaseOptions(readOnly: true))
        #expect(try Records.readings(database).map(\.milliseconds) == [58])
        try database.close()
    }
}
