import AthleticStandard
import Foundation

/// A client for version 1 of the `ath-host` API (spec 2.1.3 section 6.5, D330).
///
/// The client sends an OAuth access token with each request. The host checks the
/// token, then applies the athlete's grants. The client never holds database
/// credentials (D266). `HostSignIn` signs a person in through the system browser
/// and makes a client; an app that already has a session for this host can pass
/// its own token function instead.
///
/// Connecting does not link a local file or upload it. Keeping a local copy in step
/// with a host is not part of this client.
///
/// Every method throws `HostError` when the host answers with an error, and
/// `URLError` when the request does not reach the host.
public struct HostClient: Sendable {
    /// The host's address, such as `https://records.example.org`.
    public let baseURL: URL
    private let session: URLSession
    private let accessToken: @Sendable () async throws -> String

    /// A client that asks `accessToken` for a current token before each request. An
    /// app passes a function that refreshes the token when it has expired.
    public init(
        baseURL: URL, session: URLSession = .shared,
        accessToken: @escaping @Sendable () async throws -> String
    ) {
        self.baseURL = baseURL
        self.session = session
        self.accessToken = accessToken
    }

    /// A client with one fixed access token.
    public init(baseURL: URL, token: String, session: URLSession = .shared) {
        self.init(baseURL: baseURL, session: session, accessToken: { token })
    }

    // MARK: - Discovery

    /// The host's resource identifier and its sign-in provider (RFC 9728). An app
    /// reads this before sign-in. It needs no token.
    public func protectedResource() async throws -> ProtectedResource {
        try await send("GET", [".well-known", "oauth-protected-resource"], signedIn: false)
    }

    /// The API version, the storage kind, and who runs the host. It needs no token.
    public func capabilities() async throws -> Capabilities {
        try await send("GET", ["v1", "capabilities"], signedIn: false)
    }

    /// The signed-in person and the records they own.
    public func me() async throws -> Me {
        try await send("GET", ["v1", "me"])
    }

    // MARK: - Owner

    /// Create an empty record owned by the signed-in person. The host refuses this
    /// without an invitation unless it allows open enrollment.
    public func createAthlete(displayName: String? = nil, invitation: String? = nil) async throws
        -> CreatedAthlete
    {
        struct Body: Encodable {
            let displayName: String?
            let invitation: String?
            enum CodingKeys: String, CodingKey {
                case displayName = "display_name"
                case invitation
            }
        }
        return try await send(
            "POST", ["v1", "athletes"], body: Self.json(Body(displayName: displayName, invitation: invitation)))
    }

    /// Restore a complete package, as a zip of the package folder, into the owner's
    /// empty record. Returns the record's database revision.
    public func restorePackage(athleteID: String, zip: Data) async throws -> Int {
        struct Reply: Decodable {
            let databaseRevision: Int
            enum CodingKeys: String, CodingKey { case databaseRevision = "database_revision" }
        }
        let reply: Reply = try await send(
            "PUT", ["v1", "athletes", athleteID, "package"], body: zip, contentType: "application/zip")
        return reply.databaseRevision
    }

    /// Offer a coach access. The athlete gives the returned code to the coach, who
    /// accepts it with the app named by `coachClientID`. Nothing is granted until then.
    public func createGrantOffer(
        athleteID: String, permissions: [Permission], coachClientID: String, coachLabel: String? = nil,
        validSeconds: Int? = nil
    ) async throws -> GrantOffer {
        struct Body: Encodable {
            let permissions: [Permission]
            let clientID: String
            let coachLabel: String?
            let validSeconds: Int?
            enum CodingKeys: String, CodingKey {
                case permissions
                case clientID = "client_id"
                case coachLabel = "coach_label"
                case validSeconds = "valid_seconds"
            }
        }
        let body = Body(
            permissions: permissions, clientID: coachClientID, coachLabel: coachLabel, validSeconds: validSeconds)
        return try await send("POST", ["v1", "athletes", athleteID, "grant-offers"], body: Self.json(body))
    }

    /// Every grant on the owner's record, revoked ones included.
    public func grants(athleteID: String) async throws -> [Grant] {
        struct Reply: Decodable { let grants: [Grant] }
        let reply: Reply = try await send("GET", ["v1", "athletes", athleteID, "grants"])
        return reply.grants
    }

