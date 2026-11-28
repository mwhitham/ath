# Athletic Standard for iPhone and Android

This folder builds the Athletic Standard library for iPhone and Android apps
([D325](../build-history/v3.0.0/decisions.md#d325-phones-get-the-library-through-uniffi-in-version-300)).
The rules stay in Rust. UniFFI generates the Swift and Kotlin bindings, so an app
gets the same record checks, messages, and results as the desktop `ath` program.

| Folder | What it holds |
|---|---|
| `src/` | The `athleticstandard-mobile` Rust crate: the functions and types the bindings expose. |
| `bindgen/` | `uniffi-bindgen`, built from the same locked UniFFI version. |
| `swift/` | The Swift package `AthleticStandard` for iOS 17 and later, and macOS 14 and later for tests. |
| `android/` | The Android library `ai.athleticstandard:athleticstandard` for API 24 and later. |
| `scripts/` | Build and test scripts for both platforms. |
| `tests/` | Rust tests of the binding, and the exporter that writes the phone test bundle. |

The generated Swift and Kotlin, the XCFramework, and the native Android libraries are
build output. They are not committed
([D327](../build-history/v3.0.0/decisions.md#d327-phones-open-the-same-sqlite-file-through-the-existing-store)).

## What an app can call

- `libraryVersion()`: the version this library writes and reports, such as `3.0.0`.
- `validate(shape:json:)`: check UTF-8 JSON against a published shape, such as
  `CurrentRecord` or `WorkoutSessionData`. It returns the checked JSON, or throws
  `AthleticStandardError.Invalid` with every issue in the desktop order.
- `validateCurrentRecord(json:)`: check one complete current record, including the
  rule that an athlete report never names a source.

Record bodies and results cross as UTF-8 JSON bytes: `Data` in Swift and `ByteArray`
in Kotlin
([D329](../build-history/v3.0.0/decisions.md#d329-values-cross-the-boundary-as-json-text-and-failures-are-typed)).
Every failure is `AthleticStandardError` in Swift and `AthleticStandardException` in
Kotlin. Each has a `code` that matches the desktop error code, a `detail` with the
desktop message, and, for an invalid value, `issues`. An issue's `path` keeps field
names and list positions apart.

## Build

You need the Rust toolchain from `rust-toolchain.toml` with these targets:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios \
  aarch64-apple-darwin x86_64-apple-darwin aarch64-linux-android x86_64-linux-android
```

**Swift.** `mobile/scripts/build-apple.sh [debug|release]` builds the static libraries,
generates the Swift bindings, and writes `mobile/swift/build/AthleticStandardFFI.xcframework`.
It needs Xcode's iPhone SDKs. It does not need Xcode's command-line license, because it
assembles the XCFramework itself.

**Android.** `mobile/android/gradlew :athleticstandard:assembleRelease` runs
`mobile/scripts/build-android.sh`, which builds `libathleticstandard_mobile.so` for
arm64-v8a and x86_64 with NDK 29.0.14206865 and checks that every library is aligned for
16 KB memory pages. Set `ANDROID_HOME` to the SDK and `JAVA_HOME` to JDK 17 or later.
Pass `-Pathleticstandard.rustProfile=debug` for a faster local build.

## Test

The tests run one shared bundle of cases that the desktop library writes
([D333](../build-history/v3.0.0/decisions.md#d333-one-fixture-bundle-tests-every-platform)).
`mobile/tests/fixtures.rs` runs every case through the binding's Rust functions during
`cargo test`, and writes the bundle when `ATH_MOBILE_FIXTURES` names a folder. Each
suite file lists its cases, the expected outcome of each, and the skipped cases with
their documented reasons. A phone run must skip exactly those.

```sh
mobile/scripts/test-apple.sh             # this Mac, then an iPhone simulator
mobile/scripts/test-apple.sh --mac-only  # this Mac only
mobile/scripts/test-android.sh           # a running emulator or a connected phone
```

`test-apple.sh` needs a full Xcode whose license has been accepted for the simulator
run. On this Mac it uses `swift test`.
