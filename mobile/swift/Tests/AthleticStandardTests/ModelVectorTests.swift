import AthleticStandard
import Foundation
import Testing

/// Every recorded model vector and every coaching record example, through the
/// Swift package, compared with the desktop outcome in the fixture bundle (D333).
struct ModelVectorTests {
    /// Run one validation suite and return its failures.
    static func run(_ name: String) throws -> [String] {
        let suite = try FixtureBundle.suite(name)
        let cases = try #require(suite["cases"] as? [[String: Any]])
        let counts = try #require(suite["counts"] as? [String: Int])
        var run = 0
        var skipped = 0
        var failures: [String] = []
        for item in cases {
            if item["skip"] is String {
                skipped += 1
                continue
            }
            run += 1
            let schema = item["schema"] as! String
            let caseName = item["name"] as! String
            let input = Data((item["input_text"] as! String).utf8)
            let expectedIssues = item["issues"] as! [String]
            let expectedOutput = (item["output_text"] as? String).map { Data($0.utf8) }
            do {
                let output = try validate(shape: schema, json: input)
                if !expectedIssues.isEmpty || output != expectedOutput {
                    failures.append("\(schema) / \(caseName): accepted, expected \(expectedIssues)")
                }
            } catch let error as AthleticStandardError {
                let issues = error.issues.map(FixtureBundle.text)
                if error.code != "invalid" || issues != expectedIssues {
                    failures.append("\(schema) / \(caseName): \(error.code) \(issues), expected \(expectedIssues)")
                }
            }
        }
        print("\(name): \(run) run, \(skipped) skipped, \(failures.count) failed")
        #expect(run == counts["run"])
        #expect(skipped == counts["skipped"])
        #expect(cases.count == counts["cases"])
        return failures
    }

    @Test func everyModelVectorMatchesTheDesktop() throws {
        let failures = try Self.run("model-vectors")
        #expect(failures.isEmpty, "\(failures.prefix(20).joined(separator: "\n"))")
    }

    @Test func everyCoachingRecordExampleMatchesTheDesktop() throws {
        let failures = try Self.run("coaching-records")
        #expect(failures.isEmpty, "\(failures.prefix(20).joined(separator: "\n"))")
    }
}
