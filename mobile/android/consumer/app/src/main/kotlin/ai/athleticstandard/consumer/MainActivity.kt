package ai.athleticstandard.consumer

import ai.athleticstandard.CalculationSkill
import ai.athleticstandard.CreateDatabaseOptions
import ai.athleticstandard.Database
import ai.athleticstandard.FileLocationAdvice
import ai.athleticstandard.ListRecordsOptions
import ai.athleticstandard.NewRecord
import ai.athleticstandard.OpenDatabaseOptions
import ai.athleticstandard.PickedDocument
import ai.athleticstandard.applyResultToJson
import ai.athleticstandard.core.InputTimestampReceipt
import ai.athleticstandard.core.MissingReason
import ai.athleticstandard.core.PointMeasurementData
import ai.athleticstandard.core.PointMeasurementType
import ai.athleticstandard.core.ReceivedAtBasis
import ai.athleticstandard.core.RecordActor
import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.RecordType
import ai.athleticstandard.core.SourceData
import ai.athleticstandard.core.SourceType
import ai.athleticstandard.core.SourceValue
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

    /** A local file: create it once, add a reading, and run a shipped calculation. */
    private fun workOffline(): String {
        val file = File(FileLocationAdvice.localFolder(this), "example.ath.sqlite")
        val database = if (file.exists()) {
            Database.open(file.path, OpenDatabaseOptions())
        } else {
            Database.create(file.path, CreateDatabaseOptions()).also { addSource(it) }
        }
        try {
            val sourceId = database.listRecords(ListRecordsOptions(recordType = RecordType.SOURCE)).first().recordId
            val at = Clock.now()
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
                value = SourceValue(
                    standardValue = 50.0 + (System.currentTimeMillis() / 1000) % 15,
                    standardUnit = "ms",
                    inputValueMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
                    inputUnitMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
                ),
            )
            val written = database.writeRecords(
                listOf(NewRecord(data = RecordData.PointMeasurement(reading), changedBy = RecordActor.Athlete)),
            )
            val readings = database.listRecords(ListRecordsOptions(recordType = RecordType.POINT_MEASUREMENT))
            val change = database.apply(written.records.first().recordId, CalculationSkill.Shipped("hrv-change"))
            val info = database.info()
            return "Athletic Standard ${libraryVersion()}\n${file.path}\n" +
                "database revision ${info.databaseRevision}, ${readings.size} readings\n" +
                "hrv-change on the newest reading: ${applyResultToJson(change).decodeToString()}"
        } finally {
            database.closeDatabase()
        }
    }

    private fun addSource(database: Database) {
        val source = SourceData(
            sourceType = SourceType.MANUAL,
            dataWriter = "Athletic Standard example",
            dataRoute = "manual_entry",
        )
        database.writeRecords(listOf(NewRecord(data = RecordData.Source(source), changedBy = RecordActor.Athlete)))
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
                val records = host.records(athlete.athleteId)
                val source = SourceData(
                    sourceType = SourceType.MANUAL,
                    dataWriter = "Athletic Standard example",
                    dataRoute = "manual_entry",
                )
                val write = host.prepareRecordCreation(athlete.athleteId, RecordData.Source(source))
                val saved = host.send(write)
                "Signed in to $address\n$operator\nrecord ${athlete.athleteId}: ${records.size} records\n" +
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
