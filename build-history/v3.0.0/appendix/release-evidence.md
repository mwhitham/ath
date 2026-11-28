# Version 3.0.0 release evidence

This is the evidence for the release gates of 3.0.0 (spec section 14) and build step
11. It was gathered on 2026-11-28 on an Apple silicon Mac (arm64) running macOS
26.6.2, with Rust 1.100.0, Node 25.6.1, and the `sqlite3` program that ships with
macOS (3.51.0). All data was invented. No live provider account was used.

## 1. Checks

| Check | Result |
|---|---|
| `cargo fmt --check` | Passes. |
| `cargo clippy --all-targets -- -D warnings` | Passes, for the core, the library, the CLI, `ath-host`, and the WebAssembly wrapper. |
| `cargo test` (workspace) | 910 passed, 0 failed, 18 ignored. The ignored tests are the full-size runs below, the tests that need a libSQL server, and the WebAssembly gate, which builds the module. |
| `npm ci`, `npm run typecheck`, `npm test` | 105 passed, 1 skipped (a Windows-only test). Includes the host client against a real `ath-host`. |

## 2. The gates

| Gate | Where | Result |
|---|---|---|
| 1. Finding one minute | `tests/recordings.rs`, and the stock `sqlite3` run in section 3 | Passes. |
| 2. Interrupted uploads | `host/tests/staged_writes.rs` | Passes in directory mode and in remote mode with two host copies. A three-hour ride with eight recordings (24 pieces, 86,400 readings) and a 24-hour ride (24 pieces, 86,400 readings) were interrupted at several points: an early commit, a resent piece, a conflicting piece, a missing piece, and pieces sent out of order. Each finished exactly once, and nothing was visible on either host copy before its commit. |
| 3. Complete round trip | `tests/recordings.rs`, `gate_3_a_corrected_recording_round_trips_and_a_route_erases_alone` | Passes. |
| 4. Migration | `tests/record_3_0_0.rs`, `tests/migration.rs`, `host/tests/migrate.rs` | Passes locally, through `ath-host migrate` in both modes, and on a libSQL server (sqld 0.24.32): the invented 2.1.0 demo at step 7 moved to step 8 on the server in 0.55 s with every step-7 row unchanged. |
| 5. One engine | `tests/wasm_gate.rs` | Passes: 7,452 requests, 0 different. The module is 1,793,956 bytes. |
| 6. A synthetic journey | `host/tests/journey.rs` | Passes: 6 versioned references and 4 record IDs in the restored record all resolve. |

The host's qualification suite (`host/tests/host_api.rs`) also passes on the same
libSQL server: its scenarios in 5.9 s, and a report save in 53 ms (median) and 108 ms
(slowest).

## 3. Gate 1 with a separate client

The five-year test (`gate_1_one_minute_is_found_among_five_years_of_recordings`,
run in release with `ATH_GATE_1_KEEP` set) wrote 1,825 daily one-hour power
recordings at one reading a second: 6,570,000 readings in 21,900 blocks, a 123 MB
file. It read the minute from 1 block in 0.9 ms.

The stock `sqlite3` program then ran the documented query
(`RANGE_BLOCKS_SQL`, SPEC.md section 7.2) on the same file, with the minute's bounds
written in. It used nothing from Athletic Standard but the published SQL.

- The query plan searched `device_recording_blocks_current_idx` on quantity and
  `first_ms`, then the recording by its key.
- `.scanstats on` showed the index search visited 7 of the 21,900 blocks and
  returned 1.
- The block held the minute's 60 readings; their sum matched the value worked out
  by hand.
- The whole `sqlite3` command, start to finish, took about 0.01 s.

A read-only open (`sqlite3 -readonly`) refused the file, because a database in WAL
mode needs its `-shm` file and a read-only open cannot make one. The run opened it
normally and ran only `SELECT` statements.

## 4. Found and fixed while gathering this evidence

- **`ath-host migrate` on a libSQL server.** Foreign keys stayed on inside the
  migration's transaction, so step 8 could not run. The libSQL client sends a
  statement outside a transaction on its own stream, so the pragma sent first was
  lost. The pragma and `BEGIN IMMEDIATE` now go in one batch, the transaction checks
  that foreign keys are off, and a failure rolls it back.
- **The guides.** An independent reader followed the three guides in a clean
  checkout. The calculation guide and the upgrade guide could not be followed as
  written; both were fixed (progress.md, step 10).

## 5. Not verified

- Sign-in through a real provider. The tests use an invented provider and a fixed
  test-only key.
- `ath --update` and installation from npm. Nothing was published.
- Turso Cloud and real S3-compatible buckets. The bucket in the tests is a stand-in
  that ignores signatures.
- `ath host` against a host other than `ath-host`. The test kit fails an invented
  host whose export is wrong (`host/tests/test_kit.rs`), but no outside host was
  checked.
- The staged-write, sync, and test-kit scenarios on a libSQL server. They ran in
  remote mode against a local file in place of the server.

## 6. iPhone and Android packages

The phone packages (D325–D333, build steps 12 to 17) were built and tested on the same
Mac on 2026-11-28 with synthetic data. Each staging run writes `apple-report.json` and
`android-report.json` with the hashes, the source commit, the targets, and the tool
versions; the release job adds both to the GitHub release.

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

Not verified:

- The iPhone simulator. Xcode's license was not accepted on the build machine, so
  `xcodebuild` and `simctl` could not run. The `mobile-apple` CI job runs it.
- The iCloud Drive picker on a signed-in device.
- The system browser sheets with a person, and a live WorkOS environment (issue 57).
- The CI jobs and the release workflows. They were written in this build but have not
  run on GitHub.
- Publication. The Maven namespace, the Swift package repository, and the publishing
  credentials belong to the maintainer.
