package ai.athleticstandard

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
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
        val record = JSONObject(picked.database.getRecord(recordId)!!.decodeToString())
        assertEquals(1, record.getInt("current_revision"))
        val data = record.getJSONObject("data")
        data.getJSONObject("value").put("standard_value", 63).put("input_value", 63)
        val request = JSONObject()
            .put("record_id", recordId)
            .put("expected_revision", 1)
            .put("data", data)
            .put("changed_by", JSONObject().put("author_type", "athlete"))
        picked.database.correctRecord(request.toString().toByteArray())

        // Close the working copy and resume it, as after the app restarts.
        val state = picked.state
        picked.close(removingWorkingCopy = false)
        PickedDocument.resume(context, state).use { resumed ->
            assertEquals(
                2,
                JSONObject(resumed.database.getRecord(recordId)!!.decodeToString()).getInt("current_revision"),
            )
            assertTrue(resumed.hasUnsavedEdits())
            val saved = resumed.save()
            assertEquals(fileSha256(document.path), saved.sha256)
        }
    }
}
