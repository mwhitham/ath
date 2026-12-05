package ai.athleticstandard

import ai.athleticstandard.core.CurrentRecord
import ai.athleticstandard.core.InputTimestampReceipt
import ai.athleticstandard.core.MissingReason
import ai.athleticstandard.core.ReceivedAtBasis
import ai.athleticstandard.core.RecordActor
import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.RecordType
import ai.athleticstandard.core.SourceData
import ai.athleticstandard.core.SourceType
import ai.athleticstandard.core.WorkoutSessionData
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.UUID

/**
 * The storage steps mobile/tests/store.rs runs, through the Android library, with the
 * generated record types (D327, D329).
 */
@RunWith(AndroidJUnit4::class)
class StoreTest {
    companion object {
        const val SOURCE_ID = "01890f3e-e7d3-7cc0-88c8-000000000003"
        const val WORKOUT_ID = "01890f3e-e7d3-7cc0-88c8-000000000064"
        const val CREATED_AT = "2026-01-02T03:04:05.678Z"

        fun folder(): File {
            val context = InstrumentationRegistry.getInstrumentation().targetContext
            return File(context.cacheDir, "athleticstandard-${UUID.randomUUID()}").apply { mkdirs() }
        }

        /** A timestamp the source did not report. */
        val notReported = InputTimestampReceipt(
            timestampMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
            utcOffsetMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
        )

        fun workoutData(endAt: String): RecordData = RecordData.WorkoutSession(
            WorkoutSessionData(
                sourceId = SOURCE_ID,
                receivedAt = CREATED_AT,
                receivedAtBasis = ReceivedAtBasis.IMPORT_TIME,
                startAt = CREATED_AT,
                endAt = endAt,
                inputStartTimestamp = notReported,
                inputEndTimestamp = notReported,
                sourceReportedSummaries = emptyList(),
            ),
        )

        fun create(file: File): Database = Database.create(
            file.path,
            CreateDatabaseOptions("01890f3e-e7d3-7cc0-88c8-0000000000aa", CREATED_AT),
        )

        fun writeWorkout(database: Database): WrittenRecords {
            val source = RecordData.Source(
                SourceData(sourceType = SourceType.WEARABLE, dataWriter = "Example Band", dataRoute = "provider_export"),
            )
            return database.writeRecords(
                listOf(
                    NewRecord(data = source, changedBy = RecordActor.Athlete, recordId = SOURCE_ID, createdAt = CREATED_AT),
                    NewRecord(
                        data = workoutData("2026-01-02T04:04:05.678Z"),
                        changedBy = RecordActor.Athlete,
                        recordId = WORKOUT_ID,
                        createdAt = CREATED_AT,
                    ),
                ),
            )
        }

        fun correctWorkout(database: Database, expectedRevision: Long, endAt: String): CorrectedRecord =
            database.correctRecord(
                RecordCorrection(
                    recordId = WORKOUT_ID,
                    expectedRevision = expectedRevision.toULong(),
                    data = workoutData(endAt),
                    changedBy = RecordActor.Athlete,
                    becameKnownAt = "2026-01-03T00:00:00.000Z",
                ),
            )

        /** The workout's end time, read through the typed record. */
        fun endAt(database: Database): String? =
            (database.getRecord(WORKOUT_ID)?.data as? RecordData.WorkoutSession)?.v1?.endAt

        /** Copy a file from the fixture bundle into the app's storage. */
        fun fixture(name: String, into: File): File {
            val assets = InstrumentationRegistry.getInstrumentation().context.assets
            val target = File(into, name.substringAfterLast('/'))
            assets.open(name).use { input -> target.outputStream().use { input.copyTo(it) } }
            return target
        }
    }

    @Test
    fun createEditCloseAndReopen() {
        val file = File(folder(), "athlete.ath.sqlite")
        val database = create(file)
        assertEquals(0uL, database.info().databaseRevision)
        assertTrue(database.info().writable)
        val written = writeWorkout(database)
        assertEquals(listOf(SOURCE_ID, WORKOUT_ID), written.records.map { it.recordId })
        assertEquals(2uL, correctWorkout(database, 1, "2026-01-02T04:30:05.678Z").record.currentRevision)
        assertEquals(2uL, database.info().databaseRevision)
        database.closeDatabase()
        assertTrue(database.isClosed())
        try {
            database.info()
            fail("a closed database answered")
        } catch (error: AthleticStandardException) {
            assertEquals("closed", error.code)
        }

        val reopened = Database.open(file.path, OpenDatabaseOptions())
        assertEquals(2uL, reopened.getRecord(WORKOUT_ID)!!.currentRevision)
        assertEquals("2026-01-02T04:30:05.678Z", endAt(reopened))
        val revisions = reopened.recordRevisions(WORKOUT_ID)
        assertEquals(listOf(1uL, 2uL), revisions.map { it.revision })
        assertEquals("2026-01-03T00:00:00.000Z", revisions.last().becameKnownAt)
        assertEquals(listOf(SOURCE_ID), reopened.listRecords(ListRecordsOptions(recordType = RecordType.SOURCE)).map { it.recordId })
        assertNull(reopened.getRecord("01890f3e-e7d3-7cc0-88c8-0000000000ff"))
        reopened.closeDatabase()
    }

