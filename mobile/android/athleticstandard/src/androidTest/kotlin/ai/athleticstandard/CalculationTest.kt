package ai.athleticstandard

import ai.athleticstandard.core.ApplyResult
import ai.athleticstandard.core.CalculationGroup
import ai.athleticstandard.core.CalculationOperation
import ai.athleticstandard.core.CalculationReceipt
import ai.athleticstandard.core.CalculationRecordKind
import ai.athleticstandard.core.MissingReason
import ai.athleticstandard.core.PointMeasurementData
import ai.athleticstandard.core.PointMeasurementType
import ai.athleticstandard.core.ProviderReportingPeriodType
import ai.athleticstandard.core.RangeRequest
import ai.athleticstandard.core.ReceivedAtBasis
import ai.athleticstandard.core.RecordActor
import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.SourceValue
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Every worked calculation example and every reader case, through the Android
 * library's memory snapshot and its database, compared with the desktop result in
 * the fixture bundle (D326, D333). A request with `expected_memory` reads device
 * recordings, so the snapshot must give exactly that refusal.
 */
@RunWith(AndroidJUnit4::class)
class CalculationTest {
    private fun operation(name: String) = when (name) {
        "summary" -> CalculationOperation.SUMMARY
        "baseline" -> CalculationOperation.BASELINE
        "trend" -> CalculationOperation.TREND
        "coverage" -> CalculationOperation.COVERAGE
        "compare-sources" -> CalculationOperation.COMPARE_SOURCES
        "correlation" -> CalculationOperation.CORRELATION
        "workout-drift" -> CalculationOperation.WORKOUT_DRIFT
        else -> CalculationOperation.PROVIDER_PERIOD_SUMMARY
    }

    private fun recordKind(name: String) = when (name) {
        "measurement" -> CalculationRecordKind.MEASUREMENT
        "provider-score" -> CalculationRecordKind.PROVIDER_SCORE
        "provider-summary" -> CalculationRecordKind.PROVIDER_SUMMARY
        else -> CalculationRecordKind.SESSION_SUMMARY
    }

    private fun group(name: String) = when (name) {
        "none" -> CalculationGroup.UNGROUPED
        "day" -> CalculationGroup.DAY
        "week" -> CalculationGroup.WEEK
        else -> CalculationGroup.MONTH
    }

    private fun periodType(name: String?) = when (name) {
        null -> null
        "whoop_physiological_cycle" -> ProviderReportingPeriodType.WHOOP_PHYSIOLOGICAL_CYCLE
        "oura_activity_day" -> ProviderReportingPeriodType.OURA_ACTIVITY_DAY
        "oura_sleep_day" -> ProviderReportingPeriodType.OURA_SLEEP_DAY
        "oura_calendar_day" -> ProviderReportingPeriodType.OURA_CALENDAR_DAY
        "oura_day_unspecified" -> ProviderReportingPeriodType.OURA_DAY_UNSPECIFIED
        else -> ProviderReportingPeriodType.APPLE_ACTIVITY_SUMMARY_DAY
    }