    /// Revoke a grant. The coach's next request about this athlete gets `notFound`,
    /// and a coach write that was waiting fails.
    public func revokeGrant(athleteID: String, grantID: String) async throws -> Revocation {
        try await send("DELETE", ["v1", "athletes", athleteID, "grants", grantID])
    }

    // MARK: - Sharing by category, the review, and guardians (D339–D346)

    // While a guardian has control of a record, the guardian makes these calls and
    // the athlete's own call gets `guardianControl` (D346).

    /// Offer a coach access by data category (D339). The host adds a window of the
    /// 90 days before the offer to each category that names none (D345).
    /// `restrictedCategories(permissions:)` names the categories the athlete must
    /// confirm; pass them as `confirmedRestricted` once the athlete has confirmed
    /// each one. A private category needs its own `endsAt`. `copyFromGrant` starts
    /// from another coach's grant, and `access` is added to it.
    public func createGrantOffer(
        athleteID: String, access: [CategoryPermission], coachClientID: String, endsAt: String? = nil,
        confirmedRestricted: [AthleticStandard.Category] = [], copyFromGrant: String? = nil,
        coachLabel: String? = nil, validSeconds: Int? = nil
    ) async throws -> GrantOffer {
        var fields = [
            ("access", categoryPermissionsToJson(permissions: access)), ("client_id", try Self.json(coachClientID)),
        ]
        if let endsAt { fields.append(("ends_at", try Self.json(endsAt))) }
        if !confirmedRestricted.isEmpty {
            fields.append(("confirm_restricted", try Self.json(confirmedRestricted.map { categoryName(category: $0) })))
        }
        if let copyFromGrant { fields.append(("copy_from_grant", try Self.json(copyFromGrant))) }
        if let coachLabel { fields.append(("coach_label", try Self.json(coachLabel))) }
        if let validSeconds { fields.append(("valid_seconds", try Self.json(validSeconds))) }
        return try await send(
            "POST", ["v1", "athletes", athleteID, "grant-offers"], body: Self.object(fields))
    }

    /// Narrow a grant: the categories it keeps, each at the same or a lower level, the
    /// same or fewer operations, and the same or a shorter window, and an end date.
    /// Nothing may widen; a wider grant needs a new offer (D348).
    public func setGrantAccess(
        athleteID: String, grantID: String, access: [CategoryPermission], endsAt: String? = nil
    ) async throws -> ChangedGrant {
        var fields = [("access", categoryPermissionsToJson(permissions: access))]
        if let endsAt { fields.append(("ends_at", try Self.json(endsAt))) }
        return try await send(
            "PUT", ["v1", "athletes", athleteID, "grants", grantID, "access"], body: Self.object(fields))
    }

    /// Let a service add measured data in some categories, for the providers it
    /// fetches (D344). `clientID` must be a service the host names. A service reads
    /// nothing but `data_freshness`. Garmin needs `singleAthlete` (D354).
    public func createServiceGrant(
        athleteID: String, clientID: String, access: [CategoryPermission], providers: [String],
        singleAthlete: Bool? = nil, label: String? = nil
    ) async throws -> Grant {
        var fields = [
            ("access", categoryPermissionsToJson(permissions: access)), ("client_id", try Self.json(clientID)),
            ("providers", try Self.json(providers)),
        ]
        if let singleAthlete { fields.append(("single_athlete", try Self.json(singleAthlete))) }
        if let label { fields.append(("label", try Self.json(label))) }
        return try await send("POST", ["v1", "athletes", athleteID, "service-grants"], body: Self.object(fields))
    }

    /// The record's service grants, revoked ones included.
    public func serviceGrants(athleteID: String) async throws -> [Grant] {
        struct Reply: Decodable { let grants: [Grant] }
        let reply: Reply = try await send("GET", ["v1", "athletes", athleteID, "service-grants"])
        return reply.grants
    }

    /// The yearly review: when it is due, and every grant and app that can see the
    /// record (D345).
    public func accessReview(athleteID: String) async throws -> AccessReview {
        try await send("GET", ["v1", "athletes", athleteID, "access-review"])
    }

