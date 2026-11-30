// swift-tools-version: 6.0
// Athletic Standard for iPhone apps (D325, D331).
//
// This manifest builds against the XCFramework that mobile/scripts/build-apple.sh
// writes to build/. Released versions come from a separate package repository whose
// manifest names the release asset by address and checksum (D332).

import PackageDescription

let package = Package(
    name: "AthleticStandard",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "AthleticStandard", targets: ["AthleticStandard"]),
        .library(name: "AthleticStandardHost", targets: ["AthleticStandardHost"]),
    ],
    targets: [
        .binaryTarget(name: "AthleticStandardFFI", path: "build/AthleticStandardFFI.xcframework"),
        .target(
            name: "AthleticStandard",
            dependencies: ["AthleticStandardFFI"],
            linkerSettings: [.linkedFramework("CoreFoundation"), .linkedLibrary("iconv")]
        ),
        // The optional client for ath-host, with browser sign-in (D330). Local files
        // never need it. It reads and writes the generated record types.
        .target(name: "AthleticStandardHost", dependencies: ["AthleticStandard"]),
        // The runnable example (`swift run AthleticStandardExample` on a Mac). Releases
        // do not carry it.
        .executableTarget(
            name: "AthleticStandardExample", dependencies: ["AthleticStandard", "AthleticStandardHost"],
            path: "Examples/AthleticStandardExample"),
        .testTarget(name: "AthleticStandardTests", dependencies: ["AthleticStandard"]),
        .testTarget(name: "AthleticStandardHostTests", dependencies: ["AthleticStandard", "AthleticStandardHost"]),
    ]
)
