# Version 3.1.0 release evidence

This is the evidence for the release gates of 3.1.0 ([spec](../spec.md) section 3). It
was gathered on an Apple silicon Mac (arm64) with synthetic data. No live provider
account was used. Each staging run writes `apple-report.json` and `android-report.json`
with the hashes, the source commit, the targets, and the tool versions; the release job
adds both to the GitHub release.

## 1. Checks

| Check | Result |
|---|---|
| Model vectors through each binding | 7,399 cases: 7,285 run, 114 skipped for the four documented reasons, 0 failed |
| Coaching record examples | 20 blocks, 53 shape checks, 0 failed |
| Calculations through the database | 49 cases, 113 requests, 0 differences from the desktop |
| Calculations through the memory snapshot | 99 requests match the desktop; 14 that read device recordings or intensity references get the documented refusal (D326) |
| Both calculation readers on the desktop | 42 worked examples and 71 case requests: 30 and 69 match, 12 and 2 get the documented refusal; the 100,000-input limit holds on both |
| Swift package installed by version from a staged repository, on macOS | 25 tests passed: 20 package tests and 5 host tests |
| Android library installed by coordinate, API 36 (4 KB pages) and API 37.1 (16 KB pages) emulators | 25 tests passed on each, in a debug build and in a shrunk release build |
| 16 KB alignment of every native library in the shrunk release APK | 4 of 4 libraries aligned (both ABIs of the library and of JNA) |
| Desktop round trip | Passed on macOS and on both emulators: the desktop `ath` created the file, the phone library corrected a reading, and the desktop `ath` found the edit at revision 2, revision 1 kept, and a passing `ath check` |
| XCFramework zip | Two staging runs gave the same bytes |
| The whole workspace after the phone work | `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass; `cargo test` (workspace) gives 939 passed, 0 failed, 18 ignored; npm gives 105 passed, 1 skipped (a Windows-only test); the WebAssembly gate (gate 5) passes |

## 2. Not verified

- The iPhone simulator. Xcode's license was not accepted on the build machine, so
  `xcodebuild` and `simctl` could not run. The `mobile-apple` CI job runs it.
- The iCloud Drive picker on a signed-in device.
- The system browser sheets with a person, and a live WorkOS environment (issue 57).
- The CI jobs and the release workflows. They were written in this build but have not
  run on GitHub.
- Publication. The Maven namespace, the Swift package repository, and the publishing
  credentials belong to the maintainer.