    /// Mark the yearly review done. Grants named in `revokeGrants` are revoked and apps
    /// named in `disconnectApps` are disconnected in the same request.
    public func completeAccessReview(
        athleteID: String, revokeGrants: [String] = [], disconnectApps: [String] = []
    ) async throws -> AccessReview {
        var fields: [(String, Data)] = []
        if !revokeGrants.isEmpty { fields.append(("revoke_grants", try Self.json(revokeGrants))) }
        if !disconnectApps.isEmpty { fields.append(("disconnect_apps", try Self.json(disconnectApps))) }
        return try await send("POST", ["v1", "athletes", athleteID, "access-review"], body: Self.object(fields))
    }

    /// Who read which category, through which app, on each day (D345). `from` and
    /// `to` are days, `YYYY-MM-DD`; the host's defaults are 90 days ago and today.
    public func accessLog(athleteID: String, from: String? = nil, to: String? = nil) async throws -> [AccessLogEntry] {
        struct Reply: Decodable { let entries: [AccessLogEntry] }
        var query: [URLQueryItem] = []
        if let from { query.append(URLQueryItem(name: "from", value: from)) }
        if let to { query.append(URLQueryItem(name: "to", value: to)) }
        let reply: Reply = try await send("GET", ["v1", "athletes", athleteID, "access-log"], query: query)
        return reply.entries
    }

    /// What the athlete is told, newest first: a coach changed or withdrew a record,
    /// or a guardian's control passed to the athlete.
    public func notices(athleteID: String) async throws -> [Notice] {
        struct Reply: Decodable { let notices: [Notice] }
        let reply: Reply = try await send("GET", ["v1", "athletes", athleteID, "notices"])
        return reply.notices
    }

    /// Invite a guardian for an athlete younger than the host's `guardianAge`
    /// (D346). The host uses `birthDate`, `YYYY-MM-DD`, once to work out the day
    /// control passes, and does not keep it. The guardian accepts the code with
    /// `acceptGuardianInvitation(code:)`.
    public func createGuardianInvitation(athleteID: String, birthDate: String, validSeconds: Int? = nil)
        async throws -> GuardianInvitation
    {
        struct Body: Encodable {
            let birthDate: String
            let validSeconds: Int?
            enum CodingKeys: String, CodingKey {
                case birthDate = "birth_date"
                case validSeconds = "valid_seconds"
            }
        }
        return try await send(
            "POST", ["v1", "athletes", athleteID, "guardian-invitations"],
            body: Self.json(Body(birthDate: birthDate, validSeconds: validSeconds)))
    }

    /// Accept a guardian invitation as the signed-in person. A code works once.
    public func acceptGuardianInvitation(code: String) async throws -> Guardian {
        struct Body: Encodable { let code: String }
        return try await send("POST", ["v1", "guardian-invitations", "accept"], body: Self.json(Body(code: code)))
    }

    /// The record's guardians, ended ones included.
    public func guardians(athleteID: String) async throws -> [Guardian] {
        struct Reply: Decodable { let guardians: [Guardian] }
        let reply: Reply = try await send("GET", ["v1", "athletes", athleteID, "guardians"])
        return reply.guardians
    }

    /// The records the signed-in person owns, through this app.
    public func athletes() async throws -> [OwnedAthlete] {
        struct Reply: Decodable { let athletes: [OwnedAthlete] }
        let reply: Reply = try await send("GET", ["v1", "athletes"])
        return reply.athletes
    }

    /// One record's state and the caller's role in it.
    public func athlete(_ athleteID: String) async throws -> AthleteInfo {
        try await send("GET", ["v1", "athletes", athleteID])
    }

    /// Current records, oldest first, as the host's UTF-8 JSON reply:
    /// `{"records": [...]}`. Pass it to `RecordSnapshotBuilder.addRecords` to
    /// calculate on the phone. The host caps `limit` at its page size.
    public func recordsJSON(athleteID: String, recordType: String? = nil, limit: Int? = nil) async throws -> Data {
        var query: [URLQueryItem] = []
        if let recordType { query.append(URLQueryItem(name: "record_type", value: recordType)) }
        if let limit { query.append(URLQueryItem(name: "limit", value: String(limit))) }
        return try await sendRaw("GET", ["v1", "athletes", athleteID, "records"], query: query)
    }

    /// One record and its complete history, as the host's UTF-8 JSON reply:
    /// `{"record": {...}, "revisions": [...]}`.
    public func recordJSON(athleteID: String, recordID: String) async throws -> Data {
        try await sendRaw("GET", ["v1", "athletes", athleteID, "records", recordID])
    }

