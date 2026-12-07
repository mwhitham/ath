// The JSON shapes of host API version 1, as `host/src/api.rs` writes them.
// Every type names its wire fields in `CodingKeys`, so a reader can match them to the
// host without knowing a key strategy.

import AthleticStandard
import Foundation

/// One of the three things an athlete can grant a coach (D262). It is a string
/// wrapper, not an enum, so a newer host's permission does not break decoding.
public struct Permission: RawRepresentable, Codable, Hashable, Sendable, CustomStringConvertible {
    public let rawValue: String

    public init(rawValue: String) {
        self.rawValue = rawValue
    }

    public init(from decoder: any Decoder) throws {
        rawValue = try decoder.singleValueContainer().decode(String.self)
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(rawValue)
    }

    public var description: String { rawValue }

    /// List workouts: record ID, revision, start, end, and activity type. Nothing else.
    public static let readWorkoutSummaries = Permission(rawValue: "read_workout_summaries")
    /// Add a coaching note. Evidence can name only workouts the coach can read.
    public static let addCoachNotes = Permission(rawValue: "add_coach_notes")
    /// Add a training plan and its planned sessions.
    public static let addProgramming = Permission(rawValue: "add_programming")
}

/// `GET /v1/capabilities`: what this host offers.
public struct Capabilities: Decodable, Sendable {
    public let apiVersion: Int
    public let athleticStandardVersion: String
    /// `directory` or `libsql`.
    public let storage: String
    public let permissions: [Permission]
    /// Who runs the host and its storage. Show it to an athlete before they connect.
    public let operatorDisclosure: String
    public let openEnrollment: Bool

    enum CodingKeys: String, CodingKey {
        case apiVersion = "api_version"
        case athleticStandardVersion = "athleticstandard_version"
        case storage
        case permissions
        case operatorDisclosure = "operator_disclosure"
        case openEnrollment = "open_enrollment"
    }
}

/// `GET /.well-known/oauth-protected-resource` (RFC 9728): the host's resource
/// identifier and the sign-in provider that issues tokens for it.
public struct ProtectedResource: Decodable, Sendable {
    /// Ask the provider for a token with this audience.
    public let resource: String
    public let authorizationServers: [String]

    enum CodingKeys: String, CodingKey {
        case resource
        case authorizationServers = "authorization_servers"
    }
}

/// `GET /v1/me`: the signed-in person as the host knows them.
public struct Me: Decodable, Sendable {
    public let principalID: String
    /// The app the token was issued to.
    public let clientID: String
    /// The opaque ID the host writes into coach authorship (D255).
    public let coachID: String
    /// Records this person owns.
    public let athletes: [String]

    enum CodingKeys: String, CodingKey {
        case principalID = "principal_id"
        case clientID = "client_id"
        case coachID = "coach_id"
        case athletes
    }
}

/// `POST /v1/athletes`: a new, empty record owned by the caller.
public struct CreatedAthlete: Decodable, Sendable {
    public let athleteID: String
    public let databaseRevision: Int
    public let operatorDisclosure: String

    enum CodingKeys: String, CodingKey {
        case athleteID = "athlete_id"
        case databaseRevision = "database_revision"
        case operatorDisclosure = "operator_disclosure"
    }
}

/// `POST /v1/athletes/{id}/grant-offers`: a one-time code the athlete gives a coach.
public struct GrantOffer: Decodable, Sendable {
    public let code: String
    public let expiresAt: String
    public let permissions: [Permission]
    /// The coach app that can accept the offer.
    public let clientID: String

    enum CodingKeys: String, CodingKey {
        case code
        case expiresAt = "expires_at"
        case permissions
        case clientID = "client_id"
    }
}

/// A grant: one coach, through one app, for one athlete.
public struct Grant: Decodable, Sendable {
    public let grantID: String
    public let athleteID: String
    public let coachPrincipalID: String
    public let clientID: String
    public let permissions: [Permission]
    public let coachLabel: String?
    public let createdAt: String
    public let revokedAt: String?

    enum CodingKeys: String, CodingKey {
        case grantID = "grant_id"
        case athleteID = "resource_id"
        case coachPrincipalID = "coach_principal_id"
        case clientID = "client_id"
        case permissions
        case coachLabel = "coach_label"
        case createdAt = "created_at"
        case revokedAt = "revoked_at"
    }
}

/// `DELETE /v1/athletes/{id}/grants/{grant_id}`.
public struct Revocation: Decodable, Sendable {
    public let grantID: String
    /// The athlete's new access epoch. A coach write that checked an older epoch fails.
    public let accessEpoch: Int

    enum CodingKeys: String, CodingKey {
        case grantID = "revoked"
        case accessEpoch = "access_epoch"
    }
}

/// One athlete on a coach's roster, through the app that asked.
public struct RosterEntry: Decodable, Sendable {
    public let athleteID: String
    public let displayName: String?
    public let permissions: [Permission]
    public let grantID: String

    enum CodingKeys: String, CodingKey {
        case athleteID = "athlete_id"
        case displayName = "display_name"
        case permissions
        case grantID = "grant_id"
    }
}

