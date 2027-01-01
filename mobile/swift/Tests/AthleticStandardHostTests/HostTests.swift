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

/// The UTC day `days` days ago, `YYYY-MM-DD`.
func utcDay(daysAgo days: Int) -> String {
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = TimeZone(identifier: "UTC")
    formatter.dateFormat = "yyyy-MM-dd"
    return formatter.string(from: Date().addingTimeInterval(-86_400 * Double(days)))
}

/// A rowing workout from `sourceID` yesterday, inside the 90 days an approval
/// shares by default.
func workoutData(sourceID: String) -> Data {
    let day = utcDay(daysAgo: 1)
    func stamp(_ time: String) -> String {
        #"{"timestamp_text":"\#(day)T\#(time)Z","utc_offset_text":"Z","utc_offset_meaning":"meaning_not_documented","timestamp_basis":"source_offset_timestamp"}"#
    }
    return Data(
        #"{"source_id":"\#(sourceID)","received_at":"\#(day)T08:00:00.000Z","received_at_basis":"local_write_time","start_at":"\#(day)T07:00:00.000Z","end_at":"\#(day)T07:45:00.000Z","input_start_timestamp":\#(stamp("07:00:00")),"input_end_timestamp":\#(stamp("07:45:00")),"activity_type":"rowing","source_reported_summaries":[]}"#
            .utf8)
}

let reportData = Data(
    #"{"report_type":"note","reported_at":"2026-11-21T08:00:00.000Z","input_reported_at":{"timestamp_missing_reason":"not_applicable","utc_offset_missing_reason":"not_applicable"},"reported_via":"text","note":"Private words."}"#
        .utf8)

