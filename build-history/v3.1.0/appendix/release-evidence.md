# Version 3.1.0 release evidence

This is the evidence for the release gates of 3.1.0 ([spec](../spec.md) section 3). It
was gathered on 2026-11-30 on an Apple silicon Mac (arm64) with Rust 1.100.0 and Swift
6.4, from commit `c1cc8e0` of the build, with synthetic data. (The run named the commit
`797813b`; the branch was then rebased onto two npm lockfile updates on `main`.) No live
provider account was used. An earlier run, from commit `c075431` before the typed
records (D329), gave the same results for every check it shared with this one.
Each staging run writes `apple-report.json` and `android-report.json` with the hashes,
the source commit, the targets, and the tool versions; the release job adds both to the
GitHub release.

## 1. Checks

| Check | Result |
|---|---|
| Model vectors through each binding | 7,399 cases: 7,285 run, 114 skipped for the four documented reasons, 0 failed |
| Coaching record examples | 20 blocks, 53 shape checks, 0 failed |
| Calculations through the database | 49 cases, 113 requests, 0 differences from the desktop |
| Calculations through the memory snapshot | 99 requests match the desktop; 14 that read device recordings or intensity references get the documented refusal (D326) |
| Both calculation readers on the desktop | 42 worked examples and 71 case requests: 30 and 69 match, 12 and 2 get the documented refusal; the 100,000-input limit holds on both |
| Swift package installed by version from a tagged clone of this repository with the release commit staged, on macOS | 33 tests passed: 28 package tests and 5 host tests |
| Swift package from the repository root, on macOS | 38 tests passed: 28 package tests, 5 host tests, and 5 example tests |
| Android library installed by coordinate in the example app, API 36 (4 KB pages) and API 37.1 (16 KB pages) emulators | 37 tests passed on each, in a debug build and in a shrunk release build: the library's 32 and the example's 5 |
| Android library from source, the same two emulators | 32 tests passed on each |
| Guides | 37 code samples in the Swift and Android guides match the example apps' marked regions; every region is shown |
| 16 KB alignment of every native library in the shrunk release APK | 4 of 4 libraries aligned (both ABIs of the library and of JNA) |
| Desktop round trip | Passed on macOS and on both emulators: the desktop `ath` created the file, the phone library corrected a reading, and the desktop `ath` found the edit at revision 2, revision 1 kept, and a passing `ath check` |
| XCFramework zip | Two staging runs gave the same bytes for `AthleticStandardFFI-3.1.0.xcframework.zip` (SHA-256 `4309b67e…912f`) |
| Swift package release commit | Differs from the root `Package.swift` only in the binary target line, and adds the two generated Swift files; the test package resolved version 3.1.0 to it |
| Version | Each binding reports 3.1.0, and an outdated 2.1.0 file migrates to SQL step 9 on macOS and on both emulators |
| The whole workspace | `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass, also without the `cli` feature for the library and the phone crate; `cargo test` (workspace) gives 942 passed, 0 failed, 18 ignored (the 7 terminal tests ran outside the sandbox); npm gives 105 passed, 1 skipped (a Windows-only test); the WebAssembly gate (3.0.0 gate 5) passes |

After the rebase, commit `76f6e8d` added a description to every record and result
type and made the core deny missing documentation. It changes only comments, so the
emulator runs were not repeated. On it: `cargo test` gives 942 passed, 0 failed, 18
ignored; the Swift tests on macOS give 38 passed; the Android library, its tests, and
the example app compile; npm gives 105 passed, 1 skipped; the WebAssembly gate passes;
and every one of the 1,742 items in the generated Swift has a description.

## 2. Found and fixed while gathering this evidence

- **A path check on Windows.** A phone storage test expected the backup path to end in
  `/before-migration.ath.sqlite`. On Windows the path uses `\`, so the check failed
  although the migration worked. It now compares the file name.
- **Two devices sharing one test provider.** The host refresh test asked the test
  sign-in provider to forget every refresh token. When both emulators ran it at once,
  one device could end the other's session between its sign-in and its refresh. The
  provider now forgets only the tokens of the person the test signed in as.

## 3. Not verified

- The iPhone simulator. Xcode's license was not accepted on the build machine, so
  `xcodebuild` and `simctl` could not run. The `mobile-apple` CI job runs it.
- The iCloud Drive picker on a signed-in device.
- The system browser sheets with a person, and a live WorkOS environment (issue 57).
- The CI jobs and the release workflows. They were written in this build but have not
  run on GitHub. The step that builds the Swift package release commit ran only as a
  dry run with a stand-in for `gh`.
- Publication. The Maven namespace and the publishing credentials belong to the
  maintainer.
