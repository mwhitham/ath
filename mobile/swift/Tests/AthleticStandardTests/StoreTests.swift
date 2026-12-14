import AthleticStandard
import Foundation
import Testing

/// The storage steps mobile/tests/store.rs runs, through the Swift package, with
/// the generated record types (D327, D329).
@Suite(.serialized)
struct StoreTests {
    static let sourceID = "01890f3e-e7d3-7cc0-88c8-000000000003"
    static let workoutID = "01890f3e-e7d3-7cc0-88c8-000000000064"
    static let createdAt = "2026-01-02T03:04:05.678Z"

    static func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("athleticstandard-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    /// A timestamp the source did not report.
    static let notReported = InputTimestampReceipt(
        timestampMissingReason: .notProvidedBySource, utcOffsetMissingReason: .notProvidedBySource)

    static func workoutData(endAt: String) -> RecordData {
        .workoutSession(
            WorkoutSessionData(
                sourceId: sourceID, receivedAt: createdAt, receivedAtBasis: .importTime, startAt: createdAt,
                endAt: endAt, inputStartTimestamp: notReported, inputEndTimestamp: notReported,
                sourceReportedSummaries: []))
    }

    static func create(_ url: URL) throws -> Database {
        try Database.create(
            path: url.path,
            options: CreateDatabaseOptions(databaseId: "01890f3e-e7d3-7cc0-88c8-0000000000aa", createdAt: createdAt))
    }

    @discardableResult
    static func writeWorkout(_ database: Database) throws -> WrittenRecords {
        let source = RecordData.source(
            SourceData(sourceType: .wearable, dataWriter: "Example Band", dataRoute: "provider_export"))
        return try database.writeRecords(records: [
            NewRecord(data: source, changedBy: .athlete, recordId: sourceID, createdAt: createdAt),
            NewRecord(
                data: workoutData(endAt: "2026-01-02T04:04:05.678Z"), changedBy: .athlete, recordId: workoutID,
                createdAt: createdAt),
        ])
    }

    @discardableResult
    static func correctWorkout(_ database: Database, expectedRevision: UInt64, endAt: String) throws
        -> CorrectedRecord
    {
        try database.correctRecord(
            correction: RecordCorrection(
                recordId: workoutID, expectedRevision: expectedRevision, data: workoutData(endAt: endAt),
                changedBy: .athlete, becameKnownAt: "2026-01-03T00:00:00.000Z"))
    }

    /// The workout's end time, read through the typed record.
    static func endAt(_ database: Database) throws -> String? {
        guard case let .workoutSession(workout) = try database.getRecord(recordId: workoutID)?.data else {
            return nil
        }
        return workout.endAt
    }

    @Test func createEditCloseAndReopen() throws {
        let url = try Self.folder().appendingPathComponent("athlete.ath.sqlite")
        let database = try Self.create(url)
        #expect(try database.info().databaseRevision == 0)
        #expect(try database.info().writable)
        let written = try Self.writeWorkout(database)
        #expect(written.records.map(\.recordId) == [Self.sourceID, Self.workoutID])
        #expect(written.databaseRevision == 1)
        let corrected = try Self.correctWorkout(database, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
        #expect(corrected.record.currentRevision == 2)
        #expect(try database.info().databaseRevision == 2)
        try database.close()
        #expect(database.isClosed())
        #expect(throws: AthleticStandardError.self) { try database.info() }

        let reopened = try Database.open(path: url.path, options: OpenDatabaseOptions())
        let record = try #require(try reopened.getRecord(recordId: Self.workoutID))
        #expect(record.currentRevision == 2)
        #expect(try Self.endAt(reopened) == "2026-01-02T04:30:05.678Z")
        let revisions = try reopened.recordRevisions(recordId: Self.workoutID)
        #expect(revisions.map(\.revision) == [1, 2])
        #expect(revisions.last?.becameKnownAt == "2026-01-03T00:00:00.000Z")
        let sources = try reopened.listRecords(options: ListRecordsOptions(recordType: .source))
        #expect(sources.map(\.recordId) == [Self.sourceID])
        try reopened.close()
    }

    @Test func aRecordChangesThroughItsTypedFields() throws {
        let database = try Self.create(try Self.folder().appendingPathComponent("athlete.ath.sqlite"))
        try Self.writeWorkout(database)
        let current = try #require(try database.getRecord(recordId: Self.workoutID))
        guard case var .workoutSession(workout) = current.data else {
            Issue.record("expected a workout session")
            return
        }
        workout.name = "Morning row"
        workout.activityType = "rowing"
        _ = try database.correctRecord(
            correction: RecordCorrection(
                recordId: current.recordId, expectedRevision: current.currentRevision,
                data: .workoutSession(workout), changedBy: .athlete))
        guard case let .workoutSession(saved) = try database.getRecord(recordId: Self.workoutID)?.data else {
            Issue.record("expected a workout session")
            return
        }
        #expect(saved.name == "Morning row")
        #expect(saved.activityType == "rowing")
        #expect(saved.endAt == workout.endAt)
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

    @Test func anInvalidEditReturnsTheDesktopIssues() throws {
        let database = try Self.create(try Self.folder().appendingPathComponent("athlete.ath.sqlite"))
        try Self.writeWorkout(database)
        do {
            try Self.correctWorkout(database, expectedRevision: 1, endAt: "2026-01-01T00:00:00.000Z")
            Issue.record("a workout that ends before it starts was accepted")
        } catch let error as AthleticStandardError {
            #expect(error.code == "invalid")
            #expect(error.detail == "data.end_at: Workout session end cannot precede its start")
            #expect(error.issues.map(\.pathText) == ["data.end_at"])
        }
        // The same check runs before a write, for a form that is still open.
        #expect(throws: AthleticStandardError.self) {
            try checkRecordData(data: Self.workoutData(endAt: "2026-01-01T00:00:00.000Z"))
        }
        try checkRecordData(data: Self.workoutData(endAt: "2026-01-02T04:04:05.678Z"))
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

    @Test func aDeletionKeepsHistory() throws {
        let database = try Self.create(try Self.folder().appendingPathComponent("athlete.ath.sqlite"))
        try Self.writeWorkout(database)
        let deleted = try database.deleteRecord(
            deletion: DeleteRequest(recordId: Self.workoutID, expectedRevision: 1, deletedBy: .athlete))
        #expect(deleted.recordRevision == 1)
        #expect(try database.getRecord(recordId: Self.workoutID)?.isDeleted == true)
        #expect(try database.recordRevisions(recordId: Self.workoutID).first?.revision == 1)
        #expect(try database.listRecords(options: ListRecordsOptions(recordType: .workoutSession)).isEmpty)
        let all = try database.listRecords(options: ListRecordsOptions(recordType: .workoutSession, includeDeleted: true))
        #expect(all.map(\.recordId) == [Self.workoutID])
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
            guard case let .MigrationRequired(_, preview) = error else { return }
            #expect(preview.migrationNeeded)
            #expect(!preview.plannedSteps.isEmpty)
        }
        let outdated = try Database.open(path: url.path, options: OpenDatabaseOptions(allowOutdatedSchema: true))
        #expect(try outdated.migrationPreview().targetSqlSchemaVersion > 0)
        let backup = folder.appendingPathComponent("before-migration.ath.sqlite")
        let result = try outdated.migrate(backupPath: backup.path)
        #expect(result.migrated)
        let backupPath = try #require(result.backupPath)
        #expect(URL(fileURLWithPath: backupPath).resolvingSymlinksInPath() == backup.resolvingSymlinksInPath())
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
        #expect(try copy.getRecord(recordId: Self.workoutID)?.currentRevision == 2)
    }

    @Test func recordsConvertToAndFromTheirJson() throws {
        let database = try Self.create(try Self.folder().appendingPathComponent("athlete.ath.sqlite"))
        try Self.writeWorkout(database)
        let record = try #require(try database.getRecord(recordId: Self.workoutID))
        let json = currentRecordToJson(record: record)
        let object = try #require(try JSONSerialization.jsonObject(with: json) as? [String: Any])
        #expect(object["record_type"] as? String == "workout_session")
        #expect(try currentRecordFromJson(json: json) == record)
        let data = try recordDataFromJson(recordType: .workoutSession, json: recordDataToJson(data: record.data))
        #expect(data == record.data)
    }

    static let profileID = "01890f3e-e7d3-7cc0-88c8-000000000065"
    static let targetID = "01890f3e-e7d3-7cc0-88c8-000000000066"

    /// A profile with every 3.3.0 field: equipment, a training schedule, and food
    /// needs (D370). Every value is invented.
    static let profile = RecordData.athleteProfile(
        AthleteProfileData(
            displayUnits: .metric,
            equipment: [
                EquipmentItem(name: "dumbbells", detail: "pairs from 5 to 25 kg", place: .home),
                EquipmentItem(name: "rowing machine", place: .gym),
            ],
            trainingSchedule: TrainingSchedule(
                daysPerWeek: 4, sessionDurationS: 3600, preferredDays: [.monday, .thursday], note: "Mornings"),
            nutrition: NutritionNeeds(
                diets: ["vegetarian"], foodAllergies: ["peanuts"], foodIntolerances: ["lactose"],
                foodsAvoided: ["peanuts", "mushrooms"])))

    /// A daily protein target the athlete set (D371).
    static let target = RecordData.nutritionTarget(
        NutritionTargetData(
            authorship: AuthoredRecordMetadata(
                author: .athlete, authoredAt: createdAt, evidence: [], contentVersion: 1, status: .active),
            nutrientName: "protein", amount: 140, unit: "g", effectiveDate: "2026-01-02", note: "For the build block."))

    @Test func profileFieldsAndFoodTargetsRoundTrip() throws {
        let database = try Self.create(try Self.folder().appendingPathComponent("athlete.ath.sqlite"))
        let written = try database.writeRecords(records: [
            NewRecord(data: Self.profile, changedBy: .athlete, recordId: Self.profileID, createdAt: Self.createdAt),
            NewRecord(data: Self.target, changedBy: .athlete, recordId: Self.targetID, createdAt: Self.createdAt),
        ])
        #expect(written.records.map(\.recordId) == [Self.profileID, Self.targetID])

        let savedProfile = try #require(try database.getRecord(recordId: Self.profileID))
        #expect(savedProfile.data == Self.profile)
        guard case let .athleteProfile(data) = savedProfile.data else {
            Issue.record("the profile reads back as another record type")
            return
        }
        #expect(data.equipment?.map(\.place) == [.home, .gym])
        #expect(data.trainingSchedule?.daysPerWeek == 4)
        #expect(data.trainingSchedule?.preferredDays == [.monday, .thursday])
        #expect(data.nutrition?.foodAllergies == ["peanuts"])
        let json = recordDataToJson(data: savedProfile.data)
        let object = try #require(try JSONSerialization.jsonObject(with: json) as? [String: Any])
        let schedule = try #require(object["training_schedule"] as? [String: Any])
        #expect(schedule["session_duration_s"] as? Double == 3600)
        #expect((object["nutrition"] as? [String: Any])?["foods_avoided"] as? [String] == ["peanuts", "mushrooms"])
        #expect(try recordDataFromJson(recordType: .athleteProfile, json: json) == Self.profile)

        let savedTarget = try #require(try database.getRecord(recordId: Self.targetID))
        #expect(savedTarget.data == Self.target)
        #expect(recordTypeOf(data: savedTarget.data) == .nutritionTarget)
        let targetJson = recordDataToJson(data: savedTarget.data)
        #expect(try recordDataFromJson(recordType: .nutritionTarget, json: targetJson) == Self.target)
        try database.close()
    }
}

/// An app's own values on a record (D329).
@Suite(.serialized)
struct ExtensionTests {
    struct Notes: Codable, Equatable {
        var mood: String
        var hoursSlept: Double
    }

    static let key = "com.example.myapp/notes"

    @Test func anAppValueIsWrittenAndReadBack() throws {
        let database = try StoreTests.create(try StoreTests.folder().appendingPathComponent("athlete.ath.sqlite"))
        try StoreTests.writeWorkout(database)
        let current = try #require(try database.getRecord(recordId: StoreTests.workoutID))
        #expect(try current.extensionValue(Notes.self, forKey: Self.key) == nil)

        var correction = RecordCorrection(
            recordId: current.recordId, expectedRevision: current.currentRevision, data: current.data,
            changedBy: .athlete, extensions: current.extensions)
        try correction.setExtension(Notes(mood: "rested", hoursSlept: 7.5), forKey: Self.key)
        _ = try database.correctRecord(correction: correction)

        let saved = try #require(try database.getRecord(recordId: StoreTests.workoutID))
        #expect(try saved.extensionValue(Notes.self, forKey: Self.key) == Notes(mood: "rested", hoursSlept: 7.5))
        // A later correction without extensions keeps them.
        _ = try database.correctRecord(
            correction: RecordCorrection(
                recordId: saved.recordId, expectedRevision: saved.currentRevision, data: saved.data,
                changedBy: .athlete))
        let kept = try #require(try database.getRecord(recordId: StoreTests.workoutID))
        #expect(try kept.extensionValue(Notes.self, forKey: Self.key)?.mood == "rested")
    }

    @Test func aNewRecordCarriesAnAppValue() throws {
        let database = try StoreTests.create(try StoreTests.folder().appendingPathComponent("athlete.ath.sqlite"))
        var record = NewRecord(
            data: .source(SourceData(sourceType: .manual, dataWriter: "Example", dataRoute: "manual_entry")),
            changedBy: .athlete)
        try record.setExtension(["colour": "blue"], forKey: "com.example.myapp/display")
        let written = try database.writeRecords(records: [record])
        let stored = try #require(written.records.first)
        #expect(try stored.extensionValue([String: String].self, forKey: "com.example.myapp/display") == ["colour": "blue"])
    }

    @Test func aKeyOutsideTheAppsOwnNameIsRefused() {
        var record = NewRecord(
            data: .source(SourceData(sourceType: .manual, dataWriter: "Example", dataRoute: "manual_entry")),
            changedBy: .athlete)
        do {
            try record.setExtension("value", forKey: "notes")
            Issue.record("a key without a domain was accepted")
        } catch let error as AthleticStandardError {
            #expect(error.code == "invalid")
        } catch {
            Issue.record("unexpected error \(error)")
        }
        #expect(record.extensions == nil)
    }
}