    @Test
    fun aRecordChangesThroughItsTypedFields() {
        val database = create(File(folder(), "athlete.ath.sqlite"))
        writeWorkout(database)
        val current = database.getRecord(WORKOUT_ID)!!
        val workout = (current.data as RecordData.WorkoutSession).v1
        val changed = workout.copy(name = "Morning row", activityType = "rowing")
        database.correctRecord(
            RecordCorrection(
                recordId = current.recordId,
                expectedRevision = current.currentRevision,
                data = RecordData.WorkoutSession(changed),
                changedBy = RecordActor.Athlete,
            ),
        )
        val saved = (database.getRecord(WORKOUT_ID)!!.data as RecordData.WorkoutSession).v1
        assertEquals("Morning row", saved.name)
        assertEquals("rowing", saved.activityType)
        assertEquals(workout.endAt, saved.endAt)
        database.closeDatabase()
    }

    @Test
    fun staleCorrectionIsRefused() {
        val database = create(File(folder(), "athlete.ath.sqlite"))
        writeWorkout(database)
        correctWorkout(database, 1, "2026-01-02T04:30:05.678Z")
        try {
            correctWorkout(database, 1, "2026-01-02T04:45:05.678Z")
            fail("a stale correction was accepted")
        } catch (error: AthleticStandardException) {
            assertEquals("stale", error.code)
            assertEquals("Record $WORKOUT_ID is at revision 2, not expected revision 1", error.detail)
        }
        assertEquals(2uL, database.info().databaseRevision)
        database.closeDatabase()
    }

    @Test
    fun anInvalidEditReturnsTheDesktopIssues() {
        val database = create(File(folder(), "athlete.ath.sqlite"))
        writeWorkout(database)
        try {
            correctWorkout(database, 1, "2026-01-01T00:00:00.000Z")
            fail("a workout that ends before it starts was accepted")
        } catch (error: AthleticStandardException) {
            assertEquals("invalid", error.code)
            assertEquals("data.end_at: Workout session end cannot precede its start", error.detail)
            assertEquals(listOf("data.end_at"), error.issues.map { it.pathText })
        }
        // The same check runs before a write, for a form that is still open.
        try {
            checkRecordData(workoutData("2026-01-01T00:00:00.000Z"))
            fail("the check accepted a workout that ends before it starts")
        } catch (error: AthleticStandardException) {
            assertEquals("invalid", error.code)
        }
        checkRecordData(workoutData("2026-01-02T04:04:05.678Z"))
        database.closeDatabase()
    }

    @Test
    fun readOnlyOpenRefusesWrites() {
        val file = File(folder(), "athlete.ath.sqlite")
        create(file).apply { writeWorkout(this); closeDatabase() }
        val readOnly = Database.open(file.path, OpenDatabaseOptions(readOnly = true))
        assertFalse(readOnly.info().writable)
        try {
            correctWorkout(readOnly, 1, "2026-01-02T04:30:05.678Z")
            fail("a read-only database accepted a write")
        } catch (error: AthleticStandardException) {
            assertEquals("refused", error.code)
        }
        readOnly.closeDatabase()
    }

    @Test
    fun aDeletionKeepsHistory() {
        val database = create(File(folder(), "athlete.ath.sqlite"))
        writeWorkout(database)
        val deleted = database.deleteRecord(DeleteRequest(WORKOUT_ID, 1uL, RecordActor.Athlete))
        assertEquals(1uL, deleted.recordRevision)
        assertTrue(database.getRecord(WORKOUT_ID)!!.isDeleted)
        assertEquals(1uL, database.recordRevisions(WORKOUT_ID).first().revision)
        assertTrue(database.listRecords(ListRecordsOptions(recordType = RecordType.WORKOUT_SESSION)).isEmpty())
        val all = database.listRecords(ListRecordsOptions(recordType = RecordType.WORKOUT_SESSION, includeDeleted = true))
        assertEquals(listOf(WORKOUT_ID), all.map { it.recordId })
        database.closeDatabase()
    }