/// A workout as the read grant shows it. Times are UTC timestamps as the record
/// stores them.
public struct WorkoutSummary: Decodable, Sendable, Hashable {
    public let recordID: String
    public let revision: Int
    public let startAt: String
    public let endAt: String
    public let activityType: String?

    enum CodingKeys: String, CodingKey {
        case recordID = "record_id"
        case revision
        case startAt = "start_at"
        case endAt = "end_at"
        case activityType = "activity_type"
    }
}

/// One page of workout summaries, newest first. Pass `next` as `after` to get the
/// following page. `next` is nil on the last page.
public struct WorkoutPage: Decodable, Sendable {
    public let workouts: [WorkoutSummary]
    public let next: String?
}

/// A workout revision a coaching note points to.
public struct Evidence: Codable, Sendable, Hashable {
    public var recordID: String
    public var revision: Int

    public init(recordID: String, revision: Int) {
        self.recordID = recordID
        self.revision = revision
    }

    /// The current revision of a workout from the summary list.
    public init(_ workout: WorkoutSummary) {
        self.init(recordID: workout.recordID, revision: workout.revision)
    }

    enum CodingKeys: String, CodingKey {
        case recordID = "record_id"
        case revision
    }
}

/// A coaching note to add. The host writes the author and the time.
public struct CoachingNote: Encodable, Sendable, Hashable {
    public var note: String
    public var title: String?
    /// A local date, such as `2026-12-01`, from which the note applies.
    public var appliesFrom: String?
    public var appliesTo: String?
    public var evidence: [Evidence]

    public init(
        note: String, title: String? = nil, appliesFrom: String? = nil, appliesTo: String? = nil,
        evidence: [Evidence] = []
    ) {
        self.note = note
        self.title = title
        self.appliesFrom = appliesFrom
        self.appliesTo = appliesTo
        self.evidence = evidence
    }

    enum CodingKeys: String, CodingKey {
        case note
        case title
        case appliesFrom = "applies_from"
        case appliesTo = "applies_to"
        case evidence
    }
}

/// The result of a write: the record's new database revision and each record written.
public struct WriteResult: Decodable, Sendable, Equatable {
    public struct Record: Decodable, Sendable, Equatable {
        public let recordID: String
        public let revision: Int

        enum CodingKeys: String, CodingKey {
            case recordID = "record_id"
            case revision
        }
    }

    public let databaseRevision: Int
    public let records: [Record]

    enum CodingKeys: String, CodingKey {
        case databaseRevision = "database_revision"
        case records
    }
}

/// A write the client built but the host has not answered yet: its method, path,
/// exact body bytes, and `Idempotency-Key` (D261). It is `Codable`, so an app can
/// keep it with an unsent edit across a restart and send it again unchanged.
public struct PreparedWrite: Codable, Sendable, Equatable {
    public let method: String
    public let path: [String]
    public let body: Data
    public let contentType: String
    public let idempotencyKey: String

    public init(
        method: String, path: [String], body: Data, contentType: String = "application/json", idempotencyKey: String
    ) {
        self.method = method
        self.path = path
        self.body = body
        self.contentType = contentType
        self.idempotencyKey = idempotencyKey
    }
}

/// A failure the client finds before it sends anything.
public enum HostClientError: Error, Sendable {
    /// Record data must be a JSON object.
    case notAJSONObject
}

/// `GET /v1/athletes`: a record the caller owns.
public struct OwnedAthlete: Decodable, Sendable, Equatable {
    public let athleteID: String
    public let displayName: String?
    /// `active`, `frozen`, or `staged`.
    public let state: String

    enum CodingKeys: String, CodingKey {
        case athleteID = "athlete_id"
        case displayName = "display_name"
        case state
    }
}

/// `GET /v1/athletes/{id}`.
public struct AthleteInfo: Decodable, Sendable {
    public let athleteID: String
    /// `owner` through a main app, `app` through any other app the owner uses,
    /// `coach`, `service`, or `guardian` (D343).
    public let role: String
    public let state: String
    public let operatorDisclosure: String
    /// For the owner through a main app only.
    public let databaseRevision: Int?

    enum CodingKeys: String, CodingKey {
        case athleteID = "athlete_id"
        case role
        case state
        case operatorDisclosure = "operator_disclosure"
        case databaseRevision = "database_revision"
    }
}

/// `GET /v1/athletes/{id}/changes`.
public struct ChangesPage: Decodable, Sendable {
    public struct Change: Decodable, Sendable, Equatable {
        public let databaseRevision: Int
        public let recordID: String
        public let recordRevision: Int
        /// `revision`, `deletion`, or `erasure`.
        public let kind: String

        enum CodingKeys: String, CodingKey {
            case databaseRevision = "database_revision"
            case recordID = "record_id"
            case recordRevision = "record_revision"
            case kind
        }
    }

    public let from: Int
    public let to: Int
    public let complete: Bool
    public let changes: [Change]
}

