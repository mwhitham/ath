// The runnable Swift example (D330). It works offline on a file in the app's own
// storage, opens a document the person picks, and, when asked, connects to an
// `ath-host`: signs in through the system browser, picks an owned record, reads it,
// and saves an edit. `swift run AthleticStandardExample` runs it on a Mac; the same
// views run in an iPhone app.
//
// The client ID and callback are placeholders. Register your own with the host's
// sign-in provider (mobile/README.md).

import AthleticStandard
import AthleticStandardHost
import AuthenticationServices
import SwiftUI
import UniformTypeIdentifiers

@main
struct ExampleApp: App {
    var body: some Scene {
        WindowGroup("Athletic Standard example") { ContentView() }
    }
}

@MainActor
final class Example: ObservableObject {
    @Published var output = ""
    @Published var hostAddress = ""
    @Published var clientID = "client_EXAMPLE"
    @Published var redirect = "ai.athleticstandard.example:/oauth/callback"
    @Published var picking = false

    /// A local file: create it once, add a reading, and run a shipped calculation.
    func workOffline() {
        do {
            let file = try FileLocationAdvice.localFolder().appendingPathComponent("example.ath.sqlite")
            let exists = FileManager.default.fileExists(atPath: file.path)
            let database =
                exists
                ? try Database.open(path: file.path, options: OpenDatabaseOptions())
                : try Database.create(path: file.path, options: CreateDatabaseOptions())
            defer { try? database.close() }
            if !exists {
                let source = SourceData(
                    sourceType: .manual, dataWriter: "Athletic Standard example", dataRoute: "manual_entry")
                _ = try database.writeRecords(records: [NewRecord(data: .source(source), changedBy: .athlete)])
            }
            let sourceID = try database.listRecords(options: ListRecordsOptions(recordType: .source)).first?.recordId ?? ""
            let now = ISO8601DateFormatter.withMilliseconds().string(from: Date())
            let reading = PointMeasurementData(
                sourceId: sourceID, receivedAt: now, receivedAtBasis: .localWriteTime, quantity: .hrvRmssd,
                recordedAt: now,
                inputTimestamp: InputTimestampReceipt(
                    timestampMissingReason: .notProvidedBySource, utcOffsetMissingReason: .notProvidedBySource),
                value: SourceValue(
                    standardValue: Double(50 + Int.random(in: 0..<15)), standardUnit: "ms",
                    inputValueMissingReason: .notProvidedBySource, inputUnitMissingReason: .notProvidedBySource))
            let written = try database.writeRecords(records: [
                NewRecord(data: .pointMeasurement(reading), changedBy: .athlete)
            ])
            let recordID = written.records.first?.recordId ?? ""
            let change = try database.apply(recordId: recordID, skill: .shipped(name: "hrv-change"))
            output = """
                Athletic Standard \(libraryVersion())
                \(file.path)
                database revision \(try database.info().databaseRevision)
                hrv-change: \(String(decoding: applyResultToJson(result: change), as: UTF8.self))
                """
        } catch {
            output = "Could not work on the local file: \(error)"
        }
    }

    func open(_ url: URL) {
        do {
            let picked = try PickedDocument.open(documentURL: url)
            let info = try picked.database.info()
            output = "Opened a working copy of \(url.lastPathComponent): database \(info.databaseId), revision \(info.databaseRevision)"
            try picked.close()
        } catch {
            output = "Could not open the document: \(error)"
        }
    }

    /// Sign in, pick the first owned record, read it, and save an edit.
    func connect() async {
        guard let hostURL = URL(string: hostAddress), let redirectURI = URL(string: redirect) else {
            output = "Enter the host's address first."
            return
        }
        let configuration = HostSignInConfiguration(hostURL: hostURL, clientID: clientID, redirectURI: redirectURI)
        let signIn = HostSignIn(configuration: configuration, store: KeychainTokenStore(configuration: configuration))
        do {
            if try await !signIn.isSignedIn() {
                try await signIn.signIn(browser: SystemBrowser(anchor: Self.window))
            }
            let host = signIn.client()
            let capabilities = try await host.capabilities()
            let athlete: String
            if let first = try await host.athletes().first {
                athlete = first.athleteID
            } else {
                athlete = try await host.createAthlete(displayName: "Example athlete").athleteID
            }
            let count = try await host.records(athleteID: athlete).count
            let source = SourceData(
                sourceType: .manual, dataWriter: "Athletic Standard example", dataRoute: "manual_entry")
            let write = try host.prepareRecordCreation(athleteID: athlete, data: .source(source))
            let saved = try await host.send(write)
            output = """
                Signed in to \(hostURL.absoluteString)
                \(capabilities.operatorDisclosure)
                record \(athlete): \(count) records
                saved record \(saved.records.first?.recordID ?? "") at database revision \(saved.databaseRevision)
                """
        } catch {
            output = "Could not connect: \(error)"
        }
    }

    static func window() -> ASPresentationAnchor {
        #if os(macOS)
            NSApplication.shared.keyWindow ?? NSWindow()
        #else
            UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
                ?? ASPresentationAnchor()
        #endif
    }
}

struct ContentView: View {
    @StateObject private var example = Example()

    var body: some View {
        Form {
            Section("This device") {
                Text(FileLocationAdvice.recommendation)
                Button("Add a reading to the local file") { example.workOffline() }
                Button("Open a file") { example.picking = true }
            }
            Section("Connect to a host") {
                TextField("https://records.example.org", text: $example.hostAddress)
                TextField("Client ID", text: $example.clientID)
                TextField("Callback address", text: $example.redirect)
                Button("Connect to a host") { Task { await example.connect() } }
            }
            Section("Result") { Text(example.output).textSelection(.enabled) }
        }
        .padding()
        .fileImporter(isPresented: $example.picking, allowedContentTypes: [.data]) { result in
            if case let .success(url) = result { example.open(url) }
        }
        .onAppear { example.workOffline() }
    }
}

extension ISO8601DateFormatter {
    /// The stored UTC form, such as `2026-11-28T16:05:07.123Z`.
    static func withMilliseconds() -> ISO8601DateFormatter {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter
    }
}