    private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)

    private fun rangeRequest(fields: JSONObject) = RangeRequest(
        operation = operation(fields.getString("operation")),
        quantity = fields.getString("quantity"),
        recordKind = recordKind(fields.getString("record_kind")),
        group = group(fields.getString("group")),
        from = fields.text("from"),
        to = fields.text("to"),
        timeZone = fields.text("time_zone"),
        sourceId = fields.text("source_id"),
        compareSourceId = fields.text("compare_source_id"),
        otherQuantity = fields.text("other_quantity"),
        workoutSessionId = fields.text("workout_session_id"),
        providerPeriodType = periodType(fields.text("provider_period_type")),
    )

    /** `ok <output>` or `error <code> <detail>` from a bundle's expected outcome. */
    private fun wanted(expected: JSONObject): String = if (expected.has("output")) {
        "ok " + expected.getString("output")
    } else {
        val error = expected.getJSONObject("error")
        "error ${error.getString("code")} ${error.getString("detail")}"
    }

    /**
     * `ok <json>` or `error <code> <detail>`, the same for both entry points. The typed
     * answer is turned back into the desktop JSON, so the comparison is exact.
     */
    private fun outcome(body: () -> ApplyResult): String = try {
        "ok " + applyResultToJson(body()).decodeToString()
    } catch (error: AthleticStandardException) {
        "error ${error.code} ${error.detail}"
    }

    private fun receiptOutcome(body: () -> CalculationReceipt): String = try {
        "ok " + calculationReceiptToJson(body()).decodeToString()
    } catch (error: AthleticStandardException) {
        "error ${error.code} ${error.detail}"
    }

    @Test
    fun everyCalculationMatchesTheDesktop() {
        val suite = FixtureBundle.suite("calculations")
        val cases = suite.getJSONArray("cases")
        val counts = suite.getJSONObject("counts")
        val folder = StoreTest.folder()
        var requests = 0
        var memoryRefusals = 0
        val failures = mutableListOf<String>()
        for (number in 0 until cases.length()) {
            val item = cases.getJSONObject(number)
            val name = item.getString("name")
            val builder = RecordSnapshotBuilder()
            val batches = item.getJSONArray("record_batches")
            for (index in 0 until batches.length()) {
                builder.addRecordsJson(batches.getString(index).toByteArray(Charsets.UTF_8))
            }
            assertEquals(item.getLong("record_count").toULong(), builder.recordCount())
            val snapshot = builder.finish()
            val copy = StoreTest.fixture(item.getString("database"), folder)
            val database = Database.open(copy.path, OpenDatabaseOptions(readOnly = true))
            val list = item.getJSONArray("requests")
            for (index in 0 until list.length()) {
                requests += 1
                val request = list.getJSONObject(index)
                val wanted = wanted(request.getJSONObject("expected"))
                val wantedMemory = if (request.has("expected_memory")) {
                    memoryRefusals += 1
                    wanted(request.getJSONObject("expected_memory"))
                } else {
                    wanted
                }
                val memory: String
                val file: String
                if (request.getString("kind") == "apply") {
                    val recordId = request.text("record_id")
                    val fields = request.getJSONObject("skill")
                    val skill = if (fields.has("shipped")) {
                        CalculationSkill.Shipped(fields.getString("shipped"))
                    } else {
                        CalculationSkill.Text(fields.getString("text"))
                    }
                    val given = request.getJSONObject("parameters")
                    val parameters = given.keys().asSequence().associateWith { given.getString(it) }
                    if (recordId != null && parameters.isEmpty()) {
                        memory = outcome { snapshot.apply(recordId, skill) }
                        file = outcome { database.apply(recordId, skill) }
                    } else {
                        memory = outcome { snapshot.applyWith(recordId, skill, parameters) }
                        file = outcome { database.applyWith(recordId, skill, parameters) }
                    }
                } else {
                    val range = rangeRequest(request.getJSONObject("request"))
                    memory = receiptOutcome { snapshot.calculate(range) }
                    file = receiptOutcome { database.calculate(range) }
                }
                if (memory != wantedMemory || file != wanted) {
                    failures += "$name: expected ${wanted.take(200)}\n memory ${memory.take(200)}\n file ${file.take(200)}"
                }
            }
            database.closeDatabase()
            database.close()
            snapshot.close()
            builder.close()
            File(copy.path).delete()
        }
        Log.i(
            "AthleticStandard",
            "calculations: ${cases.length()} cases, $requests requests, $memoryRefusals need a database, ${failures.size} failed",
        )
        assertEquals(counts.getInt("cases"), cases.length())
        assertEquals(counts.getInt("requests"), requests)
        assertEquals(counts.getInt("memory_refusals"), memoryRefusals)
        assertTrue(failures.take(10).joinToString("\n"), failures.isEmpty())
    }

    @Test
    fun typedRecordsGiveTypedAnswers() {
        val database = StoreTest.create(File(StoreTest.folder(), "athlete.ath.sqlite"))
        StoreTest.writeWorkout(database)
        fun reading(value: Double, time: String) = NewRecord(
            data = RecordData.PointMeasurement(
                PointMeasurementData(
                    sourceId = StoreTest.SOURCE_ID,
                    receivedAt = time,
                    receivedAtBasis = ReceivedAtBasis.IMPORT_TIME,
                    quantity = PointMeasurementType.HRV_RMSSD,
                    recordedAt = time,
                    inputTimestamp = StoreTest.notReported,
                    value = SourceValue(
                        standardValue = value,
                        standardUnit = "ms",
                        inputValueMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
                        inputUnitMissingReason = MissingReason.NOT_PROVIDED_BY_SOURCE,
                    ),
                ),
            ),
            changedBy = RecordActor.Athlete,
        )
        database.writeRecords(listOf(reading(50.0, "2026-01-03T06:00:00.000Z"), reading(60.0, "2026-01-04T06:00:00.000Z")))
        val builder = RecordSnapshotBuilder()
        assertEquals(4uL, builder.addRecords(database.listRecords(ListRecordsOptions())))
        val snapshot = builder.finish()
        val request = RangeRequest(
            operation = CalculationOperation.SUMMARY,
            quantity = "hrv_rmssd",
            recordKind = CalculationRecordKind.MEASUREMENT,
            timeZone = "UTC",
            group = CalculationGroup.UNGROUPED,
        )
        val memory = snapshot.calculate(request)
        assertEquals(memory, database.calculate(request))
        assertEquals(CalculationOperation.SUMMARY, memory.operation)
        assertEquals("ms", memory.unit)
        assertEquals(2uL, memory.input.recordCount)
        database.closeDatabase()
    }

    @Test
    fun shippedSkillsAreListed() {
        val names = shippedCalculationNames()
        assertTrue("hrv-change" in names)
        assertTrue("summary" in names)
        assertFalse("crossfit" in names)
        assertTrue(shippedSkillText("crossfit")!!.contains("kind: coaching"))
    }

    @Test
    fun aRefusedBatchLeavesTheBuilderAsItWas() {
        val builder = RecordSnapshotBuilder()
        try {
            builder.addRecordsJson("""[{"record_id":"x"}]""".toByteArray())
            fail("an invalid batch was accepted")
        } catch (error: AthleticStandardException) {
            assertEquals("invalid", error.code)
        }
        assertEquals(0uL, builder.recordCount())
        builder.finish()
        try {
            builder.finish()
            fail("a finished builder finished again")
        } catch (error: AthleticStandardException) {
            assertEquals("closed", error.code)
        }
    }
}
