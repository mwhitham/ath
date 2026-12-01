// Calculations on the athlete's file and on records in memory. The Android guide
// shows each `guide:` region.

package ai.athleticstandard.example

import ai.athleticstandard.CalculationSkill
import ai.athleticstandard.Database
import ai.athleticstandard.RecordSnapshotBuilder
import ai.athleticstandard.core.CalculationGroup
import ai.athleticstandard.core.CalculationOperation
import ai.athleticstandard.core.CalculationReceipt
import ai.athleticstandard.core.CalculationRecordKind
import ai.athleticstandard.core.CalculationResult
import ai.athleticstandard.core.CurrentRecord
import ai.athleticstandard.core.OneRecordResult
import ai.athleticstandard.core.RangeRequest
import ai.athleticstandard.core.SourceSummary

object Calculations {
    // guide: apply
    /**
     * How one reading compares with the athlete's recent readings, with the shipped
     * `hrv-change` method. The answer names every field it read.
     */
    fun hrvChange(database: Database, readingId: String): Double? {
        val answer = database.apply(readingId, CalculationSkill.Shipped("hrv-change"))
        return (answer.result as? OneRecordResult.QuantityChange)?.change
    }
    // end guide

    // guide: range
    /**
     * The weekly mean of every reading, for each source. Weeks follow the time zone
     * given here, never the phone's own setting.
     */
    fun weeklyMeans(database: Database, timeZone: String): List<Pair<String, Double>> {
        val request = RangeRequest(
            operation = CalculationOperation.SUMMARY,
            quantity = "hrv_rmssd",
            recordKind = CalculationRecordKind.MEASUREMENT,
            timeZone = timeZone,
            group = CalculationGroup.WEEK,
        )
        val sources = (database.calculate(request).result as? CalculationResult.Summaries)?.v1 ?: return emptyList()
        return sources.filterIsInstance<SourceSummary.Grouped>().flatMap { source ->
            source.groups.map { it.period to it.summary.mean }
        }
    }
    // end guide

    // guide: memory
    /**
     * The same calculation on records the app holds, such as records read from a
     * host. Give it the sources and the athlete profile too.
     */
    fun weeklyMeans(records: List<CurrentRecord>, timeZone: String): CalculationReceipt {
        val request = RangeRequest(
            operation = CalculationOperation.SUMMARY,
            quantity = "hrv_rmssd",
            recordKind = CalculationRecordKind.MEASUREMENT,
            timeZone = timeZone,
            group = CalculationGroup.WEEK,
        )
        return RecordSnapshotBuilder().use { builder ->
            builder.addRecords(records)
            builder.finish().use { snapshot -> snapshot.calculate(request) }
        }
    }
    // end guide
}
