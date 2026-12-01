package ai.athleticstandard.example

import ai.athleticstandard.Database
import ai.athleticstandard.OpenDatabaseOptions
import ai.athleticstandard.StoreTest
import ai.athleticstandard.core.InputTimestampReceipt
import ai.athleticstandard.core.MissingReason
import ai.athleticstandard.core.ReceivedAtBasis
import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.WorkoutSessionData
import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/** The example's code, which the Android guide shows, run on a temporary folder. */
@RunWith(AndroidJUnit4::class)
class ExampleTest {
    @Test
    fun theOfflineWorkRunsTwiceOnTheSameFile() {
        val folder = StoreTest.folder()
        val first = MainActivity.offlineSummary(folder)
        assertTrue(first, first.contains("1 readings, 2 sources"))
        assertTrue(first, first.contains("feeling: rested"))
        assertTrue(first, first.contains("revision 1, known from"))
        val second = MainActivity.offlineSummary(folder)
        assertTrue(second, second.contains("2 readings, 2 sources"))
    }

    @Test
    fun aStaleRenameChangesNothing() {
        val database = Records.openFile(StoreTest.folder())
        val sourceId = Records.sourceId(database, Records.typedIn)
        val workout = Records.addWorkout(database, sourceId, "Row", "2026-01-02T06:00:00.000Z", "2026-01-02T07:00:00.000Z")
        assertNotNull(Records.rename(database, workout, "Morning row"))
        // The same, older copy again: the file changed since, so it is refused.
        assertNull(Records.rename(database, workout, "Evening row"))
        val saved = (database.getRecord(workout.recordId)!!.data as RecordData.WorkoutSession).v1
        assertEquals("Morning row", saved.name)
        Records.delete(database, database.getRecord(workout.recordId)!!)
        assertTrue(database.getRecord(workout.recordId)!!.isDeleted)
        database.closeDatabase()
    }

    @Test
    fun aFormThatEndsBeforeItStartsHasAProblem() {
        val notReported = InputTimestampReceipt(
            timestampMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
            utcOffsetMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
        )
        val workout = WorkoutSessionData(
            sourceId = "01890f3e-e7d3-7cc0-88c8-000000000003",
            receivedAt = "2026-01-02T06:00:00.000Z",
            receivedAtBasis = ReceivedAtBasis.LOCAL_WRITE_TIME,
            startAt = "2026-01-02T06:00:00.000Z",
            endAt = "2026-01-02T05:00:00.000Z",
            inputStartTimestamp = notReported,
            inputEndTimestamp = notReported,
            sourceReportedSummaries = emptyList(),
        )
        assertEquals(
            listOf("end_at: Workout session end cannot precede its start"),
            Records.problems(RecordData.WorkoutSession(workout)),
        )
    }

    @Test
    fun anOlderFileIsMigratedAfterABackup() {
        val folder = StoreTest.folder()
        val file = StoreTest.fixture("outdated-2-1-0.ath.sqlite", folder)
        val database = Records.openOlderFile(file.path, folder)
        assertTrue(database.info().writable)
        database.closeDatabase()
        assertEquals(1, folder.list()!!.count { it.startsWith("before-step-") })
    }

    @Test
    fun aPickedFileGetsTheReading() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val provider = StoreTest.folder()
        Records.openFile(provider).closeDatabase()
        val document = File(provider, "athlete.ath.sqlite")
        val uri = Uri.fromFile(document)
        assertEquals("Saved to $uri.", Documents.addReading(context, uri, 58.0))
        val database = Database.open(document.path, OpenDatabaseOptions(readOnly = true))
        assertEquals(listOf(58.0), Records.readings(database).map { it.second })
        database.closeDatabase()
    }
}
