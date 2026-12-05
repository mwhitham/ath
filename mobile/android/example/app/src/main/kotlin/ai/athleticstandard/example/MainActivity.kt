package ai.athleticstandard.example

import ai.athleticstandard.FileLocationAdvice
import ai.athleticstandard.ListRecordsOptions
import ai.athleticstandard.core.RecordType
import ai.athleticstandard.host.CustomTabsBrowser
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
 * The runnable Android example, a starting point for an app. It works offline on a
 * file in the app's own storage, adds a reading to a file the person picks, and, when
 * asked, connects to an `ath-host`. README.md in this folder says how to start an app
 * from it.
 *
 * The work itself is in Records.kt, Calculations.kt, AppValues.kt, Documents.kt, and
 * HostConnection.kt. The client ID and callback below are placeholders. Register your
 * own with the host's sign-in provider.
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
            addView(Button(context).apply { text = "Add a reading to a file I pick"; setOnClickListener { pickDocument() } })
            addView(hostAddress)
            addView(Button(context).apply { text = "Connect to a host"; setOnClickListener { connect() } })
            addView(output)
        }
        setContentView(ScrollView(this).apply { addView(layout) })
        thread {
            show(
                try {
                    offlineSummary(FileLocationAdvice.localFolder(this))
                } catch (error: Exception) {
                    "Could not work on the local file: ${error.message}"
                },
            )
        }
    }

    override fun onResume() {
        super.onResume()
        // The person came back from the sign-in tab without finishing.
        CustomTabsBrowser.cancelPendingSignIn()
    }

    private fun show(text: String) = runOnUiThread { output.text = text }

    private fun pickDocument() {
        startActivityForResult(
            Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "*/*"
            },
            PICK,
        )
    }

    @Deprecated("The example uses the platform result callback to avoid extra dependencies.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data ?: return
        if (requestCode != PICK || resultCode != RESULT_OK) return
        contentResolver.takePersistableUriPermission(
            uri,
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
        )
        thread {
            show(
                try {
                    Documents.addReading(this, uri, 58.0)
                } catch (error: Exception) {
                    "Could not open the file: ${error.message}"
                },
            )
        }
    }

    private fun connect() {
        val address = hostAddress.text.toString().trim()
        if (address.isEmpty()) return show("Enter the host's address first.")
        thread {
            show(
                try {
                    val host = HostConnection.signIn(this, address, CLIENT_ID, "$REDIRECT_SCHEME:/oauth/callback")
                    "Signed in to $address\n${host.capabilities().operatorDisclosure}\n${HostConnection.addSource(host)}"
                } catch (error: Exception) {
                    "Could not connect: ${error.message}"
                },
            )
        }
    }

    companion object {
        private const val PICK = 1
        private const val CLIENT_ID = "client_EXAMPLE"
        private const val REDIRECT_SCHEME = "ai.athleticstandard.example"

        /** Open the file in [folder], add a reading and a workout, and calculate on them. */
        fun offlineSummary(folder: File): String {
            val database = Records.openFile(folder)
            try {
                val now = System.currentTimeMillis()
                val reading = Records.addReading(
                    database,
                    Records.sourceId(database, Records.strap),
                    50.0 + (now / 1000) % 15,
                    Clock.at(now),
                )
                val workout = Records.addWorkout(
                    database,
                    Records.sourceId(database, Records.typedIn),
                    "Row",
                    Clock.at(now - 3_600_000),
                    Clock.at(now),
                )
                Records.rename(database, workout, "Morning row")
                val renamed = database.getRecord(workout.recordId) ?: workout
                AppValues.saveFeeling(WorkoutFeeling("rested", 2), renamed, database)
                val feeling = database.getRecord(workout.recordId)?.let(AppValues::feeling)
                val change = Calculations.hrvChange(database, reading.recordId)
                val weeks = Calculations.weeklyMeans(database, "UTC")
                val sources = database.listRecords(ListRecordsOptions(recordType = RecordType.SOURCE)).size
                return "Athletic Standard ${libraryVersion()}\n" +
                    "${Records.readings(database).size} readings, $sources sources, " +
                    "database revision ${database.info().databaseRevision}\n" +
                    "hrv-change on the newest reading: ${change ?: "not enough readings yet"}\n" +
                    "weekly means: ${weeks.joinToString { "${it.first} ${it.second}" }}\n" +
                    "workout history: ${Records.history(database, workout.recordId).joinToString("; ")}\n" +
                    "feeling: ${feeling?.mood ?: "none"}"
            } finally {
                database.closeDatabase()
            }
        }
    }
}
