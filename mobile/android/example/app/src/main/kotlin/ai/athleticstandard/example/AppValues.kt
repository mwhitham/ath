// The app's own values on a record. The Android guide shows the `guide:` region.

package ai.athleticstandard.example

import ai.athleticstandard.Database
import ai.athleticstandard.RecordCorrection
import ai.athleticstandard.core.CurrentRecord
import ai.athleticstandard.core.RecordActor
import ai.athleticstandard.extension
import ai.athleticstandard.withExtension
import org.json.JSONObject

// guide: app-values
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
// end guide