    /// The changes since a database revision (D263). When `complete` is false the
    /// log does not reach back that far; download the export instead.
    public func changes(athleteID: String, since: Int) async throws -> ChangesPage {
        try await send(
            "GET", ["v1", "athletes", athleteID, "changes"], query: [URLQueryItem(name: "since", value: String(since))])
    }

    /// The complete package as a zip, and the SHA-256 of its manifest.
    public func export(athleteID: String) async throws -> (zip: Data, manifestDigest: String?) {
        let (data, http) = try await exchange("GET", ["v1", "athletes", athleteID, "export"], accept: "application/zip")
        return (data, http.value(forHTTPHeaderField: "x-manifest-digest"))
    }

    /// The apps on a record's list: each app the owner has used with it, and each
    /// app approved ahead that has not used it yet.
    public func apps(athleteID: String) async throws -> [ConnectedApp] {
        struct Reply: Decodable { let apps: [ConnectedApp] }
        let reply: Reply = try await send("GET", ["v1", "athletes", athleteID, "apps"])
        return reply.apps
    }

    /// Disconnect an app from a record (D270). Its next request for the record gets
    /// `appDisconnected`. The last connected main app that has used the record
    /// cannot be disconnected: the host answers `refused`. A main app approved
    /// ahead that has not used the record does not count.
    public func disconnectApp(athleteID: String, clientID: String) async throws -> ConnectedApp {
        struct Reply: Decodable { let app: ConnectedApp }
        let reply: Reply = try await send("DELETE", ["v1", "athletes", athleteID, "apps", clientID])
        return reply.app
    }

    /// Connect a disconnected app again, from an app that is still connected.
    public func connectApp(athleteID: String, clientID: String) async throws -> ConnectedApp {
        struct Reply: Decodable { let app: ConnectedApp }
        let reply: Reply = try await send("PUT", ["v1", "athletes", athleteID, "apps", clientID])
        return reply.app
    }

    // MARK: - Apps that are not main apps (D343)

    /// The calling app asks the athlete for categories. Until the athlete approves
    /// the request from a main app, an app that is not a main app reads only
    /// `data_freshness`. A private category is never offered to an app;
    /// `checkAppPermissions` finds such a problem before the request is sent.
    public func requestAppAccess(athleteID: String, access: [CategoryPermission]) async throws -> ConnectedApp {
        let body = Self.object([("access", categoryPermissionsToJson(permissions: access))])
        return try await send("PUT", ["v1", "athletes", athleteID, "app-request"], body: body)
    }

    /// Approve what an app may see and do, from a main app. The approval may trim
    /// what the app asked for, which `apps(athleteID:)` lists as `requested`. The
    /// app need not have opened the record yet: approved ahead, its first sign-in
    /// reads what the athlete chose.
    /// `restrictedCategories(permissions:)` names the categories the athlete must
    /// confirm first; pass them as `confirmedRestricted` once the athlete has
    /// confirmed each one. The host refuses an approval without them.
    public func approveApp(
        athleteID: String, clientID: String, access: [CategoryPermission],
        confirmedRestricted: [AthleticStandard.Category] = []
    ) async throws -> ConnectedApp {
        var fields = [("access", categoryPermissionsToJson(permissions: access))]
        if !confirmedRestricted.isEmpty {
            let names = confirmedRestricted.map { categoryName(category: $0) }
            fields.append(("confirm_restricted", try Self.json(names)))
        }
        return try await send(
            "PUT", ["v1", "athletes", athleteID, "apps", clientID, "access"], body: Self.object(fields))
    }

    /// Make an app a main app, from a main app. A main app has the whole record.
    /// The app need not have opened the record yet: marked ahead, its first
    /// sign-in gets the whole record.
    public func makeMainApp(athleteID: String, clientID: String) async throws -> ConnectedApp {
        try await send("PUT", ["v1", "athletes", athleteID, "apps", clientID, "main"])
    }

    /// Remove the main-app mark from an app, from a main app. The app keeps only
    /// what the athlete approved for it. The last connected main app that has
    /// used the record keeps its mark: the host answers `refused`. A main app
    /// approved ahead that has not used the record does not count.
    public func removeMainApp(athleteID: String, clientID: String) async throws -> ConnectedApp {
        try await send("DELETE", ["v1", "athletes", athleteID, "apps", clientID, "main"])
    }

