import AthleticStandard
import Foundation
import Testing

/// A picked document worked on through a private copy (D328). A file in a separate
/// folder stands in for a document from another location.
@Suite(.serialized)
struct DocumentTests {
    /// A picked document holding the source and workout from `StoreTests`.
    static func pickedDocument() throws -> (document: URL, working: URL) {
        let provider = try StoreTests.folder()
        let document = provider.appendingPathComponent("Picked.ath.sqlite")
        let database = try StoreTests.create(provider.appendingPathComponent("seed.ath.sqlite"))
        try StoreTests.writeWorkout(database)
        _ = try database.saveCopy(destination: document.path)
        try database.close()
        return (document, try StoreTests.folder())
    }

    static func endAt(_ database: Database) throws -> String? {
        let record = try StoreTests.object(try #require(try database.getRecord(recordId: StoreTests.workoutID)))
        return (record["data"] as? [String: Any])?["end_at"] as? String
    }

    @Test func editSaveAndReopen() throws {
        let (document, working) = try Self.pickedDocument()
        let picked = try PickedDocument.open(documentURL: document, workingFolder: working)
        try StoreTests.correctWorkout(picked.database, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
        #expect(try picked.hasUnsavedEdits())
        let saved = try picked.save()
        #expect(try !picked.hasUnsavedEdits())
        #expect(saved.sha256 == (try fileSha256(path: document.path)))
        try picked.close()

        let again = try PickedDocument.open(documentURL: document, workingFolder: working)
        #expect(try Self.endAt(again.database) == "2026-01-02T04:30:05.678Z")
        try again.close()
    }

    @Test func aDocumentChangedElsewhereIsNotReplaced() throws {
        let (document, working) = try Self.pickedDocument()
        let picked = try PickedDocument.open(documentURL: document, workingFolder: working)
        try StoreTests.correctWorkout(picked.database, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
        // Another device saves its own edit to the same document.
        let other = try PickedDocument.open(documentURL: document, workingFolder: try StoreTests.folder())
        try StoreTests.correctWorkout(other.database, expectedRevision: 1, endAt: "2026-01-02T04:50:05.678Z")
        try other.save()
        try other.close()

        #expect(throws: DocumentChangedElsewhere.self) { try picked.save() }
        // The other device's edit stays in the document, and this one stays local.
        let check = try Database.open(path: document.path, options: OpenDatabaseOptions(readOnly: true))
        #expect(try Self.endAt(check) == "2026-01-02T04:50:05.678Z")
        try check.close()
        #expect(try Self.endAt(picked.database) == "2026-01-02T04:30:05.678Z")
        let copy = try StoreTests.folder().appendingPathComponent("Copy.ath.sqlite")
        let saved = try picked.saveCopy(to: copy)
        #expect(saved.databaseRevision == 2)
        try picked.close()
    }

    @Test func aFailedSaveKeepsTheLocalEdit() throws {
        let (document, working) = try Self.pickedDocument()
        let picked = try PickedDocument.open(documentURL: document, workingFolder: working)
        try StoreTests.correctWorkout(picked.database, expectedRevision: 1, endAt: "2026-01-02T04:30:05.678Z")
        let provider = document.deletingLastPathComponent()
        // The location stops accepting writes, as an offline provider does.
        try FileManager.default.setAttributes([.posixPermissions: 0o444], ofItemAtPath: document.path)
        try FileManager.default.setAttributes([.posixPermissions: 0o555], ofItemAtPath: provider.path)
        #expect(throws: (any Error).self) { try picked.save() }
        #expect(try picked.hasUnsavedEdits())
        #expect(try Self.endAt(picked.database) == "2026-01-02T04:30:05.678Z")
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: provider.path)
        try FileManager.default.setAttributes([.posixPermissions: 0o644], ofItemAtPath: document.path)
        try picked.save()
        #expect(try !picked.hasUnsavedEdits())
        try picked.close()
    }
}
