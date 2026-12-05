import Foundation

extension AthleticStandardError {
    /// The code a desktop caller sees for the same failure, such as `stale` or
    /// `invalid` (D329). `malformed_json`, `unknown_shape`, and `closed` exist only in
    /// the phone library.
    public var code: String {
        switch self {
        case .MalformedJson: "malformed_json"
        case .UnknownShape: "unknown_shape"
        case .Invalid: "invalid"
        case .NotFound: "not_found"
        case .Stale: "stale"
        case .Refused: "refused"
        case .MigrationRequired: "migration_required"
        case .Database: "database"
        case .Io: "io"
        case .Failed: "error"
        case .Closed: "closed"
        }
    }

    /// The desktop message, unchanged.
    public var detail: String {
        switch self {
        case let .MalformedJson(detail), let .UnknownShape(detail), let .NotFound(detail),
            let .Stale(detail), let .Refused(detail), let .Database(detail), let .Io(detail),
            let .Failed(detail), let .Closed(detail):
            detail
        case let .Invalid(detail, _), let .MigrationRequired(detail, _):
            detail
        }
    }

    /// The validation issues of an `Invalid` failure, in the desktop order.
    public var issues: [ValidationIssue] {
        if case let .Invalid(_, issues) = self { return issues }
        return []
    }
}