    // MARK: - Owner writes

    /// A new record. `data` is the record's data as UTF-8 JSON, kept byte for byte.
    /// Keep the returned write until the host answers, and send it again unchanged
    /// after a lost reply (D261).
    public func prepareRecordCreation(
        athleteID: String, recordType: String, data: Data, recordID: String? = nil, attachments: [String] = [],
        idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        var fields = [("record_type", try Self.json(recordType)), ("data", try Self.jsonObject(data))]
        if let recordID { fields.append(("record_id", try Self.json(recordID))) }
        if !attachments.isEmpty { fields.append(("attachments", try Self.json(attachments))) }
        return PreparedWrite(
            method: "POST", path: ["v1", "athletes", athleteID, "records"], body: Self.object(fields),
            idempotencyKey: idempotencyKey)
    }

    /// A correction: the complete new data, and the revision the person edited. If
    /// the record changed since, the host answers `stale` and writes nothing; keep the
    /// person's edit for review.
    public func prepareCorrection(
        athleteID: String, recordID: String, expectedRevision: Int, data: Data,
        idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        let fields = [("data", try Self.jsonObject(data)), ("expected_revision", try Self.json(expectedRevision))]
        return PreparedWrite(
            method: "POST", path: ["v1", "athletes", athleteID, "records", recordID, "corrections"],
            body: Self.object(fields), idempotencyKey: idempotencyKey)
    }

    /// A normal deletion that keeps the record's history.
    public func prepareDeletion(
        athleteID: String, recordID: String, expectedRevision: Int, idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        PreparedWrite(
            method: "POST", path: ["v1", "athletes", athleteID, "records", recordID, "deletion"],
            body: Self.object([("expected_revision", try Self.json(expectedRevision))]),
            idempotencyKey: idempotencyKey)
    }

    /// Send a prepared write. Sending the same write again, as after a lost reply,
    /// sends the same bytes and key: the host returns the first answer and writes
    /// nothing new.
    public func send(_ write: PreparedWrite) async throws -> WriteResult {
        try await send(
            write.method, write.path, body: write.body, contentType: write.contentType,
            idempotencyKey: write.idempotencyKey)
    }

    // MARK: - Shared records (D340)

    // An app that is not a main app reads and writes here, within the categories
    // the athlete approved, as a coach does within a grant. Each record leaves out
    // every part the caller may not see, so it can lack fields the full record
    // requires; the reads return the host's JSON for that reason.

    /// What the caller may see and do with a record.
    public func myAccess(athleteID: String) async throws -> MyAccess {
        try await send("GET", ["v1", "athletes", athleteID, "access"])
    }

    /// When each category the caller may see last arrived, and how each provider
    /// connection stands.
    public func freshness(athleteID: String) async throws -> Freshness {
        try await send("GET", ["v1", "athletes", athleteID, "freshness"])
    }

    /// Current records the caller may see, oldest first, as the host's UTF-8 JSON
    /// reply: `{"records": [...], "next": ...}`. Pass `next` as `after` for the
    /// following page; it is null on the last page. The host caps `limit` at its
    /// page size.
    public func sharedRecordsJSON(
        athleteID: String, recordType: String? = nil, limit: Int? = nil, after: String? = nil
    ) async throws -> Data {
        var query: [URLQueryItem] = []
        if let recordType { query.append(URLQueryItem(name: "record_type", value: recordType)) }
        if let limit { query.append(URLQueryItem(name: "limit", value: String(limit))) }
        if let after { query.append(URLQueryItem(name: "after", value: after)) }
        return try await sendRaw("GET", ["v1", "athletes", athleteID, "shared", "records"], query: query)
    }

    /// One record the caller may see and its revisions, as the host's UTF-8 JSON
    /// reply: `{"record": {...}, "revisions": [...]}`.
    public func sharedRecordJSON(athleteID: String, recordID: String) async throws -> Data {
        try await sendRaw("GET", ["v1", "athletes", athleteID, "shared", "records", recordID])
    }

    /// A recording's current readings, when the caller may see the recording, as
    /// the host's UTF-8 JSON reply.
    public func sharedRecordingJSON(athleteID: String, recordID: String) async throws -> Data {
        try await sendRaw("GET", ["v1", "athletes", athleteID, "shared", "recordings", recordID])
    }

