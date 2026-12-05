// swift-tools-version: 6.0
// Athletic Standard for iPhone apps (D325, D331, D332).
//
// Apps add this repository by version, such as 3.1.0. A release's tag names a commit
// whose binary target below is the XCFramework on the GitHub release, by address and
// checksum, and which adds the generated Swift. On every other commit the binary
// target is the XCFramework that mobile/scripts/build-apple.sh writes, for
// development and tests. The release changes only that line.

import PackageDescription

let package = Package(
    name: "AthleticStandard",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "AthleticStandard", targets: ["AthleticStandard"]),
        .library(name: "AthleticStandardHost", targets: ["AthleticStandardHost"]),
    ],
    targets: [
        .binaryTarget(name: "AthleticStandardFFI", url: "https://github.com/mwhitham/ath/releases/download/v3.1.0/AthleticStandardFFI-3.1.0.xcframework.zip", checksum: "29cd750a1c24d5c8aba4410df77e54b1747a724c64196b73713d70cc9376d451"),
        .target(
            name: "AthleticStandard",
            dependencies: ["AthleticStandardFFI"],
            path: "mobile/swift/Sources/AthleticStandard",
            linkerSettings: [.linkedFramework("CoreFoundation"), .linkedLibrary("iconv")]
        ),
        // The optional client for ath-host, with browser sign-in (D330). Local files
        // never need it. It reads and writes the generated record types.
        .target(
            name: "AthleticStandardHost", dependencies: ["AthleticStandard"],
            path: "mobile/swift/Sources/AthleticStandardHost"),
        // The runnable example (`swift run AthleticStandardExample` on a Mac). An app
        // that adds this package never builds it.
        .executableTarget(
            name: "AthleticStandardExample", dependencies: ["AthleticStandard", "AthleticStandardHost"],
            path: "mobile/swift/Examples/AthleticStandardExample"),
        .testTarget(
            name: "AthleticStandardTests", dependencies: ["AthleticStandard"],
            path: "mobile/swift/Tests/AthleticStandardTests"),
        .testTarget(
            name: "AthleticStandardHostTests", dependencies: ["AthleticStandard", "AthleticStandardHost"],
            path: "mobile/swift/Tests/AthleticStandardHostTests"),
        // Runs the example's code, which the Swift guide shows.
        .testTarget(
            name: "AthleticStandardExampleTests", dependencies: ["AthleticStandard", "AthleticStandardExample"],
            path: "mobile/swift/Tests/AthleticStandardExampleTests"),
    ]
)
