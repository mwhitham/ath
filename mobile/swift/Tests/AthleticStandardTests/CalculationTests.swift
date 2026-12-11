import AthleticStandard
import Foundation
import Testing

/// Every worked calculation example and every reader case, through the Swift
/// package's memory snapshot and its database, compared with the desktop result
/// in the fixture bundle (D326, D333). A request with `expected_memory` reads
/// device recordings, so the snapshot must give exactly that refusal.
@Suite(.serialized)
struct CalculationTests {
    static func operation(_ name: String) -> CalculationOperation {
        switch name {
        case "summary": .summary
        case "baseline": .baseline
        case "trend": .trend
        case "coverage": .coverage
        case "compare-sources": .compareSources
        case "correlation": .correlation
        case "workout-drift": .workoutDrift
        default: .providerPeriodSummary
        }
    }

    static func recordKind(_ name: String) -> CalculationRecordKind {
        switch name {
        case "measurement": .measurement
        case "provider-score": .providerScore
        case "provider-summary": .providerSummary
        default: .sessionSummary
        }
    }

    static func group(_ name: String) -> CalculationGroup {
        switch name {
        case "none": .ungrouped
        case "day": .day
        case "week": .week
        default: .month
        }
    }

    static func periodType(_ name: String?) -> ProviderReportingPeriodType? {
        switch name {
        case nil: nil
        case "whoop_physiological_cycle": .whoopPhysiologicalCycle
        case "oura_activity_day": .ouraActivityDay
        case "oura_sleep_day": .ouraSleepDay
        case "oura_calendar_day": .ouraCalendarDay
        case "oura_day_unspecified": .ouraDayUnspecified
        default: .appleActivitySummaryDay
        }
    }

    static func rangeRequest(_ fields: [String: Any]) -> RangeRequest {
        RangeRequest(
            operation: operation(fields["operation"] as! String), quantity: fields["quantity"] as! String,
            recordKind: recordKind(fields["record_kind"] as! String),
            providerPeriodType: periodType(fields["provider_period_type"] as? String),
            sourceId: fields["source_id"] as? String, compareSourceId: fields["compare_source_id"] as? String,
            otherQuantity: fields["other_quantity"] as? String,
            workoutSessionId: fields["workout_session_id"] as? String, from: fields["from"] as? String,
            to: fields["to"] as? String, timeZone: fields["time_zone"] as? String,
            group: group(fields["group"] as! String))
    }

    /// `ok <output>` or `error <code> <detail>` from a bundle's expected outcome.
    static func wanted(_ expected: [String: Any]) -> String {
        if let output = expected["output"] as? String {
            return "ok " + output
        }
        let error = expected["error"] as! [String: String]
        return "error \(error["code"]!) \(error["detail"]!)"
    }

    /// `ok <json>` or `error <code> <detail>`, the same for both entry points. The
    /// typed answer is turned back into the desktop JSON, so the comparison is exact.
    static func outcome(_ body: () throws -> ApplyResult) -> String {
        do {
            return "ok " + String(decoding: applyResultToJson(result: try body()), as: UTF8.self)
        } catch let error as AthleticStandardError {
            return "error \(error.code) \(error.detail)"
        } catch {
            return "unexpected \(error)"
        }
    }

    static func outcome(_ body: () throws -> CalculationReceipt) -> String {
        do {
            return "ok " + String(decoding: calculationReceiptToJson(receipt: try body()), as: UTF8.self)
        } catch let error as AthleticStandardError {
            return "error \(error.code) \(error.detail)"
        } catch {
            return "unexpected \(error)"
        }
    }