    /// A new record within the caller's categories. `data` is the record's data as
    /// UTF-8 JSON, kept byte for byte. Keep the returned write until the host
    /// answers, and send it again unchanged after a lost reply (D261).
    public func prepareSharedRecordCreation(
        athleteID: String, recordType: String, data: Data, recordID: String? = nil,
        idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        var fields = [("record_type", try Self.json(recordType)), ("data", try Self.jsonObject(data))]
        if let recordID { fields.append(("record_id", try Self.json(recordID))) }
        return PreparedWrite(
            method: "POST", path: ["v1", "athletes", athleteID, "shared", "records"], body: Self.object(fields),
            idempotencyKey: idempotencyKey)
    }

    /// A change to a record the caller may change: an app within its categories,
    /// a coach only what they wrote (D347). `data` is the complete new data. If the
    /// record changed since `expectedRevision`, the host answers `stale`.
    public func prepareSharedCorrection(
        athleteID: String, recordID: String, expectedRevision: Int, data: Data,
        idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        let fields = [("data", try Self.jsonObject(data)), ("expected_revision", try Self.json(expectedRevision))]
        return PreparedWrite(
            method: "POST", path: ["v1", "athletes", athleteID, "shared", "records", recordID, "corrections"],
            body: Self.object(fields), idempotencyKey: idempotencyKey)
    }

    /// A deletion of a record the caller may delete: an app within its categories.
    /// The record's history is kept. A coach withdraws instead.
    public func prepareSharedDeletion(
        athleteID: String, recordID: String, expectedRevision: Int, idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        PreparedWrite(
            method: "POST", path: ["v1", "athletes", athleteID, "shared", "records", recordID, "deletion"],
            body: Self.object([("expected_revision", try Self.json(expectedRevision))]),
            idempotencyKey: idempotencyKey)
    }

    /// A coach withdraws a record they wrote: a new revision with status
    /// `cancelled`. Every version is kept, and the athlete is told (D347).
    public func prepareSharedWithdrawal(
        athleteID: String, recordID: String, expectedRevision: Int, idempotencyKey: String = UUID().uuidString
    ) throws -> PreparedWrite {
        PreparedWrite(
            method: "POST", path: ["v1", "athletes", athleteID, "shared", "records", recordID, "withdrawal"],
            body: Self.object([("expected_revision", try Self.json(expectedRevision))]),
            idempotencyKey: idempotencyKey)
    }

    // MARK: - Coach

    /// Accept an athlete's offer with the app this token was issued to. A code works
    /// once. An unknown, used, or expired code, or a code for another app, gives
    /// `notFound`.
    public func acceptGrantOffer(code: String) async throws -> Grant {
        struct Body: Encodable { let code: String }
        struct Reply: Decodable { let grant: Grant }
        let reply: Reply = try await send("POST", ["v1", "grant-offers", "accept"], body: Self.json(Body(code: code)))
        return reply.grant
    }

    /// The athletes who granted the signed-in coach access through this app.
    public func roster() async throws -> [RosterEntry] {
        struct Reply: Decodable { let athletes: [RosterEntry] }
        let reply: Reply = try await send("GET", ["v1", "roster"])
        return reply.athletes
    }

    /// One page of an athlete's workout summaries, newest first. Pass the previous
    /// page's `next` as `after` for the following page. The host caps `limit` at its
    /// page size.
    public func workoutSummaries(athleteID: String, limit: Int? = nil, after: String? = nil) async throws
        -> WorkoutPage
    {
        var query: [URLQueryItem] = []
        if let limit { query.append(URLQueryItem(name: "limit", value: String(limit))) }
        if let after { query.append(URLQueryItem(name: "after", value: after)) }
        return try await send("GET", ["v1", "athletes", athleteID, "workouts"], query: query)
    }

    /// Add a coaching note.
    ///
    /// Make `idempotencyKey` once, when the coach saves the note, for example with
    /// `UUID().uuidString`. Keep it with the note until the host answers. To retry
    /// after a lost reply, send the same note with the same key: the host returns
    /// the first result and writes nothing new. The same key with a different note
    /// is `requestConflict`.
    public func addCoachingNote(_ note: CoachingNote, athleteID: String, idempotencyKey: String) async throws
        -> WriteResult
    {
        try await send(
            "POST", ["v1", "athletes", athleteID, "notes"], body: Self.json(note), idempotencyKey: idempotencyKey)
    }

