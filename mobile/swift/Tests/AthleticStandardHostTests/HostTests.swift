import AthleticStandard
import AthleticStandardHost
import Foundation
import Testing

/// The host client and browser sign-in against a real `ath-host` and the test
/// sign-in provider that `mobile/scripts/host-test-env.sh` starts (D330). The
/// browser is a stand-in that loads the sign-in page without following its
/// redirect; the system browser itself needs a person, so it runs in the live
/// provider check.
struct TestEnvironment {
    let hostURL: URL
    let issuer: URL

    static func load() throws -> TestEnvironment {
        let environment = ProcessInfo.processInfo.environment
        guard let host = environment["ATH_TEST_HOST_URL"].flatMap(URL.init(string:)),
            let issuer = environment["ATH_TEST_ISSUER"].flatMap(URL.init(string:))
        else {
            throw SetupError(description: "run mobile/scripts/host-test-env.sh start and set ATH_TEST_HOST_URL and ATH_TEST_ISSUER")
        }
        return TestEnvironment(hostURL: host, issuer: issuer)
    }
}

struct SetupError: Error, CustomStringConvertible {
    let description: String
}

/// Loads the sign-in page and returns the address the provider redirects to.
final class TestBrowser: NSObject, AuthorizationBrowser, URLSessionTaskDelegate, @unchecked Sendable {
    var rewrite: (@Sendable (URL) -> URL)?

    init(rewrite: (@Sendable (URL) -> URL)? = nil) {
        self.rewrite = rewrite
    }

    func authorize(url: URL, callbackScheme: String) async throws -> URL {
        let session = URLSession(configuration: .ephemeral, delegate: self, delegateQueue: nil)
        let (_, response) = try await session.data(from: url)
        guard let location = (response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Location"),
            let callback = URL(string: location)
        else { throw SetupError(description: "the provider did not redirect") }
        #expect(callback.scheme == callbackScheme)
        return rewrite?(callback) ?? callback
    }

    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest
    ) async -> URLRequest? {
        nil
    }
}

func signIn(_ environment: TestEnvironment, client: String, person: String, store: HostTokenStore = MemoryTokenStore())
    async throws -> HostSignIn
{
    let configuration = HostSignInConfiguration(
        hostURL: environment.hostURL, clientID: client, redirectURI: URL(string: "ai.athleticstandard.test:/callback")!,
        loginHint: person)
    let signIn = HostSignIn(configuration: configuration, store: store)
    try await signIn.signIn(browser: TestBrowser())
    return signIn
}

func code(_ body: () async throws -> some Any) async -> String? {
    do {
        _ = try await body()
        return nil
    } catch let error as HostError {
        return error.code?.rawValue
    } catch {
        return "\(error)"
    }
}