    @Test func everyCalculationMatchesTheDesktop() throws {
        let suite = try FixtureBundle.suite("calculations")
        let cases = try #require(suite["cases"] as? [[String: Any]])
        let counts = try #require(suite["counts"] as? [String: Int])
        let folder = try StoreTests.folder()
        var requests = 0
        var memoryRefusals = 0
        var failures: [String] = []
        for (number, item) in cases.enumerated() {
            let name = item["name"] as! String
            let builder = RecordSnapshotBuilder()
            for batch in item["record_batches"] as! [String] {
                _ = try builder.addRecordsJson(records: Data(batch.utf8))
            }
            #expect(builder.recordCount() == UInt64(item["record_count"] as! Int))
            let snapshot = try builder.finish()
            let copy = folder.appendingPathComponent("case-\(number).ath.sqlite")
            try FileManager.default.copyItem(at: try FixtureBundle.file(item["database"] as! String), to: copy)
            let database = try Database.open(path: copy.path, options: OpenDatabaseOptions(readOnly: true))
            for request in item["requests"] as! [[String: Any]] {
                requests += 1
                let wanted = Self.wanted(request["expected"] as! [String: Any])
                var wantedMemory = wanted
                if let refusal = request["expected_memory"] as? [String: Any] {
                    memoryRefusals += 1
                    wantedMemory = Self.wanted(refusal)
                }
                let memory: String
                let file: String
                if request["kind"] as! String == "apply" {
                    let recordID = request["record_id"] as? String
                    let parameters = request["parameters"] as! [String: String]
                    let skillFields = request["skill"] as! [String: String]
                    let skill: CalculationSkill =
                        if let shipped = skillFields["shipped"] { .shipped(name: shipped) } else {
                            .text(text: skillFields["text"]!)
                        }
                    if let recordID, parameters.isEmpty {
                        memory = Self.outcome { try snapshot.apply(recordId: recordID, skill: skill) }
                        file = Self.outcome { try database.apply(recordId: recordID, skill: skill) }
                    } else {
                        memory = Self.outcome {
                            try snapshot.applyWith(recordId: recordID, skill: skill, parameters: parameters)
                        }
                        file = Self.outcome {
                            try database.applyWith(recordId: recordID, skill: skill, parameters: parameters)
                        }
                    }
                } else {
                    let range = Self.rangeRequest(request["request"] as! [String: Any])
                    memory = Self.outcome { try snapshot.calculate(request: range) }
                    file = Self.outcome { try database.calculate(request: range) }
                }
                if memory != wantedMemory || file != wanted {
                    failures.append("\(name): expected \(wanted.prefix(200))\n memory \(memory.prefix(200))\n file \(file.prefix(200))")
                }
            }
            try database.close()
        }
        print("calculations: \(cases.count) cases, \(requests) requests, \(memoryRefusals) need a database, \(failures.count) failed")
        #expect(cases.count == counts["cases"])
        #expect(requests == counts["requests"])
        #expect(memoryRefusals == counts["memory_refusals"])
        #expect(failures.isEmpty, "\(failures.prefix(10).joined(separator: "\n"))")
    }

    @Test func typedRecordsGiveTypedAnswers() throws {
        let database = try StoreTests.create(try StoreTests.folder().appendingPathComponent("athlete.ath.sqlite"))
        try StoreTests.writeWorkout(database)
        func reading(_ value: Double, at time: String) -> NewRecord {
            let data = PointMeasurementData(
                sourceId: StoreTests.sourceID, receivedAt: time, receivedAtBasis: .importTime, quantity: .hrvRmssd,
                recordedAt: time, inputTimestamp: StoreTests.notReported,
                value: SourceValue(
                    standardValue: value, standardUnit: "ms", inputValueMissingReason: .notProvidedBySource,
                    inputUnitMissingReason: .notProvidedBySource))
            return NewRecord(data: .pointMeasurement(data), changedBy: .athlete)
        }
        _ = try database.writeRecords(records: [
            reading(50, at: "2026-01-03T06:00:00.000Z"), reading(60, at: "2026-01-04T06:00:00.000Z"),
        ])
        let builder = RecordSnapshotBuilder()
        #expect(try builder.addRecords(records: try database.listRecords(options: ListRecordsOptions())) == 4)
        let snapshot = try builder.finish()
        let request = RangeRequest(
            operation: .summary, quantity: "hrv_rmssd", recordKind: .measurement, timeZone: "UTC", group: .ungrouped)
        let memory = try snapshot.calculate(request: request)
        let file = try database.calculate(request: request)
        #expect(memory == file)
        #expect(memory.operation == .summary)
        #expect(memory.unit == "ms")
        #expect(memory.input.recordCount == 2)
    }

    @Test func shippedSkillsAreListed() {
        let names = shippedCalculationNames()
        #expect(names.contains("hrv-change"))
        #expect(names.contains("summary"))
        #expect(!names.contains("crossfit"))
        #expect(shippedSkillText(name: "crossfit")?.contains("kind: coaching") == true)
    }

    @Test func aRefusedBatchLeavesTheBuilderAsItWas() throws {
        let builder = RecordSnapshotBuilder()
        do {
            _ = try builder.addRecordsJson(records: Data(#"[{"record_id":"x"}]"#.utf8))
            Issue.record("an invalid batch was accepted")
        } catch let error as AthleticStandardError {
            #expect(error.code == "invalid")
        }
        #expect(builder.recordCount() == 0)
        _ = try builder.finish()
        #expect(throws: AthleticStandardError.self) { try builder.finish() }
    }
}
