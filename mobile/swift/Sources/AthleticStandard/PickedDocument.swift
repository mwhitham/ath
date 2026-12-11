import CryptoKit
import Foundation

/// Where to keep a working file (D328).
public enum FileLocationAdvice {
    /// The wording the guide suggests showing next to the file picker.
    public static let recommendation =
        "We recommend keeping your working file on this device. Editing the same file on two devices through iCloud Drive can cause sync conflicts."

    /// A folder in the app's own storage for working files, created if needed. Files
    /// here open in place.
    public static func localFolder(fileManager: FileManager = .default) throws -> URL {
        let support = try fileManager.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        let folder = support.appendingPathComponent("AthleticStandard", isDirectory: true)
        try fileManager.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }
}

/// The picked document changed after it was copied, so saving would replace someone
/// else's edits. The local edits are still in the working copy. Save a copy instead,
/// or open the document again.
public struct DocumentChangedElsewhere: Error, CustomStringConvertible {
    public let documentURL: URL
    public var description: String {
        "\(documentURL.lastPathComponent) changed since it was opened. Your edits are kept on this device; save a copy instead."
    }
}

/// A `.ath.sqlite` document the person picked in the Files app, worked on through a
/// private copy (D328).
///
/// Opening copies the document into a working folder under file coordination and
/// records the SHA-256 of what it copied. Edits commit to the working copy through
/// `database`. `save()` writes a verified single-file copy of the database and
/// replaces the document only if the document still has the recorded content. A
/// failed save keeps every local edit; call `save()` again when the location is
/// reachable, or `saveCopy(to:)`.
///
/// Files in the app's own folders do not need this type: open them in place with
/// `Database.open`.
public final class PickedDocument: @unchecked Sendable {
    public let documentURL: URL
    public let workingURL: URL
    public let database: Database
    /// The SHA-256 of the document's content when it was copied or last saved.
    public private(set) var documentDigest: String
    /// The database revision the document last received.
    public private(set) var savedRevision: UInt64
    private let lock = NSLock()

    private init(documentURL: URL, workingURL: URL, database: Database, digest: String, revision: UInt64) {
        self.documentURL = documentURL
        self.workingURL = workingURL
        self.database = database
        self.documentDigest = digest
        self.savedRevision = revision
    }

