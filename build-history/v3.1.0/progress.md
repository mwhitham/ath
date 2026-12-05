# v3.1.0 progress

Status: **built; not released.** The plan is [spec.md](spec.md). Evidence:
[release-evidence.md](appendix/release-evidence.md).

| Step | What | Status |
|---|---|---|
| 1 | Phone library plan, decisions D325–D334 ([plan](appendix/mobile-library-plan.md)) | done |
| 2 | UniFFI crate, validation from the Swift package and the Android library | Mac, iPhone simulator, and Android emulators pass |
| 3 | SQLite on phones: create, open, edit, close, reopen, save a copy, picked documents | Mac, iPhone simulator, and Android emulators pass; iCloud not run |
| 4 | Calculations from memory and SQLite through one reader interface | Mac, iPhone simulator, and Android emulators pass |
| 5 | Host client for Swift and Kotlin with browser sign-in | Mac and two Android emulators pass against a real host; live WorkOS not run |
| 6 | Release packaging, phone test runs, release gate | staged and installed at 3.1.0 on this Mac and in the release check on GitHub; publication not run |
| 7 | Version 3.1.0 and migration step 9 | done |
| 8 | Records and calculation answers as generated Swift and Kotlin types (D329) | Mac, iPhone simulator, and Android emulators pass |
| 9 | The Swift package served from this repository (D332) | staged and installed by version from a tagged clone, on this Mac and on GitHub; the publishing steps not run |
| 10 | App guides, starting-point examples, and the contributor page | the guide check passes; both examples' tests pass on a Mac and on two Android emulators |
| 11 | Fixes found while preparing the review: `zip` security update, calendar-day range bounds (D335), coach record types in SPEC.md, score types in two skills | done |
| 12 | The release check on GitHub | passes, with publishing off, after five fixes to the phone jobs |

The phone work was built on 3.0.0 as build steps 12 to 17, and moved here when 3.0.0
was released without it (D334).

## Step 2: the UniFFI crate and the first phone builds

- `mobile/` is the UniFFI crate (UniFFI 0.33.0), built on D312's core. Its record
  checks run every recorded model vector: 7,399 cases in 140 files, 7,285 run and 114
  skipped for the four documented reasons. The same counts pass in Rust, through the
  Swift package on a Mac (`swift test`), and through the Android library on an API 36
  arm64 emulator.
- The vector exceptions and message changes, including 3.0.0's, moved to
  `tests/vector_rules/`, so the desktop harness and the phone bundle read one list.
- A test checks that the build without storage depends on no SQLite, HTTP, or
  command-line crate, and that `core/src` names no file, network, or process API.
- Both Android libraries pass a 16 KB page alignment check when they are built.
- The XCFramework is assembled by `mobile/scripts/build-apple.sh`, not by
  `xcodebuild -create-xcframework`. The iPhone simulator run needs Xcode's license to be
  accepted on the build machine; it first ran in the release check on GitHub (step 12).

## Step 3: real athlete files on phones

- `Database` in the phone binding holds one open file through the desktop store. Its
  edits run the npm client's record operations in process
  (`protocol::run_in_process`), so the inputs, outputs, refusals, and messages are the
  npm client's. Kotlin names its close `closeDatabase()`, because Kotlin's `close()`
  frees the native object.
- The `athleticstandard` crate's default `cli` feature holds the command line, the
  import readers, the network runtime, prediction and log planning, and package zips.
  The phone build turns it off.
- Phones put app folders behind system links (`/var` on iOS, `/data/user/0` on
  Android). The binding resolves the folder before it opens a file; a database file
  that is itself a link is still refused.
- `PickedDocument` (Swift and Kotlin) copies a picked document into a working folder,
  records its SHA-256, and saves back a verified single-file copy only if the document
  still has that content. Tests cover a document changed by another device, a provider
  that refuses the write, and resuming after a restart.
