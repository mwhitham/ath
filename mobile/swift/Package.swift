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
    ],
    targets: [
        .binaryTarget(name: "AthleticStandardFFI", path: "build/AthleticStandardFFI.xcframework"),
        .target(
            name: "AthleticStandard",
            dependencies: ["AthleticStandardFFI"],
            linkerSettings: [.linkedFramework("CoreFoundation"), .linkedLibrary("iconv")]
        ),
        .testTarget(name: "AthleticStandardTests", dependencies: ["AthleticStandard"]),
    ]
)
