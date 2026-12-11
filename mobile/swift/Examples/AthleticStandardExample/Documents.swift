// A file the person picked from another location, such as iCloud Drive. The Swift
// guide shows the `guide:` region.

import AthleticStandard
import Foundation

enum Documents {
    // guide: picked-document
    /// Add a reading to a file the person picked, then save it back. The library
    /// edits a private copy, and saves only if nobody changed the file meanwhile.
    static func addReading(toPicked url: URL, milliseconds: Double) throws -> String {
        let picked = try PickedDocument.open(documentURL: url)
        defer { try? picked.close() }
        let sourceID = try Records.sourceID(picked.database, for: Records.strap)
        let now = ISO8601DateFormatter.withMilliseconds().string(from: Date())
        _ = try Records.addReading(picked.database, sourceID: sourceID, milliseconds: milliseconds, at: now)
        do {
            try picked.save()
            return "Saved to \(url.lastPathComponent)."
        } catch is DocumentChangedElsewhere {
            // Keep the person's edit: offer to save it as a new file instead.
            return "\(url.lastPathComponent) changed on another device. Your reading is kept on this device."
        }
    }
    // end guide
}
