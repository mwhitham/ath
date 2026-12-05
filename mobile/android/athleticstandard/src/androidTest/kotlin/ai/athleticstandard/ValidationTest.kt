package ai.athleticstandard

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The checks the Rust tests in mobile/tests/validate.rs run, through the Android
 * library on a phone or emulator. The fixture bundle runs every recorded vector
 * (D333).
 */
@RunWith(AndroidJUnit4::class)
class ValidationTest {
    private val measurement = """{"record_id":"01890f3e-e7d3-7cc0-88c8-000000000064","record_type":"point_measurement","created_at":"2026-01-02T03:04:05.678Z","current_revision":1,"is_deleted":false,"data":{"source_id":"01890f3e-e7d3-7cc0-88c8-000000000003","received_at":"2026-01-02T03:04:05.678Z","received_at_basis":"import_time","quantity":"hrv_rmssd","input_timestamp":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"value":{"standard_value":42,"standard_unit":"ms","input_value_missing_reason":"not_provided_by_source","input_unit_missing_reason":"not_provided_by_source"}}}"""

    private val report = """{"record_id":"01890f3e-e7d3-7cc0-88c8-000000000065","record_type":"athlete_report","created_at":"2026-01-02T03:04:05.678Z","current_revision":1,"is_deleted":false,"data":{"report_type":"note","reported_at":"2026-01-02T03:04:05.678Z","input_reported_at":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"reported_via":"text"}}"""

    private fun issues(body: () -> ByteArray): List<ValidationIssue> {
        try {
            body()
        } catch (error: AthleticStandardException) {
            assertEquals("invalid", error.code)
            return error.issues
        }
        fail("expected an invalid record")
        return emptyList()
    }

    @Test
    fun libraryReportsItsVersion() {
        assertEquals(FixtureBundle.suite("library").getString("version"), libraryVersion())
    }

    @Test
    fun measuredRecordWithSourceIsAccepted() {
        val expected = measurement
            .replace(""""record_type":"point_measurement",""", "")
            .replace(""""is_deleted":false,""", """"is_deleted":false,"record_type":"point_measurement",""")
        assertEquals(expected, validateCurrentRecord(measurement.toByteArray()).decodeToString())
    }

    @Test
    fun measuredRecordWithoutSourceIsRefused() {
        val missing = measurement.replace(""""source_id":"01890f3e-e7d3-7cc0-88c8-000000000003",""", "")
        val found = issues { validateCurrentRecord(missing.toByteArray()) }
        assertEquals(listOf("data.source_id"), found.map { it.pathText })
        assertEquals(listOf("invalid_type"), found.map { it.code })
        assertEquals(listOf("Invalid input: expected string, received undefined"), found.map { it.message })
    }

    @Test
    fun athleteReportCannotClaimSource() {
        val claimed = report.replace(
            """"report_type":"note",""",
            """"report_type":"note","source_id":"01890f3e-e7d3-7cc0-88c8-000000000003",""",
        )
        val found = issues { validateCurrentRecord(claimed.toByteArray()) }
        assertEquals(listOf("data"), found.map { it.pathText })
        assertEquals(listOf("unrecognized_keys"), found.map { it.code })
        assertEquals(listOf("""Unrecognized key: "source_id""""), found.map { it.message })
    }

    @Test
    fun pathsKeepFieldNamesAndPositionsApart() {
        val data = """{"report_type":"note","reported_at":"2026-01-02T03:04:05.678Z","input_reported_at":{"timestamp_missing_reason":"not_provided_by_source","utc_offset_missing_reason":"not_provided_by_source"},"reported_via":"text","attachment_ids":[7]}"""
        val found = issues { validate("AthleteReportData", data.toByteArray()) }
        assertEquals(listOf(PathSegment.Field("attachment_ids"), PathSegment.Position(0uL)), found.first().path)
    }

    @Test
    fun malformedJsonAndUnknownShapesHaveTheirOwnFailures() {
        for (bytes in listOf("{".toByteArray(), byteArrayOf(0xff.toByte()))) {
            try {
                validate("CurrentRecord", bytes)
                fail("expected malformed JSON")
            } catch (error: AthleticStandardException) {
                assertEquals("malformed_json", error.code)
            }
        }
        try {
            validate("NoSuchShape", "{}".toByteArray())
            fail("expected an unknown shape")
        } catch (error: AthleticStandardException) {
            assertEquals("unknown_shape", error.code)
            assertEquals("no published shape named NoSuchShape", error.detail)
        }
    }
}
