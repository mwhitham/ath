# Swift guide

This guide shows how an iPhone app uses the Athletic Standard library. Read
[Build an iPhone or Android app](../README.md) first: it covers the choices this guide
assumes. The code below comes from the [example app](Examples/AthleticStandardExample/README.md),
which is built and tested with the library; `mobile/tests/guides.rs` checks that the
two agree.

The package supports iOS 17 and later, and macOS 14 and later. It needs Xcode 16 or
later, for Swift 6.

## Add the package

In Xcode, choose **File > Add Package Dependencies**, enter
`https://github.com/mwhitham/ath`, and pick a version. Add the `AthleticStandard`
library to the app's target. Add `AthleticStandardHost` too if the app connects to a
host. In a `Package.swift`:

<!-- names the version -->
```swift
dependencies: [.package(url: "https://github.com/mwhitham/ath", from: "3.2.0")],
targets: [
    .target(name: "MyApp", dependencies: [.product(name: "AthleticStandard", package: "ath")]),
],
```

Swift Package Manager downloads this repository and the release's prebuilt native
library, and checks the library against the checksum in the release's `Package.swift`
([D332](../../build-history/v3.1.0/decisions.md#d332-how-the-packages-are-released)).
Nothing is compiled from Rust.

## How records look in Swift

Every record type and every part of a record is a Swift struct or enum
([D329](../../build-history/v3.1.0/decisions.md#d329-records-and-results-are-generated-swift-and-kotlin-types)):

- `CurrentRecord` is one record as stored: `recordId`, `createdAt`, `currentRevision`,
  `isDeleted`, `extensions`, and `data`.
- `RecordData` is an enum with one case for each record type. Its value is that
  type's data, such as `WorkoutSessionData`. Read it with `switch` or `if case`.
- Lists of allowed values are enums, such as `SourceType` and `PointMeasurementType`.
  They list their cases (`CaseIterable`), for pickers.
- Fields are `var`, so code changes one field of a copy and writes the copy.
- Times are text in the stored UTC form, such as `2026-11-28T16:05:07.123Z`.
- A field that holds any JSON, such as `extensions` or `suppliedFields`, is
  `JsonObject`: JSON text in a `String`.

Field names follow Swift style: `end_at` is `endAt`. [SPEC.md](../../SPEC.md) describes
every field. `currentRecordToJson` and `currentRecordFromJson` turn a record into its
stored JSON and back.

## Open the athlete's file

<!-- example: Examples/AthleticStandardExample/Records.swift#open-file -->
```swift
/// Open the athlete's file in `folder`, or create it the first time.
static func openFile(in folder: URL) throws -> Database {
    let file = folder.appendingPathComponent("athlete.ath.sqlite")
    if FileManager.default.fileExists(atPath: file.path) {
        return try Database.open(path: file.path, options: OpenDatabaseOptions())
    }
    return try Database.create(path: file.path, options: CreateDatabaseOptions())
}
```

`FileLocationAdvice.localFolder()` gives a folder in the app's own storage. Call
`close()` when the app is done with the file; committed edits are already in it.

### A file from an older version

A newer library refuses to open a file an older version wrote, with
`MigrationRequired`. The error carries the migration preview, including what the
migration means for older programs. Migrating makes a verified backup first.

<!-- example: Examples/AthleticStandardExample/Records.swift#open-outdated -->
```swift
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
```

## Add sources, readings, and workouts

A measured record names its source, so the app writes its sources first.

<!-- example: Examples/AthleticStandardExample/Records.swift#add-source -->
```swift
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
```

A reading records when the app received it (`receivedAt`), when it was measured
(`recordedAt`), and the value in its stored unit. `inputTimestamp` keeps the time
text the source itself gave; this strap gives none.

<!-- example: Examples/AthleticStandardExample/Records.swift#add-reading -->
```swift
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
```

<!-- example: Examples/AthleticStandardExample/Records.swift#add-workout -->
```swift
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
```

`writeRecords` writes every record in one change, or none of them. A record the
library refuses throws `AthleticStandardError.Invalid` with every issue.

## Read records

<!-- example: Examples/AthleticStandardExample/Records.swift#list-records -->
```swift
/// Every reading's value, oldest first. A list holds 100 records unless
/// `limit` asks for up to 10,000.
static func readings(_ database: Database) throws -> [(id: String, milliseconds: Double)] {
    let records = try database.listRecords(options: ListRecordsOptions(recordType: .pointMeasurement, limit: 10_000))
    return records.compactMap { record in
        guard case let .pointMeasurement(reading) = record.data else { return nil }
        return (record.recordId, reading.value.standardValue)
    }
}
```

`getRecord(recordId:)` reads one record, or gives `nil`. `listRecords` leaves out
deleted records unless `includeDeleted` is set.

## Change and delete records

A correction is the complete new data, with the revision the person edited. If the
record changed after the person opened it, such as on another device, the library
refuses the correction with `Stale` and changes nothing.

<!-- example: Examples/AthleticStandardExample/Records.swift#correct-record -->
```swift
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
```

<!-- example: Examples/AthleticStandardExample/Records.swift#delete-record -->
```swift
/// Delete a record. Its earlier revisions stay in the file.
static func delete(_ database: Database, _ record: CurrentRecord) throws {
    _ = try database.deleteRecord(
        deletion: DeleteRequest(recordId: record.recordId, expectedRevision: record.currentRevision, deletedBy: .athlete))
}
```

<!-- example: Examples/AthleticStandardExample/Records.swift#history -->
```swift
/// Every revision of a record, oldest first.
static func history(_ database: Database, recordID: String) throws -> [String] {
    try database.recordRevisions(recordId: recordID).map { revision in
        "revision \(revision.revision), known from \(revision.becameKnownAt)"
    }
}
```

`writeRecordChanges` writes corrections and new records in one change.

## Check a form before saving

`checkRecordData` runs the same checks as a write, without writing. Each issue has
a path to the field it is about, the desktop's code, and its message.

<!-- example: Examples/AthleticStandardExample/Records.swift#check-form -->
```swift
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
```

## Keep the app's own values

The app's own values go in a record's extensions, under a key of the app's domain
written backwards. The app writes its own `Codable` type. `setExtension` and
`extensionValue` encode and decode it, and the library checks the key and the size
limits.

<!-- example: Examples/AthleticStandardExample/AppValues.swift#app-values -->
```swift
/// How the person felt during a workout. The app owns this type; the format does not.
struct WorkoutFeeling: Codable, Equatable {
    var mood: String
    var soreness: Int
}

enum AppValues {
    /// The key is the app's domain name written backwards, then a name.
    static let feelingKey = "com.example.athlete/workout-feeling"

    /// Store the feeling on a workout, keeping the record's other app values.
    static func saveFeeling(_ feeling: WorkoutFeeling, on record: CurrentRecord, in database: Database) throws {
        var correction = RecordCorrection(
            recordId: record.recordId, expectedRevision: record.currentRevision, data: record.data,
            changedBy: .athlete, extensions: record.extensions)
        try correction.setExtension(feeling, forKey: feelingKey)
        _ = try database.correctRecord(correction: correction)
    }

    /// The feeling stored on a workout, or `nil` when there is none.
    static func feeling(on record: CurrentRecord) throws -> WorkoutFeeling? {
        try record.extensionValue(WorkoutFeeling.self, forKey: feelingKey)
    }
}
```

A correction without extensions keeps the record's extensions as they are.

## Run calculations

`apply` runs one calculation skill on one record. Its answer names the method, every
field it read, and the result.

<!-- example: Examples/AthleticStandardExample/Calculations.swift#apply -->
```swift
/// How one reading compares with the athlete's recent readings, with the
/// shipped `hrv-change` method. The answer names every field it read.
static func hrvChange(_ database: Database, readingID: String) throws -> Double? {
    let answer = try database.apply(recordId: readingID, skill: .shipped(name: "hrv-change"))
    guard case let .quantityChange(_, change, _) = answer.result else { return nil }
    return change
}
```

`calculate` runs one of the eight range calculations, such as a summary, a baseline,
or a trend. `RangeRequest` takes the options `ath calculate` takes.

<!-- example: Examples/AthleticStandardExample/Calculations.swift#range -->
```swift
/// The weekly mean of every reading, for each source. Weeks follow the time
/// zone given here, never the phone's own setting.
static func weeklyMeans(_ database: Database, timeZone: String) throws -> [(week: String, mean: Double)] {
    let request = RangeRequest(
        operation: .summary, quantity: "hrv_rmssd", recordKind: .measurement, timeZone: timeZone, group: .week)
    let receipt = try database.calculate(request: request)
    guard case let .summaries(sources) = receipt.result else { return [] }
    var weeks: [(week: String, mean: Double)] = []
    for case let .grouped(_, groups) in sources {
        weeks += groups.map { ($0.period, $0.summary.mean) }
    }
    return weeks
}
```

The same calculations run on records the app holds in memory, through a
`RecordSnapshot`. A snapshot cannot change, so several threads can calculate on it.

<!-- example: Examples/AthleticStandardExample/Calculations.swift#memory -->
```swift
/// The same calculation on records the app holds, such as records read from a
/// host. Give it the sources and the athlete profile too.
static func weeklyMeans(of records: [CurrentRecord], timeZone: String) throws -> CalculationReceipt {
    let builder = RecordSnapshotBuilder()
    _ = try builder.addRecords(records: records)
    let snapshot = try builder.finish()
    let request = RangeRequest(
        operation: .summary, quantity: "hrv_rmssd", recordKind: .measurement, timeZone: timeZone, group: .week)
    return try snapshot.calculate(request: request)
}
```

- `shippedCalculationNames()` lists the shipped calculation skills, and
  `shippedSkillText(name:)` gives one's text. `CalculationSkill.text(text:)` runs an
  edited copy.
- `applyWith(recordId:skill:parameters:)` takes the options of `ath apply --set`, such
  as a threshold method's `operation` and `end_date`.
- A snapshot does not hold device recordings. A method that reads them, such as
  `heart-rate-zones` or a threshold method, is refused from memory with a message that
  says to run it on a `Database`.
- `applyResultToJson` and `calculationReceiptToJson` give the desktop's JSON.

## Let the person pick a file

A file the person picks from iCloud Drive or another location opens through
`PickedDocument`. It copies the file into the app's storage under file coordination,
and `save()` replaces the picked file only if it still holds what was copied.

<!-- example: Examples/AthleticStandardExample/Documents.swift#picked-document -->
```swift
/// Add a reading to a file the person picked, then save it back. The library
/// edits a private copy, and saves only if nobody changed the file meanwhile.
static func addReading(toPicked url: URL, milliseconds: Double) throws -> String {
    let picked = try PickedDocument.open(documentURL: url)
    defer { try? picked.close() }
    let sourceID = try Records.sourceID(picked.database, for: Records.strap)
    let now = ISO8601DateFormatter.withMilliseconds().string(from: Date())
    _ = try Records.addReading(picked.database, sourceID: sourceID, milliseconds: milliseconds, at: now)
    do {
        try picked.save()
        return "Saved to \(url.lastPathComponent)."
    } catch is DocumentChangedElsewhere {
        // Keep the person's edit: offer to save it as a new file instead.
        return "\(url.lastPathComponent) changed on another device. Your reading is kept on this device."
    }
}
```

- `saveCopy(to:)` writes the edits to a new file, such as one the person names with
  `UIDocumentPickerViewController(forExporting:)`.
- `hasUnsavedEdits()` says whether the picked file has every local edit.
- `state` and `PickedDocument.resume(_:)` reopen the private copy, with its unsaved
  edits, after the app restarts. Keep `state` with the app's settings.
- A single-file save does not carry attachment files. Use a package export for them.

## Connect to a host

The `AthleticStandardHost` library signs in through the system browser
(`ASWebAuthenticationSession`) and keeps the token in the Keychain. It needs the
host's address, the app's registered client ID, and its registered callback address.
No `Info.plist` entry is needed: the sign-in sheet receives the callback.

<!-- example: Examples/AthleticStandardExample/HostConnection.swift#host-sign-in -->
```swift
/// Sign in through the system browser, once. Later launches reuse the saved
/// session from the Keychain.
@MainActor
static func signIn(hostURL: URL, clientID: String, redirectURI: URL, anchor: @escaping () -> ASPresentationAnchor)
    async throws -> HostClient
{
    let configuration = HostSignInConfiguration(hostURL: hostURL, clientID: clientID, redirectURI: redirectURI)
    let signIn = HostSignIn(configuration: configuration, store: KeychainTokenStore(configuration: configuration))
    if try await !signIn.isSignedIn() {
        try await signIn.signIn(browser: SystemBrowser(anchor: anchor))
    }
    return signIn.client()
}
```

Reads and writes take the same record types as the file.

<!-- example: Examples/AthleticStandardExample/HostConnection.swift#host-records -->
```swift
/// Read the person's record on the host, and add a source to it.
static func addSource(_ host: HostClient) async throws -> String {
    let athleteID: String
    if let first = try await host.athletes().first {
        athleteID = first.athleteID
    } else {
        athleteID = try await host.createAthlete(displayName: "Example athlete").athleteID
    }
    let count = try await host.records(athleteID: athleteID).count
    let source = SourceData(sourceType: .manual, dataWriter: "Example app", dataRoute: "manual_entry")
    // Keep `write` with the unsent edit. After a lost reply, send the same write
    // again: the host answers with the first result and writes nothing new.
    let write = try host.prepareRecordCreation(athleteID: athleteID, data: .source(source))
    let saved = try await host.send(write)
    return "\(count) records; saved \(saved.records.first?.recordID ?? "") at revision \(saved.databaseRevision)"
}
```

- `prepareCorrection(athleteID:record:data:)` corrects a record at the revision the
  person edited. A stale correction fails with the host code `stale`; keep the
  person's edit for review.
- `signOut()` forgets the tokens. An app that already has a session for this host can
  give `HostClient` a function that returns a current access token instead.
- [docs/hosting.md](../../docs/hosting.md) covers running a host and setting up
  sign-in.

### An app that is not a main app

The app that creates a record is its first main app and has the whole record. Any
other app the athlete signs in with has the role `app` and sees only what the athlete
approved for it
([D343](../../build-history/v3.2.0/decisions.md#d343-apps-ask-for-categories-and-a-main-app-has-the-whole-record)).
Until then, `records(athleteID:)` and the other owner calls fail with `appLimited`.

- `requestAppAccess(athleteID:access:)` asks for categories. `dataCategories()` lists
  every category with what it covers. `checkAppPermissions(permissions:)` finds a
  request the host would refuse, such as one that names a private category.
- In a main app, `apps(athleteID:)` shows what each app asked for, as `requested`.
  `approveApp(athleteID:clientID:access:confirmedRestricted:)` approves it, trimmed if
  the athlete chooses. `restrictedCategories(permissions:)` names the categories the
  athlete must confirm first; show each one's `reveals` line before they do.
- `makeMainApp(athleteID:clientID:)` gives an app the whole record.
  `removeMainApp(athleteID:clientID:)` takes it away again.
- An approved app reads with `sharedRecordsJSON(athleteID:)`, `sharedRecordJSON`,
  `sharedRecordingJSON`, `myAccess(athleteID:)`, and `freshness(athleteID:)`. It
  writes with `prepareSharedRecordCreation`, `prepareSharedCorrection`, and
  `prepareSharedDeletion`. A shared record leaves out every part the app may not see,
  so it can lack fields the full record requires. The reads return the host's JSON
  for that reason.

### Sharing, the yearly review, and guardians

A main app can manage everything the athlete shares
([D339](../../build-history/v3.2.0/decisions.md#d339-data-categories-replace-the-seven-coach-permissions)
to [D346](../../build-history/v3.2.0/decisions.md#d346-guardians)).

- `createGrantOffer(athleteID:access:coachClientID:...)` offers a coach access by data
  category. `setGrantAccess(athleteID:grantID:access:endsAt:)` narrows a grant.
- `createServiceGrant(athleteID:clientID:access:providers:...)` lets a sync service add
  measured data. `serviceGrants(athleteID:)` lists those grants.
- `accessReview(athleteID:)` shows who can see the record and when the yearly review is
  due. `completeAccessReview(athleteID:revokeGrants:disconnectApps:)` marks it done and
  removes anyone in the same call.
- `accessLog(athleteID:from:to:)` shows who read which category, and `notices(athleteID:)`
  shows what the athlete is told, such as a coach withdrawing a note.
- `createGuardianInvitation(athleteID:birthDate:)`, `acceptGuardianInvitation(code:)`,
  and `guardians(athleteID:)` set up a guardian for a young athlete. Until control
  passes, the guardian makes the sharing calls, and the athlete's own call fails with
  `guardianControl`.

## Errors

Every library call throws `AthleticStandardError`. Its `code` matches the desktop's
error code, and `detail` holds the desktop's message.

| `code` | Meaning |
|---|---|
| `invalid` | A record or value breaks the format's rules. `issues` lists each one. |
| `not_found` | No record or file with that ID or path. |
| `stale` | The record changed since the revision the edit names. Nothing changed. |
| `refused` | The call is not allowed here, such as a write to a file opened read-only. |
| `migration_required` | The file needs a migration before it opens. |
| `database`, `io` | SQLite or the file system failed. |
| `error` | Any other desktop failure. |
| `malformed_json`, `unknown_shape`, `closed` | JSON that is not JSON, an unknown shape name, or a call after `close()`. |

The host client throws `HostError` with the host's own codes, such as `stale`.

## Start an app from the example

[Examples/AthleticStandardExample](Examples/AthleticStandardExample/README.md) says how.
