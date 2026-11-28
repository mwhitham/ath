import AthleticStandard
import Foundation
import Testing

/// Every recorded model vector, through the Swift package, compared with the
/// desktop outcome in the fixture bundle (D333).
struct ModelVectorTests {
    @Test func everyModelVectorMatchesTheDesktop() throws {
        let suite = try FixtureBundle.suite("model-vectors")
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
            let name = item["name"] as! String
            let input = Data((item["input_text"] as! String).utf8)
            let expectedIssues = item["issues"] as! [String]
            let expectedOutput = (item["output_text"] as? String).map { Data($0.utf8) }
            do {
                let output = try validate(shape: schema, json: input)
                if !expectedIssues.isEmpty || output != expectedOutput {
                    failures.append("\(schema) / \(name): accepted, expected \(expectedIssues)")
                }
            } catch let error as AthleticStandardError {
                let issues = error.issues.map(FixtureBundle.text)
                if error.code != "invalid" || issues != expectedIssues {
                    failures.append("\(schema) / \(name): \(error.code) \(issues), expected \(expectedIssues)")
                }
            }
        }
        print("model-vectors: \(run) run, \(skipped) skipped, \(failures.count) failed")
        #expect(run == counts["run"])
        #expect(skipped == counts["skipped"])
        #expect(cases.count == counts["cases"])
        #expect(failures.isEmpty, "\(failures.prefix(20).joined(separator: "\n"))")
    }
}
