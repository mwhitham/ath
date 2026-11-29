package ai.athleticstandard

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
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

/** The storage steps mobile/tests/store.rs runs, through the Android library (D327). */
@RunWith(AndroidJUnit4::class)
class StoreTest {
    companion object {
        const val SOURCE_ID = "01890f3e-e7d3-7cc0-88c8-000000000003"
        const val WORKOUT_ID = "01890f3e-e7d3-7cc0-88c8-000000000064"

        fun folder(): File {
            val context = InstrumentationRegistry.getInstrumentation().targetContext
            return File(context.cacheDir, "athleticstandard-${UUID.randomUUID()}").apply { mkdirs() }
        }

        fun workoutData(endAt: String) =
            """{"source_id":"$SOURCE_ID","received_at":"2026-01-02T03:04:05.678Z","received_at_basis":"import_time","start_at":"2026-01-02T03:04:05.678Z","end_at":"$endAt","input_start_timestamp":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"input_end_timestamp":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"source_reported_summaries":[]}"""

        fun create(file: File): Database = Database.create(
            file.path,
            CreateDatabaseOptions("01890f3e-e7d3-7cc0-88c8-0000000000aa", "2026-01-02T03:04:05.678Z"),
        )

        fun writeWorkout(database: Database) {
            val request = """{"inputs":[{"record_id":"$SOURCE_ID","record_type":"source","created_at":"2026-01-02T03:04:05.678Z","data":{"source_type":"wearable","data_writer":"Example Band","data_route":"provider_export"},"changed_by":{"author_type":"athlete"}},{"record_id":"$WORKOUT_ID","record_type":"workout_session","created_at":"2026-01-02T03:04:05.678Z","data":${workoutData("2026-01-02T04:04:05.678Z")},"changed_by":{"author_type":"athlete"}}]}"""
            database.writeRecords(request.toByteArray())
        }

        fun correctWorkout(database: Database, expectedRevision: Int, endAt: String): ByteArray {
            val request = """{"record_id":"$WORKOUT_ID","expected_revision":$expectedRevision,"data":${workoutData(endAt)},"changed_by":{"author_type":"athlete"},"became_known_at":"2026-01-03T00:00:00.000Z"}"""
            return database.correctRecord(request.toByteArray())
        }

        fun endAt(database: Database): String =
            JSONObject(database.getRecord(WORKOUT_ID)!!.decodeToString()).getJSONObject("data").getString("end_at")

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
        writeWorkout(database)
        correctWorkout(database, 1, "2026-01-02T04:30:05.678Z")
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
        val record = JSONObject(reopened.getRecord(WORKOUT_ID)!!.decodeToString())
        assertEquals(2, record.getInt("current_revision"))
        assertEquals("2026-01-02T04:30:05.678Z", endAt(reopened))
        assertEquals(2, JSONArray(reopened.recordRevisions(WORKOUT_ID).decodeToString()).length())
        assertNull(reopened.getRecord("01890f3e-e7d3-7cc0-88c8-0000000000ff"))
        reopened.closeDatabase()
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
    fun outdatedFileNeedsMigrationWithBackup() {
        val folder = folder()
        val file = fixture("outdated-2-1-0.ath.sqlite", folder)
        try {
            Database.open(file.path, OpenDatabaseOptions())
            fail("an outdated database opened without a migration")
        } catch (error: AthleticStandardException) {
            assertEquals("migration_required", error.code)
        }
        val outdated = Database.open(file.path, OpenDatabaseOptions(allowOutdatedSchema = true))
        val backup = File(folder, "before-migration.ath.sqlite")
        val result = JSONObject(outdated.migrate(backup.path).decodeToString())
        assertTrue(result.getBoolean("migrated"))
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
        assertEquals(2, JSONObject(copy.getRecord(WORKOUT_ID)!!.decodeToString()).getInt("current_revision"))
        copy.closeDatabase()
        database.closeDatabase()
    }
}