let sourceData = Data(#"{"source_type":"wearable","data_writer":"Example Band","data_route":"provider_export"}"#.utf8)

@Suite(.serialized)
struct HostTests {
    @Test func signInWriteRetryAndStaleCorrection() async throws {
        let environment = try TestEnvironment.load()
        let store = MemoryTokenStore()
        let signIn = try await AthleticStandardHostTests.signIn(environment, client: "athlete-app", person: "owner-\(UUID().uuidString)", store: store)
        #expect(try await signIn.isSignedIn())
        let client = signIn.client()
        let me = try await client.me()
        #expect(me.clientID == "athlete-app")
        let created = try await client.createAthlete(displayName: "Synthetic athlete")
        #expect(try await client.athletes().map(\.athleteID).contains(created.athleteID))

        // A write sent twice, as after a lost reply, is written once.
        let write = try client.prepareRecordCreation(athleteID: created.athleteID, recordType: "source", data: sourceData)
        let first = try await client.send(write)
        let again = try await client.send(write)
        #expect(first == again)
        let sourceID = try #require(first.records.first?.recordID)

        let corrected = Data(#"{"source_type":"wearable","data_writer":"Example Band 2","data_route":"provider_export"}"#.utf8)
        let correction = try client.prepareCorrection(
            athleteID: created.athleteID, recordID: sourceID, expectedRevision: 1, data: corrected)
        let result = try await client.send(correction)
        #expect(result.records.first?.revision == 2)
        // The same edit with a new key is stale now; the app keeps the edit.
        let stale = try client.prepareCorrection(
            athleteID: created.athleteID, recordID: sourceID, expectedRevision: 1, data: corrected)
        #expect(await code { try await client.send(stale) } == "stale")
        // The same key with a different body is a conflict.
        let conflicting = PreparedWrite(
            method: write.method, path: write.path, body: corrected, idempotencyKey: write.idempotencyKey)
        #expect(await code { try await client.send(conflicting) } == "request_conflict")

        let records = try JSONSerialization.jsonObject(with: try await client.recordsJSON(athleteID: created.athleteID))
        #expect(((records as? [String: Any])?["records"] as? [Any])?.count == 1)

        // The same reads and writes with the generated record types.
        let current = try #require(try await client.records(athleteID: created.athleteID).first)
        #expect(current.recordId == sourceID)
        guard case var .source(source) = current.data else {
            Issue.record("expected a source")
            return
        }
        #expect(source.dataWriter == "Example Band 2")
        source.dataWriter = "Example Band 3"
        let typed = try client.prepareCorrection(athleteID: created.athleteID, record: current, data: .source(source))
        #expect(try await client.send(typed).records.first?.revision == 3)
        let history = try await client.record(athleteID: created.athleteID, recordID: sourceID)
        #expect(history.record.currentRevision == 3)
        #expect(history.revisions.map(\.revision) == [1, 2, 3])
        let manual = RecordData.source(
            SourceData(sourceType: .manual, dataWriter: "Example app", dataRoute: "manual_entry"))
        let added = try await client.send(try client.prepareRecordCreation(athleteID: created.athleteID, data: manual))
        let sources = try await client.records(athleteID: created.athleteID, recordType: .source)
        #expect(sources.map(\.recordId) == [sourceID, try #require(added.records.first?.recordID)])

        let changes = try await client.changes(athleteID: created.athleteID, since: 0)
        #expect(changes.changes.count == 4)
        let export = try await client.export(athleteID: created.athleteID)
        #expect(export.zip.starts(with: [0x50, 0x4b]))
    }

    @Test func anExpiredTokenIsRefreshedAndARefusedRefreshAsksForSignIn() async throws {
        let environment = try TestEnvironment.load()
        let store = MemoryTokenStore()
        let person = "refresh-\(UUID().uuidString)"
        let signIn = try await AthleticStandardHostTests.signIn(environment, client: "athlete-app", person: person, store: store)
        var tokens = try #require(try store.load())
        let firstRefresh = tokens.refreshToken
        tokens.expiresAt = Date().addingTimeInterval(-10)
        try store.save(tokens)
        _ = try await signIn.client().me()
        // The provider rotates refresh tokens, so a used one is replaced.
        let refreshed = try #require(try store.load())
        #expect(refreshed.refreshToken != nil)
        #expect(refreshed.refreshToken != firstRefresh)
        #expect(refreshed.expiresAt > Date())

        // The provider ends the person's sessions: the next refresh is refused.
        // Only this person's, so a test running at the same time keeps its own.
        var request = URLRequest(
            url: environment.issuer.appending(path: "test/revoke-refresh-tokens")
                .appending(queryItems: [URLQueryItem(name: "subject", value: person)]))
        request.httpMethod = "POST"
        _ = try await URLSession.shared.data(for: request)
        var expired = refreshed
        expired.expiresAt = Date().addingTimeInterval(-10)
        try store.save(expired)
        await #expect(throws: HostSignInError.signInRequired) { try await signIn.accessToken() }
        #expect(try await !signIn.isSignedIn())
    }

    @Test func aCancelledOrForeignCallbackIsRefused() async throws {
        let environment = try TestEnvironment.load()
        let configuration = { (hint: String) in
            HostSignInConfiguration(
                hostURL: environment.hostURL, clientID: "athlete-app",
                redirectURI: URL(string: "ai.athleticstandard.test:/callback")!, loginHint: hint)
        }
        let cancelled = HostSignIn(configuration: configuration("cancel"), store: MemoryTokenStore())
        await #expect(throws: HostSignInError.cancelled) { try await cancelled.signIn(browser: TestBrowser()) }

        let foreign = HostSignIn(configuration: configuration("person-1"), store: MemoryTokenStore())
        let otherState = TestBrowser { url in
            URL(string: url.absoluteString.replacingOccurrences(of: "state=", with: "state=x"))!
        }
        await #expect(throws: HostSignInError.stateMismatch) { try await foreign.signIn(browser: otherState) }
        let otherAddress = TestBrowser { url in
            URL(string: url.absoluteString.replacingOccurrences(of: "/callback", with: "/elsewhere"))!
        }
        await #expect(throws: HostSignInError.callbackMismatch) { try await foreign.signIn(browser: otherAddress) }
        await #expect(throws: HostSignInError.signInRequired) { try await foreign.accessToken() }
    }

    @Test func aRevokedCoachAndADisconnectedAppAreRefused() async throws {
        let environment = try TestEnvironment.load()
        let ownerName = "owner-\(UUID().uuidString)"
        let owner = try await AthleticStandardHostTests.signIn(environment, client: "athlete-app", person: ownerName).client()
        let athlete = try await owner.createAthlete(displayName: "Synthetic athlete")
        let offer = try await owner.createGrantOffer(
            athleteID: athlete.athleteID, permissions: [.readWorkoutSummaries], coachClientID: "coach-app")
        let coach = try await AthleticStandardHostTests.signIn(environment, client: "coach-app", person: "coach-\(UUID().uuidString)").client()
        let grant = try await coach.acceptGrantOffer(code: offer.code)
        #expect(try await coach.roster().map(\.athleteID) == [athlete.athleteID])
        #expect(try await coach.workoutSummaries(athleteID: athlete.athleteID).workouts.isEmpty)
        _ = try await owner.revokeGrant(athleteID: athlete.athleteID, grantID: grant.grantID)
        #expect(await code { try await coach.workoutSummaries(athleteID: athlete.athleteID) } == "not_found")

        // The owner uses a second app, then disconnects it from the first app. The
        // second app is not a main app, so its role is "app" (D343).
        let second = try await AthleticStandardHostTests.signIn(environment, client: "athlete-app-2", person: ownerName).client()
        #expect(try await second.athlete(athlete.athleteID).role == "app")
        let disconnected = try await owner.disconnectApp(athleteID: athlete.athleteID, clientID: "athlete-app-2")
        #expect(disconnected.state == "disconnected")
        #expect(await code { try await second.athlete(athlete.athleteID) } == "app_disconnected")
        _ = try await owner.connectApp(athleteID: athlete.athleteID, clientID: "athlete-app-2")
        #expect(try await second.athlete(athlete.athleteID).role == "app")
    }

    @Test func anAppWithItsOwnSessionSuppliesTheToken() async throws {
        let environment = try TestEnvironment.load()
        let store = MemoryTokenStore()
        _ = try await AthleticStandardHostTests.signIn(environment, client: "athlete-app", person: "own-\(UUID().uuidString)", store: store)
        let token = try #require(try store.load()).accessToken
        let client = HostClient(baseURL: environment.hostURL, accessToken: { token })
        #expect(try await client.me().clientID == "athlete-app")
        let refused = HostClient(baseURL: environment.hostURL, token: "not-a-token")
        #expect(await code { try await refused.me() } == "sign_in_required")
    }
}
