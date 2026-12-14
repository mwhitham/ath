// Records on one file in the app's own storage. The Android guide
// (docs/developers/mobile/android/) shows each `guide:` region; mobile/tests/guides.rs
// checks that the guide and this file agree.

package ai.athleticstandard.example

import ai.athleticstandard.AthleticStandardException
import ai.athleticstandard.CreateDatabaseOptions
import ai.athleticstandard.Database
import ai.athleticstandard.DeleteRequest
import ai.athleticstandard.ListRecordsOptions
import ai.athleticstandard.NewRecord
import ai.athleticstandard.OpenDatabaseOptions
import ai.athleticstandard.RecordCorrection
import ai.athleticstandard.checkRecordData
import ai.athleticstandard.core.CurrentRecord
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
import ai.athleticstandard.core.WorkoutSessionData
import ai.athleticstandard.issues
import java.io.File

object Records {
    // guide: open-file
    /** Open the athlete's file in [folder], or create it the first time. */
    fun openFile(folder: File): Database {
        val file = File(folder, "athlete.ath.sqlite")
        if (file.exists()) return Database.open(file.path, OpenDatabaseOptions())
        return Database.create(file.path, CreateDatabaseOptions())
    }
    // end guide

    // guide: open-outdated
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
    // end guide

    // guide: add-source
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
    // end guide

    // guide: add-reading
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
    // end guide

    // guide: add-workout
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
    // end guide

    // guide: list-records
    /** Every reading's value, oldest first. A list holds 100 records unless `limit` asks for up to 10,000. */
    fun readings(database: Database): List<Pair<String, Double>> =
        database.listRecords(ListRecordsOptions(recordType = RecordType.POINT_MEASUREMENT, limit = 10_000u))
            .mapNotNull { record ->
                val reading = (record.data as? RecordData.PointMeasurement)?.v1 ?: return@mapNotNull null
                record.recordId to reading.value.standardValue
            }
    // end guide

    // guide: correct-record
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
    // end guide

    // guide: delete-record
    /** Delete a record. Its earlier revisions stay in the file. */
    fun delete(database: Database, record: CurrentRecord) {
        database.deleteRecord(DeleteRequest(record.recordId, record.currentRevision, RecordActor.Athlete))
    }
    // end guide

    // guide: history
    /** Every revision of a record, oldest first. */
    fun history(database: Database, recordId: String): List<String> =
        database.recordRevisions(recordId).map { "revision ${it.revision}, known from ${it.becameKnownAt}" }
    // end guide

    // guide: check-form
    /** The problems with a form before it is saved, each with the field it is about. */
    fun problems(data: RecordData): List<String> = try {
        checkRecordData(data)
        emptyList()
    } catch (error: AthleticStandardException) {
        error.issues.map { "${it.pathText}: ${it.message}" }
    }
    // end guide
}

/** The current instant in the stored UTC form, such as `2026-11-28T16:05:07.123Z`. */
internal object Clock {
    fun at(millis: Long): String {
        val format = java.text.SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", java.util.Locale.ROOT)
        format.timeZone = java.util.TimeZone.getTimeZone("UTC")
        return format.format(java.util.Date(millis))
    }

    fun now(): String = at(System.currentTimeMillis())
}