    @Test
    fun outdatedFileNeedsMigrationWithBackup() {
        val folder = folder()
        val file = fixture("outdated-2-1-0.ath.sqlite", folder)
        try {
            Database.open(file.path, OpenDatabaseOptions())
            fail("an outdated database opened without a migration")
        } catch (error: AthleticStandardException.MigrationRequired) {
            assertEquals("migration_required", error.code)
            assertTrue(error.preview.migrationNeeded)
            assertTrue(error.preview.plannedSteps.isNotEmpty())
        }
        val outdated = Database.open(file.path, OpenDatabaseOptions(allowOutdatedSchema = true))
        val backup = File(folder, "before-migration.ath.sqlite")
        val result = outdated.migrate(backup.path)
        assertTrue(result.migrated)
        assertEquals(backup.canonicalPath, File(result.backupPath!!).canonicalPath)
        outdated.closeDatabase()
        assertTrue(backup.exists())
        val migrated = Database.open(file.path, OpenDatabaseOptions())
        val step = FixtureBundle.suite("library").getLong("sql_schema_version").toUInt()
        assertEquals(step, migrated.info().sqlSchemaVersion)
        migrated.closeDatabase()
    }

    @Test
    fun savedCopyHoldsEditsStillInTheLog() {
        val folder = folder()
        val file = File(folder, "athlete.ath.sqlite")
        val database = create(file)
        writeWorkout(database)
        correctWorkout(database, 1, "2026-01-02T04:30:05.678Z")
        assertTrue(File(file.path + "-wal").exists())
        val saved = database.saveCopy(File(folder, "saved.ath.sqlite").path)
        assertEquals(2uL, saved.databaseRevision)
        assertEquals(fileSha256(saved.path), saved.sha256)
        assertFalse(File(saved.path + "-wal").exists())
        val copy = Database.open(saved.path, OpenDatabaseOptions(readOnly = true))
        assertEquals(2uL, copy.getRecord(WORKOUT_ID)!!.currentRevision)
        copy.closeDatabase()
        database.closeDatabase()
    }

    @Test
    fun recordsConvertToAndFromTheirJson() {
        val database = create(File(folder(), "athlete.ath.sqlite"))
        writeWorkout(database)
        val record: CurrentRecord = database.getRecord(WORKOUT_ID)!!
        val json = currentRecordToJson(record)
        assertEquals("workout_session", JSONObject(json.decodeToString()).getString("record_type"))
        assertEquals(record, currentRecordFromJson(json))
        assertEquals(record.data, recordDataFromJson(RecordType.WORKOUT_SESSION, recordDataToJson(record.data)))
        assertEquals(RecordType.WORKOUT_SESSION, recordTypeOf(record.data))
        assertEquals("workout_session", recordTypeName(RecordType.WORKOUT_SESSION))
        assertEquals(RecordType.WORKOUT_SESSION, recordTypeFromName("workout_session"))
        database.closeDatabase()
    }
}

/** An app's own values on a record (D329). */
@RunWith(AndroidJUnit4::class)
class ExtensionTest {
    private val key = "com.example.myapp/notes"

    @Test
    fun anAppValueIsWrittenAndReadBack() {
        val database = StoreTest.create(File(StoreTest.folder(), "athlete.ath.sqlite"))
        StoreTest.writeWorkout(database)
        val current = database.getRecord(StoreTest.WORKOUT_ID)!!
        assertNull(current.extension(key))

        val notes = JSONObject().put("mood", "rested").put("hours_slept", 7.5).toString()
        val correction = RecordCorrection(
            recordId = current.recordId,
            expectedRevision = current.currentRevision,
            data = current.data,
            changedBy = RecordActor.Athlete,
            extensions = current.extensions,
        ).withExtension(key, notes)
        database.correctRecord(correction)

        val saved = database.getRecord(StoreTest.WORKOUT_ID)!!
        assertEquals("rested", saved.extension(key) { JSONObject(it).getString("mood") })
        // A later correction without extensions keeps them.
        database.correctRecord(
            RecordCorrection(
                recordId = saved.recordId,
                expectedRevision = saved.currentRevision,
                data = saved.data,
                changedBy = RecordActor.Athlete,
            ),
        )
        val kept = database.getRecord(StoreTest.WORKOUT_ID)!!
        assertEquals(7.5, kept.extension(key) { JSONObject(it).getDouble("hours_slept") }!!, 0.0)
        database.closeDatabase()
    }

    @Test
    fun aKeyOutsideTheAppsOwnNameIsRefused() {
        val record = NewRecord(
            data = RecordData.Source(SourceData(SourceType.MANUAL, "Example", "manual_entry")),
            changedBy = RecordActor.Athlete,
        )
        try {
            record.withExtension("notes", "\"value\"")
            fail("a key without a domain was accepted")
        } catch (error: AthleticStandardException) {
            assertEquals("invalid", error.code)
        }
        assertNull(record.extensions)
    }
}