    // MARK: - Requests

    /// JSON with sorted keys. The host compares the bytes of a retried write with the
    /// first request, so the same note must encode to the same bytes every time.
    static func json(_ value: some Encodable) throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return try encoder.encode(value)
    }

    /// A JSON value, from a JSON object the app supplied, checked and kept byte for
    /// byte.
    static func jsonObject(_ data: Data) throws -> Data {
        guard (try? JSONSerialization.jsonObject(with: data)) is [String: Any] else {
            throw HostClientError.notAJSONObject
        }
        return data
    }

    /// `{"key": value, ...}` from already encoded values, keys sorted, so a write
    /// built twice has the same bytes.
    static func object(_ fields: [(String, Data)]) -> Data {
        var out = Data("{".utf8)
        for (index, (key, value)) in fields.sorted(by: { $0.0 < $1.0 }).enumerated() {
            if index > 0 { out.append(Data(",".utf8)) }
            out.append((try? json(key)) ?? Data())
            out.append(Data(":".utf8))
            out.append(value)
        }
        out.append(Data("}".utf8))
        return out
    }

    private func send<Reply: Decodable>(
        _ method: String, _ path: [String], query: [URLQueryItem] = [], body: Data? = nil,
        contentType: String = "application/json", idempotencyKey: String? = nil, signedIn: Bool = true
    ) async throws -> Reply {
        let data = try await sendRaw(
            method, path, query: query, body: body, contentType: contentType, idempotencyKey: idempotencyKey,
            signedIn: signedIn)
        return try JSONDecoder().decode(Reply.self, from: data)
    }

    private func sendRaw(
        _ method: String, _ path: [String], query: [URLQueryItem] = [], body: Data? = nil,
        contentType: String = "application/json", idempotencyKey: String? = nil, signedIn: Bool = true
    ) async throws -> Data {
        try await exchange(
            method, path, query: query, body: body, contentType: contentType, idempotencyKey: idempotencyKey,
            signedIn: signedIn
        ).0
    }

    private func exchange(
        _ method: String, _ path: [String], query: [URLQueryItem] = [], body: Data? = nil,
        contentType: String = "application/json", idempotencyKey: String? = nil, signedIn: Bool = true,
        accept: String = "application/json"
    ) async throws -> (Data, HTTPURLResponse) {
        var request = URLRequest(url: try url(path, query: query))
        request.httpMethod = method
        // A cached reply could show data after the athlete revoked a grant.
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue(accept, forHTTPHeaderField: "Accept")
        if signedIn {
            request.setValue("Bearer \(try await accessToken())", forHTTPHeaderField: "Authorization")
        }
        if let idempotencyKey {
            request.setValue(idempotencyKey, forHTTPHeaderField: "Idempotency-Key")
        }
        if let body {
            request.httpBody = body
            request.setValue(contentType, forHTTPHeaderField: "Content-Type")
        }
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse else {
            throw URLError(.badServerResponse)
        }
        guard (200..<300).contains(http.statusCode) else {
            throw HostError(status: http.statusCode, body: data)
        }
        return (data, http)
    }

    /// The base URL's path, then each segment percent-encoded on its own, so an ID
    /// can never add or remove a path segment.
    private func url(_ segments: [String], query: [URLQueryItem]) throws -> URL {
        guard var components = URLComponents(url: baseURL, resolvingAgainstBaseURL: false) else {
            throw URLError(.badURL)
        }
        var allowed = CharacterSet.urlPathAllowed
        allowed.remove("/")
        let encoded = segments.map { segment in
            if segment == "." || segment == ".." {
                return segment.replacingOccurrences(of: ".", with: "%2E")
            }
            return segment.addingPercentEncoding(withAllowedCharacters: allowed) ?? segment
        }
        var base = components.percentEncodedPath
        while base.hasSuffix("/") { base.removeLast() }
        components.percentEncodedPath = base + "/" + encoded.joined(separator: "/")
        components.queryItems = query.isEmpty ? nil : query
        guard let url = components.url else {
            throw URLError(.badURL)
        }
        return url
    }
}