- An outdated 2.1.0 file is refused until it is migrated, after a verified backup, to
  the program's SQL step: step 8 when this was built, step 9 after step 7.
- The desktop round trip runs on each platform: the desktop `ath` creates the file, the
  phone library corrects one reading, closes and resumes the file, and saves it, and the
  desktop `ath` checks the saved file. Results are in step 6.
- Not run: the iPhone simulator (it needs Xcode's license accepted on this machine),
  and the iCloud Drive picker on a signed-in device.

## Step 4: calculations from memory and from a file

- The calculation settings, methods, range arithmetic, receipts, calendar rules, and
  shipped skills moved into the core, with the 3.0.0 workout operations, their
  results, and the threshold outcomes. The desktop keeps the SQL in
  `src/calculate/sqlite.rs`, `recorded.rs`, `recorded_inputs.rs`, and `window.rs`,
  unchanged, and every existing calculation, golden, and query-plan test passed
  without a change to an expected value.
- `tests/calculate_readers.rs` runs the 42 worked examples and 71 requests over seven
  synthetic cases on both readers and compares the complete results. The cases cover
  equal times, deleted records and a deleted source, a manual source, a corrected
  record, both Chicago clock changes, a missing profile timezone, provider periods with
  several periods in one record and periods that start before local midnight, two
  summaries of one type in one session, mixed units, workout drift on a deleted
  session, linked and removed workouts, edited, malformed, coaching, and range skill
  text, and the receipt cap at 1,000 and 1,001 inputs.
- A memory snapshot does not hold device recordings, so the methods that read
  recordings or intensity references are refused from memory with a message that says
  to run them on a database (D326). 12 worked examples and 2 case requests get that
  refusal; the test checks its exact text. The other 30 examples and 69 requests match.
- The input limit holds on both readers at 100,000 inputs and refuses 100,001.
- The phone bundle's calculation suite has 49 cases and 113 requests. Through the
  database, all of them match the desktop. Through the memory snapshot, 99 match and
  14 give the documented refusal. Both hold in Rust, in the Swift package on a Mac,
  and in the Android library on both emulators. The coaching suite checks the 20
  record-example blocks as 53 shape checks.
- `applyWith` on a snapshot and on a `Database` takes the options of
  `ath apply --set`, so a phone runs the threshold methods on a file.
- Building `ath` alone (`cargo check -p athleticstandard --bin ath`) failed, because
  the root manifest did not turn on the `ureq` JSON and `uuid` v4 features the sign-in
  runtime uses; a workspace build got them from `host/`. The `cli` feature now turns
  them on.
- One clock fallback remains in range arithmetic: a calendar date that does not read
  falls back to today. The calendar range check refuses such a date first, so no
  request reaches it.

## Step 5: the host client with browser sign-in

- The Swift package gains the `AthleticStandardHost` module, built from the example
  client with the owner record routes, changes, export, app connections, and prepared
  writes. The Android library gains `ai.athleticstandard.host` with the same calls.
- Sign-in is the library's own code on the platform browser APIs: discovery, S256
  PKCE, a `state` check, the code exchange with `resource`, refresh with rotation, and
  sign-out. Tokens are kept in the Keychain on iOS and in a file encrypted with an
  Android Keystore key.
- `host/examples/test-sign-in-provider.rs` is a test-only provider that answers like
  the WorkOS recipe: `client_id` in the token, the audience from `resource`, and
  rotated refresh tokens. It signs with the fixed test key.
- Against a real `ath-host`, the Swift tests on a Mac and the Kotlin tests on both
  Android emulators each pass five cases: sign-in and owner writes with a retried
  write, a stale correction, and a key reused for another request; refresh and a
  refused refresh; a cancelled sign-in and callbacks with another `state` or address;
  a revoked coach and a disconnected app; and a token supplied by the app.
- Not run: the system browser sheets (`ASWebAuthenticationSession`, Custom Tabs) with a
  person, and a live WorkOS environment with expired, wrong-audience, wrong-issuer,
  and wrong-app tokens. Both belong with issue 57 and need a WorkOS test environment
  and registered public apps.

## Step 6: release packaging and the phone release gate

- `mobile/scripts/stage-apple.sh` and `mobile/scripts/stage-android.sh` build the
  release packages, install them the way an app does, and run every phone test
  through the installed copy. Results are in
  [release-evidence.md](appendix/release-evidence.md).
- The Android example app (then named the consumer app) keeps only the library's two
  ABIs, because JNA carries more. Its shrunk release build needed two test-only rules,
  both in the example: the
  AndroidX test libraries name annotation classes they do not ship, and the test APK
  uses the app's copies of the Kotlin standard library and `androidx.tracing`. The
  library's own consumer rules needed no change.
- The `mobile-apple` and `mobile-android` jobs in `validate.yml` first passed on
  GitHub in step 12. The `publish-mobile` job in `release-cross-platform.yml` and
  `release-mobile-packages.yml` run only for a release. The 16 KB emulator run is
  local only: GitHub's Linux runners have no 16 KB x86_64 image.
- Runnable examples: the Android example app, and `swift run AthleticStandardExample`.
  Step 10 split both by task and added tests that run their code.

## Step 7: version 3.1.0 and migration step 9

- The program, the record, the database, the npm package, the crates, and the phone
  packages are 3.1.0 (D334). New records, packages, and databases declare it; 3.0.0
  packages and databases are still read, imported, and migrated.
- Migration step 9 (`spec/sql/migrations/009-version-3-1-0.sql`) sets
  `athleticstandard_version` to 3.1.0 and changes no table. A test runs it as a file
  after step 8, as a direct-SQL client would. The demo database changed only in its
  metadata row.
- 3.0.0 is released, so its migration, its three JSON Schemas, and its host API
  description are pinned (`tests/published_files.rs`). The generated 3.1.0 schemas
  match the 3.0.0 files except for the version list and the schema IDs, and a test
  checks the published 3.0.0 files against 2.1.3.
- The 31 calculation skills of 3.0.0 joined the list of released files, so
  `ath skill install` replaces an unedited 3.0.0 copy and keeps an edited one (D231).
- `SPEC.md`, the README, the hosting guide, `AGENTS.md`, and every skill name 3.1.0.

## Step 8: records and answers as Swift and Kotlin types

- D329 changed: every record type, part of a record, list of allowed values, the
  record wrapper, and every calculation answer is a generated Swift and Kotlin type.
  The core marks them under an optional `uniffi` feature that only the phone crate
  turns on, so the desktop program and the WebAssembly build are unchanged.
- Model fields that hold any JSON are the named types `JsonObject` and `JsonValue`,
  which cross as JSON text. Result types that UniFFI cannot carry changed shape
  without changing their JSON: counts are `u64`, fixed names are `String`, readings
  around the best power are `(offset, value)` pairs, and a threshold answer is one
  untagged enum. Every desktop JSON golden is unchanged.
- Phone writes take the types and run the npm client's request through the same
  protocol operation. Reads check the stored JSON as a complete record. The
  calculation bundle compares the typed answers, turned back into JSON, with the
  desktop's bytes.
- An app keeps its own values as extensions: `extensionJson` and `withExtensionJson`
  read and set one key, with the key and limit checks. The Swift package adds
  `Codable` helpers, the Kotlin library adds helpers that take JSON text, and both
  host clients read and write the typed records.
- In Swift both generated files compile into one module with one C module; records
  have `var` fields and lists of allowed values are `CaseIterable`. In Kotlin the
  core's types are in `ai.athleticstandard.core` and records change through `copy`.

## Step 9: the Swift package in this repository

- D332 changed: apps add `https://github.com/mwhitham/ath` by version. The root
  `Package.swift` builds the package from `mobile/swift/`. On `main` its binary target
  is the locally built XCFramework.
- A release from `main` tags one commit on top of the tested commit, which changes the
  binary target line to the zip on the GitHub release, with its checksum, and adds
  the generated Swift. The release workflow builds that commit through the GitHub API.
  A release from a pushed tag cannot, and says so.
- `stage-apple.sh` stages the same commit in a clone of this repository, tagged
  `v<version>`, and a test package installs it by version. The separate package
  repository, its token, and its templates are gone.

## Step 10: app guides and examples

- `mobile/README.md` follows the eight steps of building an app. The Swift guide
  (`mobile/swift/README.md`) and the Android guide (`mobile/android/README.md`) show
  each call. `mobile/tests/guides.rs` checks that each of their 37 code samples is a
  marked region of an example file, unchanged, and that every region is shown.
- The examples are split by task (records, calculations, app values, picked files,
  the host), each with a README that says how to start an app from it. Five tests in
  each run the examples' code. The Android consumer app is now `mobile/android/example`.
- The phone crate and the core deny missing documentation, so every call, type,
  field, and case an app sees has a description in Xcode and Android Studio. Each
  value of a list of allowed values also says how it is stored.
- `mobile/CONTRIBUTING.md` holds the build, test, and release notes. The main README
  has a "Build an app" section.

## Step 11: fixes found while preparing the review

- `zip` 2.6.1 had open security advisories (two critical, two high, one medium). It is
  now 9.9.0. In zip 9 reading an entry's name can fail, and the library stops reading
  an entry at its declared size by itself; the import safety test accepts either
  refusal. The `rustls`, `rustls-webpki`, and `libsql-sqlite3-parser` advisories come
  only through `libsql` 0.10.0 in `ath-host`, the newest release, so they wait for it.
- A calendar-day `--from` or `--to` on a range calculation now covers the whole day in
  the request's or the profile's time zone (D335). Before, a calculation that did not
  group compared the day as text and left out the last day.
- SPEC.md said in three places that a coach writes only coaching notes, plans, and
  planned sessions. Since 3.0.0 a coach also writes intensity references, events, and
  approvals, as SPEC.md section 6 and the code say.
- The tool skill's grading reference and the CrossFit skill's records reference listed
  three score types. There are six: `power`, `distance`, and `energy` were added in
  3.0.0.
- The `training_impact` question ("did it change your training: full, reduced, or
  none?") could be read two ways. D336 states that the values say how much the
  athlete trained, and `ath log` now asks it that way.

## Step 12: the release check on GitHub

The release check (`release-cross-platform.yml` with publishing off, which runs every
job of `validate.yml`) had never run the phone jobs. Its first runs on this branch
found five problems, each fixed in its own commit:

- The phone dependency test read crates offline that a fresh runner had not
  downloaded: an Android-only crate, and on Windows a Windows-only one. It now runs
  `cargo fetch --locked` first.
- The Android job waited until its 90-minute limit: `avdmanager` and the emulator
  used different folders for virtual devices, and `adb wait-for-device` never gave
  up. `start-emulator.sh` now gives both tools the same folder, stops after 10
  minutes or when the emulator exits, and prints the emulator's log.
- The iPhone job stopped before its Swift tests: macOS bash 3.2 treats an empty list
  as unset under `set -u`. Both Swift test scripts now expand it safely.
- The iPhone simulator step named a scheme Xcode does not make.
  `mobile/scripts/xcode-test-scheme.sh` lists the package's schemes and picks the one
  that runs every test.
- A failed phone job now prints and uploads its logs.

The fourth run passed every job, on commit `cc35116`: the tests on Linux, macOS, and
Windows; the release builds and archive checks; the npm checks; the iPhone package
installed by version on a Mac with Xcode 16.4 (33 tests) and on an iPhone simulator,
with the desktop round trip on both; and the Android library installed by coordinate
on an API 36 emulator in debug and shrunk release builds, with 16 KB alignment and
the round trip. Publishing was off, so the publishing steps and
`release-mobile-packages.yml` still wait for a real release.

