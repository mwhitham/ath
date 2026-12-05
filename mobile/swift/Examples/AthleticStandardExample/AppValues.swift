// The app's own values on a record. The Swift guide shows the `guide:` region.

import AthleticStandard
import Foundation

// guide: app-values
/// How the person felt during a workout. The app owns this type; the format does not.
struct WorkoutFeeling: Codable, Equatable {
    var mood: String
    var soreness: Int
}

enum AppValues {
    /// The key is the app's domain name written backwards, then a name.
    static let feelingKey = "com.example.athlete/workout-feeling"

    /// Store the feeling on a workout, keeping the record's other app values.
    static func saveFeeling(_ feeling: WorkoutFeeling, on record: CurrentRecord, in database: Database) throws {
        var correction = RecordCorrection(
            recordId: record.recordId, expectedRevision: record.currentRevision, data: record.data,
            changedBy: .athlete, extensions: record.extensions)
        try correction.setExtension(feeling, forKey: feelingKey)
        _ = try database.correctRecord(correction: correction)
    }

    /// The feeling stored on a workout, or `nil` when there is none.
    static func feeling(on record: CurrentRecord) throws -> WorkoutFeeling? {
        try record.extensionValue(WorkoutFeeling.self, forKey: feelingKey)
    }
}
// end guide
