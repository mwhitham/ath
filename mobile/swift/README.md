# Athletic Standard for iPhone apps

This folder holds the Swift package's sources, its tests, and the example app. The
package's manifest is `Package.swift` at the repository root.

The guide for iPhone app developers is on the docs site. Start at
[Add the package](https://ath.fit/docs/developers/mobile/iphone/add-the-package). The
[phone library reference](https://ath.fit/docs/developers/api/phone) lists every type and
function. The pages are in
[`docs/developers/mobile/iphone/`](../../docs/developers/mobile/iphone/) in this
repository.

The package supports iOS 17 and later, and macOS 14 and later. It needs Xcode 16 or
later, for Swift 6. In a `Package.swift`:

```swift
dependencies: [.package(url: "https://github.com/mwhitham/ath", from: "3.2.1")],
```

| Folder | What it holds |
|---|---|
| `Sources/AthleticStandard/` | The hand-written Swift around the generated bindings: picked documents, app values on a record, and error codes. |
| `Sources/AthleticStandardHost/` | The optional client for `ath-host`, with browser sign-in. |
| `Tests/` | The package tests, the host client tests, and the tests that run the example. |
| `Examples/AthleticStandardExample/` | The [example app](Examples/AthleticStandardExample/README.md). The guide's code samples come from it. |

The generated Swift and the native library are build output.
[`mobile/CONTRIBUTING.md`](../CONTRIBUTING.md) says how to build and test them.
