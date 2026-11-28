import AthleticStandard
import Foundation
import Testing

/// The phone half of the desktop round trip (D328). `mobile/scripts/roundtrip.sh
/// create` made the desktop file with the desktop `ath`. This test edits it as a
/// picked document, closes it, reopens it, and saves it. `roundtrip.sh verify` then
/// checks the saved file with the desktop `ath`.
///
/// `ATH_MOBILE_ROUNDTRIP_OUT` names the folder for the saved file. The script reads
/// `phone-edited.ath.sqlite` from it.
@Suite(.serialized)
struct RoundTripTests {
    @Test func desktopFileEditedOnThePhone() throws {
        let desktop = try FixtureBundle.file("roundtrip/desktop.ath.sqlite")
        let facts = try StoreTests.object(try Data(contentsOf: try FixtureBundle.file("roundtrip/desktop.json")))
        let recordID = try #require(facts["record_id"] as? String)
        let databaseID = try #require(facts["database_id"] as? String)
        let out = try #require(
            ProcessInfo.processInfo.environment["ATH_MOBILE_ROUNDTRIP_OUT"],
            "set ATH_MOBILE_ROUNDTRIP_OUT to the folder roundtrip.sh verify reads")
        let outFolder = URL(fileURLWithPath: out, isDirectory: true)
        try FileManager.default.createDirectory(at: outFolder, withIntermediateDirectories: true)
        let document = outFolder.appendingPathComponent("phone-edited.ath.sqlite")
        try? FileManager.default.removeItem(at: document)
        try FileManager.default.copyItem(at: desktop, to: document)

        let working = try StoreTests.folder()
        let picked = try PickedDocument.open(documentURL: document, workingFolder: working)
        #expect(try picked.database.info().databaseId == databaseID)
        var record = try StoreTests.object(try #require(try picked.database.getRecord(recordId: recordID)))
        #expect(record["current_revision"] as? Int == 1)
        var data = try #require(record["data"] as? [String: Any])
        var value = try #require(data["value"] as? [String: Any])
        value["standard_value"] = 63
        value["input_value"] = 63
        data["value"] = value
        let request: [String: Any] = [
            "record_id": recordID, "expected_revision": 1, "data": data,
            "changed_by": ["author_type": "athlete"],
        ]
        _ = try picked.database.correctRecord(request: try JSONSerialization.data(withJSONObject: request))

        // Close the working copy and resume it, as after the app restarts.
        let state = picked.state
        try picked.close(removingWorkingCopy: false)
        let resumed = try PickedDocument.resume(state)
        record = try StoreTests.object(try #require(try resumed.database.getRecord(recordId: recordID)))
        #expect(record["current_revision"] as? Int == 2)
        #expect(try resumed.hasUnsavedEdits())
        let saved = try resumed.save()
        #expect(saved.sha256 == (try fileSha256(path: document.path)))
        try resumed.close()
    }
}
