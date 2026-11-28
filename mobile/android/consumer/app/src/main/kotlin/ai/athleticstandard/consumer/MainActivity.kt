package ai.athleticstandard.consumer

import ai.athleticstandard.CalculationSkill
import ai.athleticstandard.CreateDatabaseOptions
import ai.athleticstandard.Database
import ai.athleticstandard.FileLocationAdvice
import ai.athleticstandard.ListRecordsOptions
import ai.athleticstandard.OpenDatabaseOptions
import ai.athleticstandard.PickedDocument
import ai.athleticstandard.host.CustomTabsBrowser
import ai.athleticstandard.host.HostSignIn
import ai.athleticstandard.host.HostSignInConfiguration
import ai.athleticstandard.host.KeystoreTokenStore
import ai.athleticstandard.libraryVersion
import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.concurrent.thread

/**
 * The runnable Android example. It works offline on a file in the app's own storage,
 * opens a document the person picks, and, when asked, connects to an `ath-host`:
 * signs in through a Custom Tab, picks an owned record, reads it, and saves an edit.
 *
 * The client ID and callback below are placeholders. Register your own with the host's
 * sign-in provider (mobile/README.md).
 */
class MainActivity : Activity() {
    private lateinit var output: TextView
    private lateinit var hostAddress: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        output = TextView(this)
        hostAddress = EditText(this).apply { hint = "https://records.example.org" }
        val layout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 32, 32, 32)
            addView(TextView(context).apply { text = FileLocationAdvice.RECOMMENDATION })
            addView(Button(context).apply { text = "Open a file"; setOnClickListener { pickDocument() } })
            addView(hostAddress)
            addView(Button(context).apply { text = "Connect to a host"; setOnClickListener { connect() } })
            addView(output)
        }
        setContentView(ScrollView(this).apply { addView(layout) })
        thread { show(workOffline()) }
    }

    override fun onResume() {
        super.onResume()
        // The person came back from the sign-in tab without finishing.
        CustomTabsBrowser.cancelPendingSignIn()
    }

    private fun show(text: String) = runOnUiThread { output.text = text }

    /** A local file: create it once, add a reading, and summarize the readings. */
    private fun workOffline(): String {
        val file = File(FileLocationAdvice.localFolder(this), "example.ath.sqlite")
        val database = if (file.exists()) {
            Database.open(file.path, OpenDatabaseOptions())
        } else {
            Database.create(file.path, CreateDatabaseOptions(null, null)).also { addSource(it) }
        }
        try {
            val sources = JSONArray(database.listRecords(ListRecordsOptions("source", false, null)).decodeToString())
            val sourceId = sources.getJSONObject(0).getString("record_id")
            val at = ai.athleticstandard.consumer.Clock.now()
            val reading = JSONObject()
                .put("source_id", sourceId)
                .put("received_at", at)
                .put("received_at_basis", "local_write_time")
                .put("quantity", "hrv_rmssd")
                .put("recorded_at", at)
                .put("input_timestamp", JSONObject().put("timestamp_missing_reason", "not_provided_by_source")
                    .put("utc_offset_missing_reason", "not_provided_by_source"))
                .put("value", JSONObject().put("standard_value", 50 + (System.currentTimeMillis() / 1000) % 15)
                    .put("standard_unit", "ms").put("input_value_missing_reason", "not_provided_by_source")
                    .put("input_unit_missing_reason", "not_provided_by_source"))
            val request = JSONObject().put("inputs", JSONArray().put(JSONObject()
                .put("record_type", "point_measurement").put("data", reading)
                .put("changed_by", JSONObject().put("author_type", "athlete"))))
            database.writeRecords(request.toString().toByteArray())
            val readings = JSONArray(
                database.listRecords(ListRecordsOptions("point_measurement", false, null)).decodeToString(),
            )
            val last = readings.getJSONObject(readings.length() - 1).getString("record_id")
            val change = database.apply(last, CalculationSkill.Shipped("hrv-change")).decodeToString()
            val info = database.info()
            return "Athletic Standard ${libraryVersion()}\n${file.path}\n" +
                "database revision ${info.databaseRevision}, ${readings.length()} readings\n" +
                "hrv-change on the newest reading: $change"
        } finally {
            database.closeDatabase()
        }
    }

    private fun addSource(database: Database) {
        val source = JSONObject().put("source_type", "manual").put("data_writer", "Athletic Standard example")
            .put("data_route", "manual_entry")
        database.writeRecords(JSONObject().put("inputs", JSONArray().put(JSONObject().put("record_type", "source")
            .put("data", source).put("changed_by", JSONObject().put("author_type", "athlete")))).toString()
            .toByteArray())
    }

    private fun pickDocument() {
        startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }, PICK)
    }

    @Deprecated("The example uses the platform result callback to avoid extra dependencies.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data ?: return
        if (requestCode != PICK || resultCode != RESULT_OK) return
        contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        thread {
            show(try {
                PickedDocument.open(this, uri).use { picked ->
                    val info = picked.database.info()
                    "Opened a working copy of $uri\ndatabase ${info.databaseId}, revision ${info.databaseRevision}"
                }
            } catch (error: Exception) {
                "Could not open the document: ${error.message}"
            })
        }
    }

    /** Sign in, pick the first owned record, read it, and save an edit. */
    private fun connect() {
        val address = hostAddress.text.toString().trim()
        if (address.isEmpty()) return show("Enter the host's address first.")
        thread {
            show(try {
                val configuration = HostSignInConfiguration(address, CLIENT_ID, "$REDIRECT_SCHEME:/oauth/callback")
                val signIn = HostSignIn(configuration, KeystoreTokenStore(this))
                if (!signIn.isSignedIn()) signIn.signIn(CustomTabsBrowser(this))
                val host = signIn.client()
                val operator = host.capabilities().operatorDisclosure
                val athlete = host.athletes().firstOrNull() ?: host.createAthlete("Example athlete").let {
                    host.athletes().first()
                }
                val records = JSONObject(host.recordsJson(athlete.athleteId).decodeToString()).getJSONArray("records")
                val source = JSONObject().put("source_type", "manual").put("data_writer", "Athletic Standard example")
                    .put("data_route", "manual_entry")
                val write = host.prepareRecordCreation(athlete.athleteId, "source", source.toString().toByteArray())
                val saved = host.send(write)
                "Signed in to $address\n$operator\nrecord ${athlete.athleteId}: ${records.length()} records\n" +
                    "saved record ${saved.records.first().recordId} at database revision ${saved.databaseRevision}"
            } catch (error: Exception) {
                "Could not connect: ${error.message}"
            })
        }
    }

    companion object {
        private const val PICK = 1
        private const val CLIENT_ID = "client_EXAMPLE"
        private const val REDIRECT_SCHEME = "ai.athleticstandard.consumer"
    }
}

/** The current instant in the stored UTC form, such as `2026-11-28T16:05:07.123Z`. */
internal object Clock {
    fun now(): String {
        val format = java.text.SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", java.util.Locale.ROOT)
        format.timeZone = java.util.TimeZone.getTimeZone("UTC")
        return format.format(java.util.Date())
    }
}