/// The record types of the current records `client` may see.
func sharedRecordTypes(_ client: HostClient, _ athleteID: String) async throws -> [String] {
    let reply = try JSONSerialization.jsonObject(with: try await client.sharedRecordsJSON(athleteID: athleteID))
    let records = (reply as? [String: Any])?["records"] as? [[String: Any]] ?? []
    return records.compactMap { $0["record_type"] as? String }
}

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

    @Test func anAppSeesAndAddsOnlyWhatTheAthleteApproved() async throws {
        let environment = try TestEnvironment.load()
        let person = "approver-\(UUID().uuidString)"
        let owner = try await AthleticStandardHostTests.signIn(environment, client: "athlete-app", person: person).client()
        let id = try await owner.createAthlete(displayName: "Synthetic athlete").athleteID
        let source = try await owner.send(
            try owner.prepareRecordCreation(athleteID: id, recordType: "source", data: sourceData))
        let sourceID = try #require(source.records.first?.recordID)
        _ = try await owner.send(
            try owner.prepareRecordCreation(athleteID: id, recordType: "workout_session", data: workoutData(sourceID: sourceID)))
        _ = try await owner.send(try owner.prepareRecordCreation(athleteID: id, recordType: "athlete_report", data: reportData))

        // An app that is not a main app sees nothing until the athlete approves it (D343).
        let tracker = try await AthleticStandardHostTests.signIn(environment, client: "tracker-app", person: person).client()
        #expect(try await tracker.athlete(id).role == "app")
        #expect(try await sharedRecordTypes(tracker, id).isEmpty)
        #expect(await code { try await tracker.recordsJSON(athleteID: id) } == "app_limited")

        let workouts = CategoryPermission(category: .completedWorkouts, detail: .summary, operations: [.read, .add, .delete])
        let recovery = CategoryPermission(category: .dailyRecovery, detail: .detail, operations: [.read])
        let cardiac = CategoryPermission(category: .cardiacMedical, detail: .summary, operations: [.read])
        #expect(throws: AthleticStandardError.self) { try checkAppPermissions(permissions: [cardiac]) }
        let asked = try await tracker.requestAppAccess(athleteID: id, access: [workouts, recovery])
        #expect(asked.requested == [workouts, recovery])
        #expect(asked.main == false)
        let pending = try await owner.apps(athleteID: id).first { $0.clientID == "tracker-app" }
        #expect(pending?.requested == [workouts, recovery])

        // Recovery readings are restricted: the athlete confirms them first.
        #expect(restrictedCategories(permissions: [workouts, recovery]) == [.dailyRecovery])
        #expect(
            await code {
                try await owner.approveApp(athleteID: id, clientID: "tracker-app", access: [workouts, recovery])
            } == "refused")
        let approved = try await owner.approveApp(
            athleteID: id, clientID: "tracker-app", access: [workouts, recovery], confirmedRestricted: [.dailyRecovery])
        #expect(approved.access?.map(\.category) == [.completedWorkouts, .dailyRecovery])

        let access = try await tracker.myAccess(athleteID: id)
        #expect(access.role == "app")
        #expect(!access.full)
        #expect(access.permissions.map(\.operations) == [[.read, .add, .delete], [.read]])
        #expect(try await sharedRecordTypes(tracker, id) == ["workout_session"])
        #expect(try await tracker.freshness(athleteID: id).categories.map(\.category).contains(.completedWorkouts))

        // It adds and deletes workouts, and nothing outside its categories.
        let added = try await tracker.send(
            try tracker.prepareSharedRecordCreation(
                athleteID: id, recordType: "workout_session", data: workoutData(sourceID: sourceID)))
        let addedID = try #require(added.records.first?.recordID)
        #expect(try await sharedRecordTypes(tracker, id) == ["workout_session", "workout_session"])
        let note = try recordDataFromJson(recordType: .athleteReport, json: reportData)
        #expect(
            await code { try await tracker.send(try tracker.prepareSharedRecordCreation(athleteID: id, data: note)) }
                == "permission_denied")
        _ = try await tracker.send(try tracker.prepareSharedDeletion(athleteID: id, recordID: addedID, expectedRevision: 1))
        #expect(try await sharedRecordTypes(tracker, id) == ["workout_session"])

        // A main app has the whole record. The last main app keeps its mark.
        #expect(try await owner.makeMainApp(athleteID: id, clientID: "tracker-app").main == true)
        #expect(try await tracker.athlete(id).role == "owner")
        #expect(try await tracker.myAccess(athleteID: id).full)
        #expect(try await owner.removeMainApp(athleteID: id, clientID: "tracker-app").main == false)
        #expect(try await tracker.athlete(id).role == "app")
        #expect(await code { try await owner.removeMainApp(athleteID: id, clientID: "athlete-app") } == "refused")
    }

    @Test func anAppApprovedAheadIsNotUsedUntilItOpensTheRecord() async throws {
        let environment = try TestEnvironment.load()
        let person = "ahead-\(UUID().uuidString)"
        let owner = try await AthleticStandardHostTests.signIn(environment, client: "athlete-app", person: person).client()
        let id = try await owner.createAthlete(displayName: "Synthetic athlete").athleteID
        _ = try await owner.makeMainApp(athleteID: id, clientID: "training-app")
        var apps = try await owner.apps(athleteID: id)
        #expect(apps.map(\.clientID) == ["athlete-app", "training-app"])
        #expect(apps.map(\.used) == [true, false])
        let training = try await AthleticStandardHostTests.signIn(environment, client: "training-app", person: person).client()
        _ = try await training.recordsJSON(athleteID: id)
        apps = try await owner.apps(athleteID: id)
        #expect(apps.map(\.used) == [true, true])
    }

    @Test func anAthleteSharesByCategoryAndReviewsWhoCanSee() async throws {
        let environment = try TestEnvironment.load()
        let capabilities = try await HostClient(baseURL: environment.hostURL, token: "").capabilities()
        #expect(capabilities.categories?.count == dataCategories().count)
        #expect(capabilities.guardianAge != nil)
        // The test host runs no connector.
        #expect(capabilities.connector == nil)

        let owner = try await AthleticStandardHostTests.signIn(
            environment, client: "athlete-app", person: "sharer-\(UUID().uuidString)"
        ).client()
        let id = try await owner.createAthlete(displayName: "Synthetic athlete").athleteID
        let source = try await owner.send(
            try owner.prepareRecordCreation(athleteID: id, recordType: "source", data: sourceData))
        let sourceID = try #require(source.records.first?.recordID)
        _ = try await owner.send(
            try owner.prepareRecordCreation(athleteID: id, recordType: "workout_session", data: workoutData(sourceID: sourceID)))

        // The athlete shares workouts and coaching notes with a coach, by category (D339).
        let workouts = CategoryPermission(category: .completedWorkouts, detail: .summary, operations: [.read])
        let notes = CategoryPermission(category: .coachingNotes, detail: .summary, operations: [.read, .add, .change])
        let offer = try await owner.createGrantOffer(
            athleteID: id, access: [workouts, notes], coachClientID: "coach-app", coachLabel: "Coach")
        #expect(Set(offer.access?.map(\.category) ?? []) == [.completedWorkouts, .coachingNotes])
        let coach = try await AthleticStandardHostTests.signIn(
            environment, client: "coach-app", person: "coach-\(UUID().uuidString)"
        ).client()
        let grant = try await coach.acceptGrantOffer(code: offer.code)
        #expect(grant.recipientKind == "person")
        let entry = try #require(try await coach.roster().first { $0.athleteID == id })
        #expect(Set(entry.access?.map(\.category) ?? []) == [.completedWorkouts, .coachingNotes])
        #expect(try await sharedRecordTypes(coach, id) == ["workout_session"])

        // The coach adds a note and withdraws it. The athlete is told (D347).
        let note = try await coach.send(
            try coach.prepareSharedRecordCreation(
                athleteID: id, recordType: "coaching_note", data: Data(#"{"note":"Easy week."}"#.utf8)))
        let noteID = try #require(note.records.first?.recordID)
        _ = try await coach.send(try coach.prepareSharedWithdrawal(athleteID: id, recordID: noteID, expectedRevision: 1))
        #expect(try await owner.notices(athleteID: id).map(\.kind) == ["coach_withdrew"])

        // Each read is counted in the access log, which only the athlete sees (D345).
        let log = try await owner.accessLog(athleteID: id)
        #expect(log.contains { $0.clientID == "coach-app" && $0.category == .completedWorkouts && $0.reads >= 1 })
        #expect(await code { try await coach.accessLog(athleteID: id) } == "permission_denied")

        // The athlete narrows the grant to whether workouts exist (D348).
        var status = try #require(grant.access?.first { $0.category == .completedWorkouts })
        status.detail = .status
        let narrowed = try await owner.setGrantAccess(athleteID: id, grantID: grant.grantID, access: [status])
        #expect(narrowed.grant.access?.map(\.detail) == [.status])
        #expect(try await coach.myAccess(athleteID: id).permissions.map(\.category) == [.completedWorkouts])

        // A service adds measured data in its categories and reads nothing else (D344).
        let heart = CategoryPermission(category: .dailyHeart, detail: .summary, operations: [.add])
        let service = try await owner.createServiceGrant(
            athleteID: id, clientID: "sync-service", access: [heart], providers: ["polar"])
        #expect(service.recipientKind == "service")
        #expect(service.providers == ["polar"])
        #expect(try await owner.serviceGrants(athleteID: id).map(\.grantID) == [service.grantID])

        // The yearly review lists who can see the record, and removes the coach.
        let review = try await owner.accessReview(athleteID: id)
        #expect(review.reviewedAt == nil)
        #expect(try await owner.athlete(id).accessReviewDueAt == review.dueAt)
        #expect(Set(review.grants.map(\.grantID)) == [grant.grantID, service.grantID])
        #expect(review.apps.map(\.clientID) == ["athlete-app"])
        let done = try await owner.completeAccessReview(athleteID: id, revokeGrants: [grant.grantID])
        #expect(done.grants.map(\.grantID) == [service.grantID])
        #expect(done.dueAt > review.dueAt)
        #expect(await code { try await coach.myAccess(athleteID: id) } == "not_found")
    }

    @Test func aGuardianDecidesWhoCanSeeAYoungAthletesRecord() async throws {
        let environment = try TestEnvironment.load()
        let owner = try await AthleticStandardHostTests.signIn(
            environment, client: "athlete-app", person: "young-\(UUID().uuidString)"
        ).client()
        let id = try await owner.createAthlete(displayName: "Synthetic athlete").athleteID
        let invitation = try await owner.createGuardianInvitation(athleteID: id, birthDate: utcDay(daysAgo: 15 * 365))
        let guardian = try await AthleticStandardHostTests.signIn(
            environment, client: "athlete-app", person: "parent-\(UUID().uuidString)"
        ).client()
        let accepted = try await guardian.acceptGuardianInvitation(code: invitation.code)
        #expect(accepted.athleteID == id)
        #expect(accepted.controlPassesOn == invitation.controlPassesOn)
        #expect(try await guardian.athlete(id).role == "guardian")
        #expect(try await guardian.guardians(athleteID: id).map(\.guardianPrincipalID) == [accepted.guardianPrincipalID])

        // Until control passes, the guardian decides who can see the record, and reads none of it (D346).
        let workouts = CategoryPermission(category: .completedWorkouts, detail: .summary, operations: [.read])
        #expect(
            await code { try await owner.createGrantOffer(athleteID: id, access: [workouts], coachClientID: "coach-app") }
                == "guardian_control")
        _ = try await guardian.createGrantOffer(athleteID: id, access: [workouts], coachClientID: "coach-app")
        #expect(try await sharedRecordTypes(guardian, id).isEmpty)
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

/// The reply types read the host's JSON as `host/src/shapes.rs` writes it, with
/// and without the fields newer hosts add. These need no host.
struct HostReplyTests {
    let decoder = JSONDecoder()
    let capabilities =
        #""api_version":1,"athleticstandard_version":"3.3.0","storage":"directory","permissions":["read_workout_summaries"],"operator_disclosure":"A test host.","open_enrollment":true"#
    let connector =
        #""mcp":"https://records.example.org/mcp","protected_resource":"https://records.example.org/.well-known/oauth-protected-resource/mcp","links":"wss://records.example.org/v1/links","link_protocol":1,"account":"https://records.example.org/account""#
    let app =
        #""client_id":"training-app","state":"connected","this_app":false,"connected_at":"2026-12-01T08:00:00.000Z","last_used_at":"2026-12-01T08:00:00.000Z","disconnected_at":null,"main":true"#

    @Test func capabilitiesReadTheConnectorOnlyWhenTheHostRunsOne() throws {
        let without = try decoder.decode(Capabilities.self, from: Data("{\(capabilities)}".utf8))
        #expect(without.connector == nil)

        let reply = #"{\#(capabilities),"connector":{\#(connector),"computer_client_id":"computer-app"}}"#
        let found = try #require(try decoder.decode(Capabilities.self, from: Data(reply.utf8)).connector)
        #expect(found.mcp == "https://records.example.org/mcp")
        #expect(found.protectedResource == "https://records.example.org/.well-known/oauth-protected-resource/mcp")
        #expect(found.links == "wss://records.example.org/v1/links")
        #expect(found.linkProtocol == 1)
        #expect(found.account == "https://records.example.org/account")
        #expect(found.computerClientID == "computer-app")

        // A host that names no computer app links no computer.
        let noComputers = #"{\#(capabilities),"connector":{\#(connector)}}"#
        let linksNone = try #require(try decoder.decode(Capabilities.self, from: Data(noComputers.utf8)).connector)
        #expect(linksNone.mcp == found.mcp)
        #expect(linksNone.computerClientID == nil)
    }

    @Test func connectedAppsSayWhetherTheAppHasUsedTheRecord() throws {
        func decoded(_ extra: String) throws -> ConnectedApp {
            try decoder.decode(ConnectedApp.self, from: Data("{\(app)\(extra)}".utf8))
        }
        #expect(try decoded(#","used":false"#).used == false)
        #expect(try decoded(#","used":true"#).used == true)
        // Hosts before 3.3.0 leave it out.
        #expect(try decoded("").used == nil)
    }
}