    /// Copy the picked document into `workingFolder` and open the copy. The folder
    /// defaults to a folder in the app's own storage.
    public static func open(
        documentURL: URL, workingFolder: URL? = nil, readOnly: Bool = false
    ) throws -> PickedDocument {
        let folder = try workingFolder ?? FileLocationAdvice.localFolder()
            .appendingPathComponent("Working", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let workingURL = folder.appendingPathComponent("\(UUID().uuidString).ath.sqlite")
        let bytes = try coordinatedRead(documentURL)
        try bytes.write(to: workingURL, options: .withoutOverwriting)
        let database = try Database.open(
            path: workingURL.path,
            options: OpenDatabaseOptions(readOnly: readOnly, allowOutdatedSchema: false, expectedDatabaseId: nil))
        let revision = try database.info().databaseRevision
        return PickedDocument(
            documentURL: documentURL, workingURL: workingURL, database: database, digest: Self.digest(bytes),
            revision: revision)
    }

    /// What an app keeps to resume after it restarts: a bookmark to the document, the
    /// working copy's path, and what the document last received. Store it with the
    /// app's settings, never inside an athlete file.
    public struct State: Codable, Equatable, Sendable {
        public var documentBookmark: Data?
        public var documentPath: String
        public var workingPath: String
        public var documentDigest: String
        public var savedRevision: UInt64
    }

    public var state: State {
        State(
            documentBookmark: try? documentURL.bookmarkData(),
            documentPath: documentURL.path,
            workingPath: workingURL.path,
            documentDigest: documentDigest,
            savedRevision: savedRevision)
    }

    /// Open the working copy again from a saved `state`, with its unsaved edits.
    public static func resume(_ state: State, readOnly: Bool = false) throws -> PickedDocument {
        var documentURL = URL(fileURLWithPath: state.documentPath)
        if let bookmark = state.documentBookmark {
            var stale = false
            if let resolved = try? URL(resolvingBookmarkData: bookmark, bookmarkDataIsStale: &stale) {
                documentURL = resolved
            }
        }
        let workingURL = URL(fileURLWithPath: state.workingPath)
        let database = try Database.open(
            path: workingURL.path,
            options: OpenDatabaseOptions(readOnly: readOnly, allowOutdatedSchema: false, expectedDatabaseId: nil))
        return PickedDocument(
            documentURL: documentURL, workingURL: workingURL, database: database, digest: state.documentDigest,
            revision: state.savedRevision)
    }

    /// True when the working copy has commits the document has not received.
    public func hasUnsavedEdits() throws -> Bool {
        try database.info().databaseRevision != savedRevision
    }

    /// Save the working copy back to the picked document.
    ///
    /// Throws `DocumentChangedElsewhere` when the document's content is no longer the
    /// content this copy started from. Any other error means the location could not be
    /// written. In both cases the local edits stay in the working copy.
    @discardableResult
    public func save() throws -> SavedCopy {
        lock.lock()
        defer { lock.unlock() }
        let snapshotURL = workingURL.deletingLastPathComponent()
            .appendingPathComponent("\(UUID().uuidString).save.ath.sqlite")
        defer { try? FileManager.default.removeItem(at: snapshotURL) }
        let saved = try database.saveCopy(destination: snapshotURL.path)
        let bytes = try Data(contentsOf: snapshotURL)
        try coordinatedReplace(documentURL, with: bytes, expectedDigest: documentDigest)
        documentDigest = saved.sha256
        savedRevision = saved.databaseRevision
        return saved
    }

    /// Write a verified copy to a new document, such as one the person named with
    /// `UIDocumentPickerViewController(forExporting:)`. The picked document is not
    /// changed.
    @discardableResult
    public func saveCopy(to url: URL) throws -> SavedCopy {
        let snapshotURL = workingURL.deletingLastPathComponent()
            .appendingPathComponent("\(UUID().uuidString).copy.ath.sqlite")
        defer { try? FileManager.default.removeItem(at: snapshotURL) }
        let saved = try database.saveCopy(destination: snapshotURL.path)
        let bytes = try Data(contentsOf: snapshotURL)
        try coordinatedReplace(url, with: bytes, expectedDigest: nil)
        return saved
    }

    /// Close the database and remove the working copy. Unsaved edits are lost, so
    /// save first.
    public func close(removingWorkingCopy: Bool = true) throws {
        try database.close()
        if removingWorkingCopy {
            for suffix in ["", "-wal", "-shm"] {
                try? FileManager.default.removeItem(atPath: workingURL.path + suffix)
            }
        }
    }

    static func digest(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    private static func coordinatedRead(_ url: URL) throws -> Data {
        let accessing = url.startAccessingSecurityScopedResource()
        defer { if accessing { url.stopAccessingSecurityScopedResource() } }
        var coordinationError: NSError?
        var result: Result<Data, Error> = .failure(CocoaError(.fileReadUnknown))
        NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordinationError) { readURL in
            result = Result { try Data(contentsOf: readURL) }
        }
        if let coordinationError { throw coordinationError }
        return try result.get()
    }

    private func coordinatedReplace(_ url: URL, with bytes: Data, expectedDigest: String?) throws {
        let accessing = url.startAccessingSecurityScopedResource()
        defer { if accessing { url.stopAccessingSecurityScopedResource() } }
        var coordinationError: NSError?
        var result: Result<Void, Error> = .success(())
        NSFileCoordinator().coordinate(writingItemAt: url, options: .forReplacing, error: &coordinationError) {
            writeURL in
            result = Result {
                if let expectedDigest {
                    let current = try Data(contentsOf: writeURL)
                    if Self.digest(current) != expectedDigest {
                        throw DocumentChangedElsewhere(documentURL: url)
                    }
                }
                try bytes.write(to: writeURL, options: .atomic)
            }
        }
        if let coordinationError { throw coordinationError }
        try result.get()
    }
}
