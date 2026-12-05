import AthleticStandard
import Foundation

/// Reads and writes with the generated record types (D329). Each call sends the
/// same request as its JSON form, and checks the host's reply as complete records.
extension HostClient {
    /// Current records, oldest first. The host caps `limit` at its page size.
    public func records(athleteID: String, recordType: RecordType? = nil, limit: Int? = nil) async throws
        -> [CurrentRecord]
    {
        let name = recordType.map { recordTypeName(recordType: $0) }
        return try currentRecordsFromJson(json: try await recordsJSON(athleteID: athleteID, recordType: name, limit: limit))
    }

    /// One record and every retained revision, oldest first.
    public func record(athleteID: String, recordID: String) async throws -> RecordHistory {
        try recordHistoryFromJson(json: try await recordJSON(athleteID: athleteID, recordID: recordID))
    }

    /// A new record. The case of `data` names the record type. Keep the returned
    /// write until the host answers, and send it again unchanged after a lost
    /// reply (D261).
    public func prepareRecordCreation(
        athleteID: String, data: RecordData, recordID: String? = nil, attachments: [String] = [],
        idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        try prepareRecordCreation(
            athleteID: athleteID, recordType: recordTypeName(recordType: recordTypeOf(data: data)),
            data: recordDataToJson(data: data), recordID: recordID, attachments: attachments,
            idempotencyKey: idempotencyKey)
    }

    /// A correction of `record`: the complete new data, at the revision the person
    /// edited. If the record changed since, the host answers `stale` and writes
    /// nothing; keep the person's edit for review.
    public func prepareCorrection(
        athleteID: String, record: CurrentRecord, data: RecordData, idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        try prepareCorrection(
            athleteID: athleteID, recordID: record.recordId, expectedRevision: Int(record.currentRevision),
            data: recordDataToJson(data: data), idempotencyKey: idempotencyKey)
    }
}