/// An app the owner used with a record (D270, D343).
public struct ConnectedApp: Decodable, Sendable, Equatable {
    public let clientID: String
    /// `connected` or `disconnected`.
    public let state: String
    /// True for the app that made the request.
    public let thisApp: Bool
    public let connectedAt: String
    /// The host updates it at most once an hour.
    public let lastUsedAt: String
    public let disconnectedAt: String?
    /// True for a main app, which has the whole record (D343). Nil from a host
    /// older than 3.2.0, where every connected app has the whole record.
    public let main: Bool?
    /// What the athlete approved for an app that is not a main app.
    public let access: [CategoryPermission]?
    /// What the app asked for.
    public let requested: [CategoryPermission]?
    public let requestedAt: String?
    public let approvedAt: String?

    enum CodingKeys: String, CodingKey {
        case clientID = "client_id"
        case state
        case thisApp = "this_app"
        case connectedAt = "connected_at"
        case lastUsedAt = "last_used_at"
        case disconnectedAt = "disconnected_at"
        case main
        case access
        case requested
        case requestedAt = "requested_at"
        case approvedAt = "approved_at"
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        clientID = try container.decode(String.self, forKey: .clientID)
        state = try container.decode(String.self, forKey: .state)
        thisApp = try container.decode(Bool.self, forKey: .thisApp)
        connectedAt = try container.decode(String.self, forKey: .connectedAt)
        lastUsedAt = try container.decode(String.self, forKey: .lastUsedAt)
        disconnectedAt = try container.decodeIfPresent(String.self, forKey: .disconnectedAt)
        main = try container.decodeIfPresent(Bool.self, forKey: .main)
        access = try container.decodePermissions(forKey: .access)
        requested = try container.decodePermissions(forKey: .requested)
        requestedAt = try container.decodeIfPresent(String.self, forKey: .requestedAt)
        approvedAt = try container.decodeIfPresent(String.self, forKey: .approvedAt)
    }
}

/// `GET /v1/athletes/{id}/access`: what the caller may see and do with one record.
public struct MyAccess: Decodable, Sendable, Equatable {
    /// `owner`, `app`, `coach`, `service`, or `guardian`, as `AthleteInfo` has it.
    public let role: String
    /// `person`, `app`, or `service`.
    public let recipientKind: String?
    /// True for the owner through a main app: the whole record, with nothing left out.
    public let full: Bool
    /// The categories the caller may see and what it may do with each.
    public let permissions: [CategoryPermission]
    /// When the whole permission ends.
    public let endsAt: String?

    enum CodingKeys: String, CodingKey {
        case role
        case recipientKind = "recipient_kind"
        case full
        case permissions
        case endsAt = "ends_at"
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        role = try container.decode(String.self, forKey: .role)
        recipientKind = try container.decodeIfPresent(String.self, forKey: .recipientKind)
        full = try container.decode(Bool.self, forKey: .full)
        permissions = try container.decodePermissions(forKey: .permissions) ?? []
        endsAt = try container.decodeIfPresent(String.self, forKey: .endsAt)
    }
}

/// `GET /v1/athletes/{id}/freshness`: when each category the caller may see last
/// arrived, and how each provider connection stands. It names no devices (D339).
public struct Freshness: Decodable, Sendable, Equatable {
    public struct CategoryArrival: Decodable, Sendable, Equatable {
        public let category: AthleticStandard.Category
        /// Nil when no record of the category has arrived.
        public let lastArrivedAt: String?

        enum CodingKeys: String, CodingKey {
            case category
            case lastArrivedAt = "last_arrived_at"
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            let name = try container.decode(String.self, forKey: .category)
            guard let category = categoryFromName(name: name) else {
                throw DecodingError.dataCorruptedError(
                    forKey: .category, in: container, debugDescription: "\(name) is not a data category")
            }
            self.category = category
            lastArrivedAt = try container.decodeIfPresent(String.self, forKey: .lastArrivedAt)
        }
    }

    public struct Connection: Decodable, Sendable, Equatable {
        public let provider: String
        /// `working`, `needs_reconnecting`, or `failing`.
        public let state: String
        public let reason: String?
        public let updatedAt: String

        enum CodingKeys: String, CodingKey {
            case provider
            case state
            case reason
            case updatedAt = "updated_at"
        }
    }

    public let categories: [CategoryArrival]
    public let connections: [Connection]
}

/// A category permission as the host's JSON has it. The client reads it into the
/// generated `CategoryPermission` through the core, which checks it.
struct WirePermission: Codable {
    let category: String
    let detail: String
    let operations: [String]
    let windowStart: String?
    let windowEnd: String?
    let endsAt: String?

    enum CodingKeys: String, CodingKey {
        case category
        case detail
        case operations
        case windowStart = "window_start"
        case windowEnd = "window_end"
        case endsAt = "ends_at"
    }
}

extension KeyedDecodingContainer {
    func decodePermissions(forKey key: Key) throws -> [CategoryPermission]? {
        guard let wire = try decodeIfPresent([WirePermission].self, forKey: key) else { return nil }
        return try categoryPermissionsFromJson(json: HostClient.json(wire))
    }
}
