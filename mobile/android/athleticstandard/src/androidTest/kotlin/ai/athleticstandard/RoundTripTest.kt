package ai.athleticstandard

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import ai.athleticstandard.core.RecordActor
import ai.athleticstandard.core.RecordData
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * The phone half of the desktop round trip (D328). `mobile/scripts/roundtrip.sh create`
 * made the desktop file with the desktop `ath`. This test edits it as a picked
 * document, closes it, resumes it, and saves it as `phone-edited.ath.sqlite` in the
 * test's additional output folder, which the Gradle run copies back to the computer.
 * `roundtrip.sh verify` then checks it with the desktop `ath`.
 */
@RunWith(AndroidJUnit4::class)
class RoundTripTest {
    @Test
    fun desktopFileEditedOnThePhone() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val facts = instrumentation.context.assets.open("roundtrip/desktop.json").use {
            JSONObject(it.readBytes().decodeToString())
        }
        val recordId = facts.getString("record_id")
        val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")
            ?.let(::File) ?: File(context.getExternalFilesDir(null), "roundtrip")
        output.mkdirs()
        val document = File(output, "phone-edited.ath.sqlite")
        document.delete()
        StoreTest.fixture("roundtrip/desktop.ath.sqlite", StoreTest.folder()).copyTo(document)

        val picked = PickedDocument.open(context, Uri.fromFile(document), StoreTest.folder())
        assertEquals(facts.getString("database_id"), picked.database.info().databaseId)
        val record = picked.database.getRecord(recordId)!!
        assertEquals(1uL, record.currentRevision)
        val measurement = (record.data as RecordData.PointMeasurement).v1
        val value = measurement.value.copy(standardValue = 63.0, inputValue = 63.0)
        picked.database.correctRecord(
            RecordCorrection(
                recordId = recordId,
                expectedRevision = record.currentRevision,
                data = RecordData.PointMeasurement(measurement.copy(value = value)),
                changedBy = RecordActor.Athlete,
            ),
        )

        // Close the working copy and resume it, as after the app restarts.
        val state = picked.state
        picked.close(removingWorkingCopy = false)
        PickedDocument.resume(context, state).use { resumed ->
            assertEquals(2uL, resumed.database.getRecord(recordId)!!.currentRevision)
            assertTrue(resumed.hasUnsavedEdits())
            val saved = resumed.save()
            assertEquals(fileSha256(document.path), saved.sha256)
        }
    }
}
