# Android guide

This guide shows how an Android app uses the Athletic Standard library. Read
[Build an iPhone or Android app](../README.md) first: it covers the choices this guide
assumes. The code below comes from the [example app](example/README.md), which is
built and tested with the library; `mobile/tests/guides.rs` checks that the two agree.

The library supports Android 7.0 (API 24) and later, on arm64-v8a phones and x86_64
emulators. It needs JDK 17 or later to build.

## Add the library

Add Maven Central to the app's repositories, and the library to its dependencies:

<!-- names the version -->
```kotlin
dependencies {
    implementation("ai.athleticstandard:athleticstandard:3.2.0")
}
```

The library's POM brings JNA, which the generated Kotlin uses to call the native
library. JNA carries native code for more ABIs than the library ships, so keep only
the library's two:

<!-- example: example/app/build.gradle.kts#abi-filters -->
```kotlin
// The library ships these two ABIs. JNA carries more, which the app leaves out.
ndk { abiFilters += setOf("arm64-v8a", "x86_64") }
```

The library carries its own shrinker rules, so a release build with R8 needs no
extra rule for it.

## How records look in Kotlin

Every record type and every part of a record is a Kotlin class
([D329](../../build-history/v3.1.0/decisions.md#d329-records-and-results-are-generated-swift-and-kotlin-types)).
The record types are in the package `ai.athleticstandard.core`; the library's calls
and its write requests are in `ai.athleticstandard`.

- `CurrentRecord` is one record as stored: `recordId`, `createdAt`, `currentRevision`,
  `isDeleted`, `extensions`, and `data`.
- `RecordData` is a sealed class with one subclass for each record type. Its `v1`
  holds that type's data, such as `WorkoutSessionData`. Read it with `when` or `as?`.
- Lists of allowed values are enum classes, such as `SourceType` and
  `PointMeasurementType`. `entries` lists them, for pickers.
- Records are data classes with `val` fields. Change one with `copy(...)`.
- Whole numbers that cannot be negative, such as revisions, are `ULong`.
- Times are text in the stored UTC form, such as `2026-11-28T16:05:07.123Z`.
- A field that holds any JSON, such as `extensions` or `suppliedFields`, is
  `JsonObject`: JSON text in a `String`.

Field names follow Kotlin style: `end_at` is `endAt`. [SPEC.md](../../SPEC.md)
describes every field. `currentRecordToJson` and `currentRecordFromJson` turn a
record into its stored JSON and back.

Native objects, such as `Database` and `RecordSnapshot`, hold memory outside the Java
heap. They are `AutoCloseable`: `close()` frees one, and `use { }` frees it at the end
of a block. `Database.closeDatabase()` closes the file itself.

## Open the athlete's file

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#open-file -->
```kotlin
/** Open the athlete's file in [folder], or create it the first time. */
fun openFile(folder: File): Database {
    val file = File(folder, "athlete.ath.sqlite")
    if (file.exists()) return Database.open(file.path, OpenDatabaseOptions())
    return Database.create(file.path, CreateDatabaseOptions())
}
```

`FileLocationAdvice.localFolder(context)` gives a folder in the app's own storage.

### A file from an older version

A newer library refuses to open a file an older version wrote, with
`AthleticStandardException.MigrationRequired`. It carries the migration preview,
including what the migration means for older programs. Migrating makes a verified
backup first.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#open-outdated -->
```kotlin
/**
 * Open a file an older version wrote. The library refuses to open it until it is
 * migrated, and migrates only after it makes a verified backup.
 */
fun openOlderFile(path: String, backupFolder: File): Database {
    try {
        return Database.open(path, OpenDatabaseOptions())
    } catch (error: AthleticStandardException.MigrationRequired) {
        // Show `error.preview.compatibilityEffect` and ask the person before going on.
        val outdated = Database.open(path, OpenDatabaseOptions(allowOutdatedSchema = true))
        val backup = File(backupFolder, "before-step-${error.preview.targetSqlSchemaVersion}.ath.sqlite")
        outdated.migrate(backup.path)
        outdated.closeDatabase()
        return Database.open(path, OpenDatabaseOptions())
    }
}
```

## Add sources, readings, and workouts

A measured record names its source, so the app writes its sources first.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#add-source -->
```kotlin
// Every measured record names the source it came from. Readings the app takes
// from a heart rate strap and workouts the person types in have different
// sources, and calculations keep them apart: values typed in never enter a
// device calculation.
val strap = SourceData(sourceType = SourceType.WEARABLE, dataWriter = "Example app", dataRoute = "bluetooth_strap")
val typedIn = SourceData(sourceType = SourceType.MANUAL, dataWriter = "Example app", dataRoute = "manual_entry")

/** The ID of [source] in the file. It is written the first time it is needed. */
fun sourceId(database: Database, source: SourceData): String {
    for (record in database.listRecords(ListRecordsOptions(recordType = RecordType.SOURCE))) {
        if ((record.data as? RecordData.Source)?.v1 == source) return record.recordId
    }
    val written = database.writeRecords(listOf(NewRecord(data = RecordData.Source(source), changedBy = RecordActor.Athlete)))
    return written.records.first().recordId
}
```

A reading records when the app received it (`receivedAt`), when it was measured
(`recordedAt`), and the value in its stored unit. `inputTimestamp` keeps the time
text the source itself gave; this strap gives none.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#add-reading -->
```kotlin
/** A morning heart rate variability reading from the strap, in milliseconds. */
fun addReading(database: Database, sourceId: String, milliseconds: Double, at: String): CurrentRecord {
    val reading = PointMeasurementData(
        sourceId = sourceId,
        receivedAt = at,
        receivedAtBasis = ReceivedAtBasis.LOCAL_WRITE_TIME,
        quantity = PointMeasurementType.HRV_RMSSD,
        recordedAt = at,
        inputTimestamp = InputTimestampReceipt(
            timestampMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
            utcOffsetMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
        ),
        value = SourceValue(standardValue = milliseconds, standardUnit = "ms", inputValue = milliseconds, inputUnit = "ms"),
    )
    val written = database.writeRecords(
        listOf(NewRecord(data = RecordData.PointMeasurement(reading), changedBy = RecordActor.Athlete)),
    )
    return written.records.first()
}
```

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#add-workout -->
```kotlin
/** A workout the person logged, from its start and end times. */
fun addWorkout(database: Database, sourceId: String, name: String, start: String, end: String): CurrentRecord {
    val notReported = InputTimestampReceipt(
        timestampMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
        utcOffsetMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
    )
    val workout = WorkoutSessionData(
        sourceId = sourceId,
        receivedAt = end,
        receivedAtBasis = ReceivedAtBasis.LOCAL_WRITE_TIME,
        startAt = start,
        endAt = end,
        inputStartTimestamp = notReported,
        inputEndTimestamp = notReported,
        name = name,
        sourceReportedSummaries = emptyList(),
    )
    val written = database.writeRecords(
        listOf(NewRecord(data = RecordData.WorkoutSession(workout), changedBy = RecordActor.Athlete)),
    )
    return written.records.first()
}
```

`writeRecords` writes every record in one change, or none of them. A record the
library refuses throws `AthleticStandardException.Invalid` with every issue.

## Read records

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#list-records -->
```kotlin
/** Every reading's value, oldest first. A list holds 100 records unless `limit` asks for up to 10,000. */
fun readings(database: Database): List<Pair<String, Double>> =
    database.listRecords(ListRecordsOptions(recordType = RecordType.POINT_MEASUREMENT, limit = 10_000u))
        .mapNotNull { record ->
            val reading = (record.data as? RecordData.PointMeasurement)?.v1 ?: return@mapNotNull null
            record.recordId to reading.value.standardValue
        }
```

`getRecord(recordId)` reads one record, or gives `null`. `listRecords` leaves out
deleted records unless `includeDeleted` is set.

## Change and delete records

A correction is the complete new data, with the revision the person edited. If the
record changed after the person opened it, such as on another device, the library
refuses the correction with `Stale` and changes nothing.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#correct-record -->
```kotlin
/**
 * Rename a workout. [record] is the copy the person edited. When the file changed
 * after they opened it, the library refuses the edit and changes nothing.
 */
fun rename(database: Database, record: CurrentRecord, name: String): CurrentRecord? {
    val workout = (record.data as? RecordData.WorkoutSession)?.v1 ?: return null
    val correction = RecordCorrection(
        recordId = record.recordId,
        expectedRevision = record.currentRevision,
        data = RecordData.WorkoutSession(workout.copy(name = name)),
        changedBy = RecordActor.Athlete,
    )
    return try {
        database.correctRecord(correction).record
    } catch (error: AthleticStandardException.Stale) {
        // Read the record again and show the person both versions.
        null
    }
}
```

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#delete-record -->
```kotlin
/** Delete a record. Its earlier revisions stay in the file. */
fun delete(database: Database, record: CurrentRecord) {
    database.deleteRecord(DeleteRequest(record.recordId, record.currentRevision, RecordActor.Athlete))
}
```

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#history -->
```kotlin
/** Every revision of a record, oldest first. */
fun history(database: Database, recordId: String): List<String> =
    database.recordRevisions(recordId).map { "revision ${it.revision}, known from ${it.becameKnownAt}" }
```

`writeRecordChanges` writes corrections and new records in one change.

## Check a form before saving

`checkRecordData` runs the same checks as a write, without writing. Each issue has a
path to the field it is about, the desktop's code, and its message.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Records.kt#check-form -->
```kotlin
/** The problems with a form before it is saved, each with the field it is about. */
fun problems(data: RecordData): List<String> = try {
    checkRecordData(data)
    emptyList()
} catch (error: AthleticStandardException) {
    error.issues.map { "${it.pathText}: ${it.message}" }
}
```

## Keep the app's own values

The app's own values go in a record's extensions, under a key of the app's domain
written backwards. The app writes its own type and turns it into JSON text with any
JSON library; the example uses Android's `org.json`. `withExtension` and `extension`
store and read the text, and the library checks the key and the size limits.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/AppValues.kt#app-values -->
```kotlin
/** How the person felt during a workout. The app owns this type; the format does not. */
data class WorkoutFeeling(val mood: String, val soreness: Int) {
    fun toJson(): String = JSONObject().put("mood", mood).put("soreness", soreness).toString()

    companion object {
        fun fromJson(text: String): WorkoutFeeling = JSONObject(text).let {
            WorkoutFeeling(it.getString("mood"), it.getInt("soreness"))
        }
    }
}

object AppValues {
    /** The key is the app's domain name written backwards, then a name. */
    const val FEELING_KEY = "com.example.athlete/workout-feeling"

    /** Store the feeling on a workout, keeping the record's other app values. */
    fun saveFeeling(feeling: WorkoutFeeling, record: CurrentRecord, database: Database) {
        val correction = RecordCorrection(
            recordId = record.recordId,
            expectedRevision = record.currentRevision,
            data = record.data,
            changedBy = RecordActor.Athlete,
            extensions = record.extensions,
        ).withExtension(FEELING_KEY, feeling.toJson())
        database.correctRecord(correction)
    }

    /** The feeling stored on a workout, or null when there is none. */
    fun feeling(record: CurrentRecord): WorkoutFeeling? = record.extension(FEELING_KEY) { WorkoutFeeling.fromJson(it) }
}
```

With kotlinx.serialization, the same calls are
`withExtension(key, Json.encodeToString(feeling))` and
`extension(key) { Json.decodeFromString<WorkoutFeeling>(it) }`. A correction without
extensions keeps the record's extensions as they are.

## Run calculations

`apply` runs one calculation skill on one record. Its answer names the method, every
field it read, and the result.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Calculations.kt#apply -->
```kotlin
/**
 * How one reading compares with the athlete's recent readings, with the shipped
 * `hrv-change` method. The answer names every field it read.
 */
fun hrvChange(database: Database, readingId: String): Double? {
    val answer = database.apply(readingId, CalculationSkill.Shipped("hrv-change"))
    return (answer.result as? OneRecordResult.QuantityChange)?.change
}
```

`calculate` runs one of the eight range calculations, such as a summary, a baseline,
or a trend. `RangeRequest` takes the options `ath calculate` takes.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Calculations.kt#range -->
```kotlin
/**
 * The weekly mean of every reading, for each source. Weeks follow the time zone
 * given here, never the phone's own setting.
 */
fun weeklyMeans(database: Database, timeZone: String): List<Pair<String, Double>> {
    val request = RangeRequest(
        operation = CalculationOperation.SUMMARY,
        quantity = "hrv_rmssd",
        recordKind = CalculationRecordKind.MEASUREMENT,
        timeZone = timeZone,
        group = CalculationGroup.WEEK,
    )
    val sources = (database.calculate(request).result as? CalculationResult.Summaries)?.v1 ?: return emptyList()
    return sources.filterIsInstance<SourceSummary.Grouped>().flatMap { source ->
        source.groups.map { it.period to it.summary.mean }
    }
}
```

The same calculations run on records the app holds in memory, through a
`RecordSnapshot`. A snapshot cannot change, so several threads can calculate on it.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Calculations.kt#memory -->
```kotlin
/**
 * The same calculation on records the app holds, such as records read from a
 * host. Give it the sources and the athlete profile too.
 */
fun weeklyMeans(records: List<CurrentRecord>, timeZone: String): CalculationReceipt {
    val request = RangeRequest(
        operation = CalculationOperation.SUMMARY,
        quantity = "hrv_rmssd",
        recordKind = CalculationRecordKind.MEASUREMENT,
        timeZone = timeZone,
        group = CalculationGroup.WEEK,
    )
    return RecordSnapshotBuilder().use { builder ->
        builder.addRecords(records)
        builder.finish().use { snapshot -> snapshot.calculate(request) }
    }
}
```

- `shippedCalculationNames()` lists the shipped calculation skills, and
  `shippedSkillText(name)` gives one's text. `CalculationSkill.Text(text)` runs an
  edited copy.
- `applyWith(recordId, skill, parameters)` takes the options of `ath apply --set`,
  such as a threshold method's `operation` and `end_date`.
- A snapshot does not hold device recordings. A method that reads them, such as
  `heart-rate-zones` or a threshold method, is refused from memory with a message that
  says to run it on a `Database`.
- `applyResultToJson` and `calculationReceiptToJson` give the desktop's JSON.

## Let the person pick a file

A file the person picks with `ACTION_OPEN_DOCUMENT`, such as one on Google Drive,
opens through `PickedDocument`. It copies the file into the app's storage, and
`save()` replaces the picked file only if it still holds what was copied.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/Documents.kt#picked-document -->
```kotlin
/**
 * Add a reading to a file the person picked, then save it back. The library edits
 * a private copy, and saves only if nobody changed the file meanwhile. Take a
 * persistable permission for [uri] first.
 */
fun addReading(context: Context, uri: Uri, milliseconds: Double): String =
    PickedDocument.open(context, uri).use { picked ->
        val sourceId = Records.sourceId(picked.database, Records.strap)
        Records.addReading(picked.database, sourceId, milliseconds, Clock.now())
        try {
            picked.save()
            "Saved to $uri."
        } catch (error: DocumentChangedElsewhereException) {
            // Keep the person's edit: offer to save it as a new file instead.
            "$uri changed on another device. Your reading is kept on this device."
        }
    }
```

- `saveCopy(target)` writes the edits to a new file, such as one the person names
  with `ACTION_CREATE_DOCUMENT`.
- `hasUnsavedEdits()` says whether the picked file has every local edit.
- `state` and `PickedDocument.resume(context, state)` reopen the private copy, with
  its unsaved edits, after the app restarts. Keep `state` with the app's settings.
- A single-file save does not carry attachment files. Use a package export for them.

## Connect to a host

The `ai.athleticstandard.host` package signs in through a Custom Tab and keeps the
token in a private file encrypted with an Android Keystore key. It needs the host's
address, the app's registered client ID, and its registered callback address.

The library declares no permission and no activity, so an app that only uses local
files gets neither. An app that connects adds the network permission:

<!-- example: example/app/src/main/AndroidManifest.xml#host-permission -->
```xml
<!-- Only "Connect to a host" uses the network. -->
<uses-permission android:name="android.permission.INTERNET" />
```

and routes its callback address to the library's redirect activity:

<!-- example: example/app/src/main/AndroidManifest.xml#host-callback -->
```xml
<!-- The sign-in callback returns here. build.gradle.kts sets redirectScheme. -->
<activity android:name="ai.athleticstandard.host.SignInRedirectActivity" android:exported="true"
    android:launchMode="singleTask">
    <intent-filter>
        <action android:name="android.intent.action.VIEW" />
        <category android:name="android.intent.category.DEFAULT" />
        <category android:name="android.intent.category.BROWSABLE" />
        <data android:scheme="${redirectScheme}" />
    </intent-filter>
</activity>
```

Call `CustomTabsBrowser.cancelPendingSignIn()` from the activity's `onResume`, for a
person who comes back without signing in.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/HostConnection.kt#host-sign-in -->
```kotlin
/**
 * Sign in through a Custom Tab, once. Later launches reuse the saved session.
 * Call it away from the main thread.
 */
fun signIn(activity: Activity, hostUrl: String, clientId: String, redirectUri: String): HostClient {
    val configuration = HostSignInConfiguration(hostUrl, clientId, redirectUri)
    val signIn = HostSignIn(configuration, KeystoreTokenStore(activity))
    if (!signIn.isSignedIn()) signIn.signIn(CustomTabsBrowser(activity))
    return signIn.client()
}
```

Reads and writes take the same record types as the file.

<!-- example: example/app/src/main/kotlin/ai/athleticstandard/example/HostConnection.kt#host-records -->
```kotlin
/** Read the person's record on the host, and add a source to it. */
fun addSource(host: HostClient): String {
    val athleteId = host.athletes().firstOrNull()?.athleteId
        ?: host.createAthlete("Example athlete").athleteId
    val count = host.records(athleteId).size
    val source = SourceData(sourceType = SourceType.MANUAL, dataWriter = "Example app", dataRoute = "manual_entry")
    // Keep `write` with the unsent edit. After a lost reply, send the same write
    // again: the host answers with the first result and writes nothing new.
    val write = host.prepareRecordCreation(athleteId, RecordData.Source(source))
    val saved = host.send(write)
    return "$count records; saved ${saved.records.first().recordId} at revision ${saved.databaseRevision}"
}
```

- `prepareCorrection(athleteId, record, data)` corrects a record at the revision the
  person edited. A stale correction fails with the host code `stale`; keep the
  person's edit for review.
- `PreparedWrite.toJson()` and `PreparedWrite.fromJson` keep an unsent write across a
  restart.
- `signOut()` forgets the tokens. An app that already has a session for this host can
  give `HostClient` a function that returns a current access token instead.
- [docs/hosting.md](../../docs/hosting.md) covers running a host and setting up
  sign-in.

### An app that is not a main app

The app that creates a record is its first main app and has the whole record. Any
other app the athlete signs in with has the role `app` and sees only what the athlete
approved for it
([D343](../../build-history/v3.2.0/decisions.md#d343-apps-ask-for-categories-and-a-main-app-has-the-whole-record)).
Until then, `records(athleteId)` and the other owner calls fail with the host code
`app_limited`.

- `requestAppAccess(athleteId, access)` asks for categories. `dataCategories()` lists
  every category with what it covers. `checkAppPermissions(permissions)` finds a
  request the host would refuse, such as one that names a private category.
- In a main app, `apps(athleteId)` shows what each app asked for, as `requested`.
  `approveApp(athleteId, clientId, access, confirmedRestricted)` approves it, trimmed
  if the athlete chooses. `restrictedCategories(permissions)` names the categories the
  athlete must confirm first; show each one's `reveals` line before they do.
- `makeMainApp(athleteId, clientId)` gives an app the whole record.
  `removeMainApp(athleteId, clientId)` takes it away again.
- An approved app reads with `sharedRecordsJson(athleteId)`, `sharedRecordJson`,
  `sharedRecordingJson`, `myAccess(athleteId)`, and `freshness(athleteId)`. It writes
  with `prepareSharedRecordCreation`, `prepareSharedCorrection`, and
  `prepareSharedDeletion`. A shared record leaves out every part the app may not see,
  so it can lack fields the full record requires. The reads return the host's JSON
  for that reason.

### Sharing, the yearly review, and guardians

A main app can manage everything the athlete shares
([D339](../../build-history/v3.2.0/decisions.md#d339-data-categories-replace-the-seven-coach-permissions)
to [D346](../../build-history/v3.2.0/decisions.md#d346-guardians)).

- `createGrantOffer(athleteId, access, coachClientId, ...)` offers a coach access by
  data category. `setGrantAccess(athleteId, grantId, access, endsAt)` narrows a grant.
- `createServiceGrant(athleteId, clientId, access, providers, ...)` lets a sync service
  add measured data. `serviceGrants(athleteId)` lists those grants.
- `accessReview(athleteId)` shows who can see the record and when the yearly review is
  due. `completeAccessReview(athleteId, revokeGrants, disconnectApps)` marks it done
  and removes anyone in the same call.
- `accessLog(athleteId, from, to)` shows who read which category, and
  `notices(athleteId)` shows what the athlete is told, such as a coach withdrawing a
  note.
- `createGuardianInvitation(athleteId, birthDate)`, `acceptGuardianInvitation(code)`,
  and `guardians(athleteId)` set up a guardian for a young athlete. Until control
  passes, the guardian makes the sharing calls, and the athlete's own call fails with
  the host code `guardian_control`.

## Errors

Every library call throws `AthleticStandardException`. Its `code` matches the
desktop's error code, and `detail` holds the desktop's message. Each code is its own
subclass, so `catch` can name one, such as `AthleticStandardException.Stale`.

| `code` | Meaning |
|---|---|
| `invalid` | A record or value breaks the format's rules. `issues` lists each one. |
| `not_found` | No record or file with that ID or path. |
| `stale` | The record changed since the revision the edit names. Nothing changed. |
| `refused` | The call is not allowed here, such as a write to a file opened read-only. |
| `migration_required` | The file needs a migration before it opens. |
| `database`, `io` | SQLite or the file system failed. |
| `error` | Any other desktop failure. |
| `malformed_json`, `unknown_shape`, `closed` | JSON that is not JSON, an unknown shape name, or a call after `closeDatabase()`. |

The host client throws `HostException` with the host's own codes, such as `stale`.

## Start an app from the example

[example](example/README.md) says how.
