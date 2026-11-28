import AthleticStandard
import Foundation

/// The desktop fixture bundle (D333). `ATH_MOBILE_FIXTURES` names the folder that
/// `mobile/tests/fixtures.rs` wrote. `mobile/scripts/test-apple.sh` sets it.
enum FixtureBundle {
    struct Missing: Error, CustomStringConvertible {
        let description: String
    }

    static func suite(_ name: String) throws -> [String: Any] {
        guard let folder = ProcessInfo.processInfo.environment["ATH_MOBILE_FIXTURES"] else {
            throw Missing(description: "set ATH_MOBILE_FIXTURES to the folder mobile/tests/fixtures.rs writes")
        }
        let url = URL(fileURLWithPath: folder).appendingPathComponent("\(name).json")
        let data = try Data(contentsOf: url)
        guard let suite = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw Missing(description: "\(url.path) is not a suite object")
        }
        return suite
    }

    /// One issue as the bundle prints it: `[path] code message`.
    static func text(_ issue: ValidationIssue) -> String {
        let path = issue.path.map { segment in
            switch segment {
            case let .field(name): name
            case let .position(index): String(index)
            }
        }
        return "[\(path.joined(separator: "."))] \(issue.code) \(issue.message)"
    }
}
