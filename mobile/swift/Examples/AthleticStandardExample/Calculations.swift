// Calculations on the athlete's file and on records in memory. The Swift guide
// shows each `guide:` region.

import AthleticStandard
import Foundation

enum Calculations {
    // guide: apply
    /// How one reading compares with the athlete's recent readings, with the
    /// shipped `hrv-change` method. The answer names every field it read.
    static func hrvChange(_ database: Database, readingID: String) throws -> Double? {
        let answer = try database.apply(recordId: readingID, skill: .shipped(name: "hrv-change"))
        guard case let .quantityChange(_, change, _) = answer.result else { return nil }
        return change
    }
    // end guide

    // guide: range
    /// The weekly mean of every reading, for each source. Weeks follow the time
    /// zone given here, never the phone's own setting.
    static func weeklyMeans(_ database: Database, timeZone: String) throws -> [(week: String, mean: Double)] {
        let request = RangeRequest(
            operation: .summary, quantity: "hrv_rmssd", recordKind: .measurement, timeZone: timeZone, group: .week)
        let receipt = try database.calculate(request: request)
        guard case let .summaries(sources) = receipt.result else { return [] }
        var weeks: [(week: String, mean: Double)] = []
        for case let .grouped(_, groups) in sources {
            weeks += groups.map { ($0.period, $0.summary.mean) }
        }
        return weeks
    }
    // end guide

    // guide: memory
    /// The same calculation on records the app holds, such as records read from a
    /// host. Give it the sources and the athlete profile too.
    static func weeklyMeans(of records: [CurrentRecord], timeZone: String) throws -> CalculationReceipt {
        let builder = RecordSnapshotBuilder()
        _ = try builder.addRecords(records: records)
        let snapshot = try builder.finish()
        let request = RangeRequest(
            operation: .summary, quantity: "hrv_rmssd", recordKind: .measurement, timeZone: timeZone, group: .week)
        return try snapshot.calculate(request: request)
    }
    // end guide
}
