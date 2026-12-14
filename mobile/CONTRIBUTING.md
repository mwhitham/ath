# Working on the phone library

This page is for changing the library itself. To build an app with it, read the
[app guides](https://ath.fit/docs/developers/mobile/what-the-phone-library-includes),
which are in `docs/developers/mobile/`.

| Folder | What it holds |
|---|---|
| `src/` | The `athleticstandard-mobile` Rust crate: the calls and types the bindings expose. |
| `bindgen/` | `uniffi-bindgen`, built from the same locked UniFFI version. |
| `swift/` | The Swift package's sources, tests, and example. Its manifest is `Package.swift` at the repository root. |
| `android/` | The Android library `ai.athleticstandard:athleticstandard`, and the example app in `android/example/`. |
| `scripts/` | Build, test, and release scripts for both platforms. |
| `tests/` | Rust tests of the binding, the exporter that writes the phone test bundle, and the guide check. |

## How the bindings are made

UniFFI generates Swift and Kotlin from two crates
([D325](../build-history/v3.1.0/decisions.md#d325-phones-get-the-library-through-uniffi-in-version-310),
[D329](../build-history/v3.1.0/decisions.md#d329-records-and-results-are-generated-swift-and-kotlin-types)):

- `athleticstandard-core` marks its record and result types under its `uniffi`
  feature. Only this crate turns the feature on. `core/uniffi.toml` names them: in
  Swift they join the `AthleticStandard` module, and in Kotlin they are in
  `ai.athleticstandard.core`.
- `athleticstandard-mobile` holds the calls: `Database`, `RecordSnapshot`, the
  converters, and the extension calls. `mobile/uniffi.toml` names them.

A Rust doc comment becomes the Swift or Kotlin documentation that Xcode and Android
Studio show. Both crates deny missing documentation (`#![deny(missing_docs)]` in
`core/src/lib.rs` and `mobile/src/lib.rs`), so every call, type, field, and case an app
sees has a description. Each value of a list of allowed values also says how it is
stored, such as ``Stored as `import_time`.``; write that line for a new value too.

The generated Swift and Kotlin, the XCFramework, and the native Android libraries are
build output and are not committed
([D327](../build-history/v3.1.0/decisions.md#d327-phones-open-the-same-sqlite-file-through-the-existing-store)).

A phone write builds the npm client's JSON request and runs the same protocol
operation as the desktop, so a rule changes in one place.

## Build

You need the Rust toolchain from `rust-toolchain.toml` with these targets:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios \
  aarch64-apple-darwin x86_64-apple-darwin aarch64-linux-android x86_64-linux-android
```

**Swift.** `mobile/scripts/build-apple.sh [debug|release]` builds the static
libraries, generates the Swift, and writes
`mobile/swift/build/AthleticStandardFFI.xcframework`. The root `Package.swift` uses it
on every commit except a release's. It needs Xcode's iPhone SDKs. It does not need
Xcode's command-line license, because it assembles the XCFramework itself.

**Android.** `mobile/android/gradlew :athleticstandard:assembleRelease` runs
`mobile/scripts/build-android.sh`, which builds `libathleticstandard_mobile.so` for
arm64-v8a and x86_64 with NDK 29.0.14206865 and checks that every library is aligned
for 16 KB memory pages. Set `ANDROID_HOME` to the SDK and `JAVA_HOME` to JDK 17 or
later. Pass `-Pathleticstandard.rustProfile=debug` for a faster local build.

## Test

The tests run one shared bundle of cases that the desktop library writes
([D333](../build-history/v3.1.0/decisions.md#d333-one-fixture-bundle-tests-every-platform)).
`mobile/tests/fixtures.rs` runs every case through the binding's Rust functions during
`cargo test`, and writes the bundle when `ATH_MOBILE_FIXTURES` names a folder. Each
suite file lists its cases, the expected outcome of each, and the skipped cases with
their documented reasons. A phone run must skip exactly those.

```sh
mobile/scripts/test-apple.sh             # this Mac, then an iPhone simulator
mobile/scripts/test-apple.sh --mac-only  # this Mac only
mobile/scripts/test-android.sh           # a running emulator or a connected phone
```

Both scripts also run the desktop round trip. `mobile/scripts/roundtrip.sh create` has
the desktop `ath` create a file with one reading. The phone tests open it as a picked
document, correct the reading, close and resume it, and save it. Then
`roundtrip.sh verify` has the desktop `ath` check the saved file: the same database
ID, the reading at revision 2, revision 1 kept, and `ath check` passing.

`test-apple.sh` needs a full Xcode whose license has been accepted for the simulator
run. On a Mac it runs `swift test` from the repository root, including the example's
tests.

**The guides.** `mobile/tests/guides.rs` checks that every code sample on the iPhone
and Android guide pages in `docs/developers/mobile/` is a marked region of an example
file, unchanged. A sample follows a `{/* example: <path>#<name> */}` line, with the
path from the repository root. To change a sample, change the example between its
`// guide: <name>` and `// end guide` lines, then copy the region into the page.

**The host client.** `mobile/scripts/host-test-env.sh` starts a real `ath-host` and
`host/examples/test-sign-in-provider.rs`, a test-only provider that answers like the
WorkOS recipe and signs with the fixed test key. The tests sign in through a stand-in
browser, write with retries, refresh and rotate tokens, and check a stale correction, a
key reused for another request, a cancelled and a foreign callback, a revoked coach,
and a disconnected app. They do not run the system browser or a real WorkOS account;
that check belongs with [issue 57](https://github.com/mwhitham/ath/issues/57).

## Release

Both packages ship with each release and carry its version
([D332](../build-history/v3.1.0/decisions.md#d332-how-the-packages-are-released)).
Publication stays with the maintainer.

- `mobile/scripts/stage-apple.sh <folder>` builds the release XCFramework, zips it with
  fixed file times, and writes the files of the Swift package release commit: the root
  `Package.swift` naming the release asset by address and checksum, and the generated
  Swift. It stages the same commit, pointing at the zip instead, in a clone of this
  repository tagged with the version. A test package resolves the clone by version and
  runs the package tests on this Mac and on an iPhone simulator. `apple-report.json`
  records the hashes, slices, and tool versions.
- `mobile/scripts/stage-android.sh <folder>` publishes the Android library to a local
  Maven repository and checks that its POM declares the JNA runtime. The example app
  in `android/example/` resolves the library by coordinate from there, builds a shrunk
  release APK, checks that every native library in it is aligned for 16 KB pages, and
  runs the library's tests and its own through the installed copy, in a debug and a
  shrunk release build, on every connected device. `android-report.json` records the
  results.
- The `mobile-apple` and `mobile-android` jobs in `.github/workflows/validate.yml` run
  both scripts for every release check. A release from `main` then tags one commit on
  top of the tested commit with the Swift package release files, adds the tested zip
  and both reports to the GitHub release, and uploads the tested Maven bundle to Maven
  Central as a deployment that the maintainer publishes there. With no Central
  credential, it skips that upload and says the release is partial. A release from a
  pushed tag cannot add the Swift package commit, and says so.
- After that, the maintainer runs `.github/workflows/release-mobile-packages.yml` for
  the tag. It checks that the tag's `Package.swift` names the tested zip, and installs
  both packages from their public locations.

Before the first release, the maintainer verifies the `ai.athleticstandard` namespace
on Maven Central and adds the `MAVEN_CENTRAL_USERNAME`, `MAVEN_CENTRAL_PASSWORD`,
`MAVEN_SIGNING_KEY`, and `MAVEN_SIGNING_PASSPHRASE` secrets to the `release`
environment.
