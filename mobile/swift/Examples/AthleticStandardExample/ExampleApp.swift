// The runnable Swift example (D330), a starting point for an app. It works offline
// on a file in the app's own storage, adds a reading to a file the person picks,
// and, when asked, connects to an `ath-host`. `swift run AthleticStandardExample`
// runs it on a Mac; the same views run in an iPhone app. README.md in this folder
// says how to start an app from it.
//
// The work itself is in Records.swift, Calculations.swift, AppValues.swift,
// Documents.swift, and HostConnection.swift. The client ID and callback are
// placeholders. Register your own with the host's sign-in provider.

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

    /// The local file: add a reading and show what the library knows about it.
    func workOffline() {
        do {
            output = try Self.offlineSummary(in: try FileLocationAdvice.localFolder())
        } catch {
            output = "Could not work on the local file: \(error)"
        }
    }

    /// Open the file in `folder`, add a reading and a workout, and calculate on them.
    nonisolated static func offlineSummary(in folder: URL) throws -> String {
        let database = try Records.openFile(in: folder)
        defer { try? database.close() }
        let formatter = ISO8601DateFormatter.withMilliseconds()
        let now = Date()
        let reading = try Records.addReading(
            database, sourceID: try Records.sourceID(database, for: Records.strap),
            milliseconds: Double(50 + Int.random(in: 0..<15)), at: formatter.string(from: now))
        let workout = try Records.addWorkout(
            database, sourceID: try Records.sourceID(database, for: Records.typedIn), name: "Row",
            start: formatter.string(from: now.addingTimeInterval(-3600)), end: formatter.string(from: now))
        _ = try Records.rename(database, workout: workout, to: "Morning row")
        let renamed = try database.getRecord(recordId: workout.recordId) ?? workout
        try AppValues.saveFeeling(WorkoutFeeling(mood: "rested", soreness: 2), on: renamed, in: database)
        let feeling = try database.getRecord(recordId: workout.recordId).flatMap(AppValues.feeling)
        let change = try Calculations.hrvChange(database, readingID: reading.recordId)
        let weeks = try Calculations.weeklyMeans(database, timeZone: "UTC")
        return """
            Athletic Standard \(libraryVersion())
            \(try Records.readings(database).count) readings, database revision \(try database.info().databaseRevision)
            hrv-change on the newest reading: \(change.map { String($0) } ?? "not enough readings yet")
            weekly means: \(weeks.map { "\($0.week) \($0.mean)" }.joined(separator: ", "))
            workout history: \(try Records.history(database, recordID: workout.recordId).joined(separator: "; "))
            feeling: \(feeling?.mood ?? "none")
            """
    }

    func addReading(toPicked url: URL) {
        do {
            output = try Documents.addReading(toPicked: url, milliseconds: 58)
        } catch {
            output = "Could not open the file: \(error)"
        }
    }

    func connect() async {
        guard let hostURL = URL(string: hostAddress), let redirectURI = URL(string: redirect) else {
            output = "Enter the host's address first."
            return
        }
        do {
            let host = try await HostConnection.signIn(
                hostURL: hostURL, clientID: clientID, redirectURI: redirectURI, anchor: Self.window)
            let capabilities = try await host.capabilities()
            output = """
                Signed in to \(hostURL.absoluteString)
                \(capabilities.operatorDisclosure)
                \(try await HostConnection.addSource(host))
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
                Button("Add a reading to a file I pick") { example.picking = true }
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
            if case let .success(url) = result { example.addReading(toPicked: url) }
        }
        .onAppear { example.workOffline() }
    }
}
