package ai.athleticstandard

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
        "summary" -> RangeOperation.SUMMARY
        "baseline" -> RangeOperation.BASELINE
        "trend" -> RangeOperation.TREND
        "coverage" -> RangeOperation.COVERAGE
        "compare-sources" -> RangeOperation.COMPARE_SOURCES
        "correlation" -> RangeOperation.CORRELATION
        "workout-drift" -> RangeOperation.WORKOUT_DRIFT
        else -> RangeOperation.PROVIDER_PERIOD_SUMMARY
    }

    private fun recordKind(name: String) = when (name) {
        "measurement" -> RangeRecordKind.MEASUREMENT
        "provider-score" -> RangeRecordKind.PROVIDER_SCORE
        "provider-summary" -> RangeRecordKind.PROVIDER_SUMMARY
        else -> RangeRecordKind.SESSION_SUMMARY
    }

    private fun group(name: String) = when (name) {
        "none" -> RangeGroup.UNGROUPED
        "day" -> RangeGroup.DAY
        "week" -> RangeGroup.WEEK
        else -> RangeGroup.MONTH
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
        providerPeriodType = fields.text("provider_period_type"),
    )

    /** `ok <output>` or `error <code> <detail>` from a bundle's expected outcome. */
    private fun wanted(expected: JSONObject): String = if (expected.has("output")) {
        "ok " + expected.getString("output")
    } else {
        val error = expected.getJSONObject("error")
        "error ${error.getString("code")} ${error.getString("detail")}"
    }

    /** `ok <json>` or `error <code> <detail>`, the same for both entry points. */
    private fun outcome(body: () -> ByteArray): String = try {
        "ok " + body().decodeToString()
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
                builder.addRecords(batches.getString(index).toByteArray(Charsets.UTF_8))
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
                    memory = outcome { snapshot.calculate(range) }
                    file = outcome { database.calculate(range) }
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
            builder.addRecords("""[{"record_id":"x"}]""".toByteArray())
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
