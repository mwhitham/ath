# v3.1.0 decisions

Decisions continue after D324 in [v3.0.0](../v3.0.0/decisions.md). D272–D289 stay
reserved for the Open Wearables plan, which now follows as 3.2.0 (D334). The plan is
[spec.md](spec.md).

## D325. Phones get the library through UniFFI, in version 3.1.0

An iPhone app and an Android app call the Rust library through bindings that UniFFI
generates. The Swift package and the Android library hold no second implementation of
the record rules, checks, or calculations. Swift and Kotlin code adds only what each
platform owns: file pickers and file access, browser sign-in, and secure token storage.
This is [issue 64](https://github.com/mwhitham/ath/issues/64). The approved plan is
[mobile-library-plan.md](appendix/mobile-library-plan.md).

This is the iPhone and Android build that D312 left for later. The packages report
library version 3.1.0 and ship with the 3.1.0 release, under the single version rule
(D152). They add no record field. Migration step 9 records the new version and changes
no table (D334).

Rejected alternatives:

- Write the rules again in Swift and Kotlin. Rejected because two more implementations
  would each need every check and calculation kept equal to the desktop one. D208 made
  the library the one implementation.
- Run the `ath` executable from the app. Rejected because iOS does not let an app start
  another program, and Android apps cannot rely on it.
- Build the library to WebAssembly and run it in a JavaScript engine. Rejected because
  it adds a runtime to each app and cannot open the SQLite file directly.
- Write a C interface and its Swift and Kotlin wrappers by hand. Rejected because UniFFI
  generates both sides from one Rust definition, so a changed type cannot drift.

## D326. Calculations ask for their data through one reader interface

The calculation settings, methods, range arithmetic, receipts, calendar rules, and
shipped skill text move into D312's core, so a phone can calculate without SQLite. The
core gains an error type with the variants a calculation can produce: invalid, not
found, refused, and other. The desktop error type converts from it with the same codes
and messages, and keeps the SQLite, file, and migration variants. The `athleticstandard`
crate re-exports the moved modules, so its public paths stay the same.

Each calculation names the data it needs as a typed request in the core: one current
record, other current records of the same source, records inside a window before a
record, the athlete profile, heart-rate samples during a session, range inputs, and
provider-period inputs. Two readers answer these requests.

- The SQLite reader runs the existing indexed queries, unchanged, inside one read
  snapshot. Desktop and phone databases both use it.
- The memory reader answers from immutable indexes built over records the caller
  supplied. It applies the same filters and the same order as the SQL: deleted records
  and manual sources are left out, and ties are broken by record ID.

The core does everything else once: request checks, calendar boundaries, arithmetic,
limits, and receipts. Tests run both readers on the same data and compare the complete
results, including failures.

A memory snapshot is built from batches of current records and then finished. A batch
with an invalid record or a duplicate current ID is refused and leaves the builder as
it was. A finished snapshot cannot change. The records supplied are all the data the
calculation sees. A missing source, linked record, or profile has the effect it has in
a database without that record.

Rejected alternatives:

- Load supplied records into an in-memory SQLite database. Rejected because the
  calculation-only build would then need SQLite.
- Write the queries once in a small query language that both readers interpret.
  Rejected because the eight queries are fewer lines than the interpreter, and the SQL
  must stay exactly as it is to keep its index plans.

The calculations 3.0.0 adds that read device recordings, the intensity reference in
effect, or a window of workouts (D302, D305, D322) ask for that data as one request,
which the SQLite reader answers with the queries 3.0.0 already runs. A memory snapshot
does not hold recording blocks yet, so it answers that such a calculation needs a
database, and the phone runs it on a `Database`. The fixture bundle lists those cases
with that reason (D333).

## D327. Phones open the same SQLite file through the existing store

The mobile crate, `athleticstandard-mobile` in `mobile/`, has a `sqlite` feature. It
depends on the `athleticstandard` crate with its new default feature, `cli`, turned
off. That feature holds the command line, terminal handling, the network runtime,
provider import readers, prediction and log planning, and the protocol operations that
use them. A phone build therefore compiles the store, files, packages, calculations,
and views, and nothing that reaches the network.

Phone edits run the protocol's database, record, query, and calculation operations
in-process on an open store. So an edit from a phone gets the same checks, the same
stale-revision refusals, and the same messages as one from the npm client. A store
handle runs one call at a time and is closed explicitly. After it is closed, every
call is refused. A read-only open, the migration preview, and migration only after a
verified backup work as they do on the desktop.

Each platform gets one native library that holds both the calculation module and the
storage module. An app cannot link two Rust static libraries, because each carries its
own copy of the Rust runtime and the symbols collide. The build without the `sqlite`
feature is still built and tested, and a test checks that its dependency tree has no
SQLite, HTTP, or command-line crate.

The generated Swift and Kotlin bindings are build output and are not committed. The
release staging step generates them with the locked UniFFI version and records their
hashes.

Rejected alternatives:

- Use a platform database library, such as GRDB on iOS or Room on Android. Rejected
  because it would write the tables without the one record encoder and its checks.
- Ship two native libraries, one per module. Rejected because of the symbol collision.
- Give each phone call its own open and close, as the protocol worker does. Rejected
  because a phone keeps a file open while the person works, and reopening checks the
  file again on every tap.

## D328. Where a phone keeps the file

The guide and the examples recommend keeping the working file on the device. iCloud
Drive and other locations in the Files picker stay selectable. The suggested wording is:
"We recommend keeping your working file on this device. Editing the same file on two
devices through iCloud Drive can cause sync conflicts."

- A file in the app's own folders opens in place. An edit is saved when it commits.
- A document picked from another location is copied into a private working folder.
  The library records the copy's SHA-256 digest. Edits commit to the working copy.
  Saving writes a verified single-file copy of the database (the store's backup), then
  replaces the picked document only if its content still has the recorded digest. If it
  changed, the save is refused and the app can save a copy instead. A failed save keeps
  every local edit.
- The library reports two separate facts: the edit has committed locally, and the
  picked document has been saved.
- A single-file save does not carry attachment files. The complete package export
  carries them.

Rejected alternatives:

- Open every picked document in place. Rejected because a sync provider can replace the
  main file while SQLite's companion log holds committed edits, and the log does not
  travel with the file.
- Copy the main database file back. Rejected because a copy of an active database can
  miss committed edits that are still in the companion log.

## D329. Records and results are generated Swift and Kotlin types

Every record type, every part of a record, every list of allowed values, the record
wrapper, and every calculation answer is a Swift and a Kotlin type. UniFFI generates
them from the Rust model in `core/src/model/` and the result types in
`core/src/calculate/`. The core marks them under an optional `uniffi` feature, so the
desktop program and the WebAssembly build do not depend on UniFFI.

Writes take these types. The library turns each write into the npm client's JSON
request and runs the same protocol operation, so a phone write gets the desktop checks
and messages (D327). Reads check the stored JSON as a complete record before they
return the type. Calculations return the `ath apply --json` and `ath calculate --json`
answers as types.

Rules:

- **Free-form values.** A model field that holds any JSON object or value
  (`supplied_fields`, `extensions`, a provider period kept exactly as stored, a
  calculation parameter's value) is `JsonObject` or `JsonValue` in Rust. It crosses as
  JSON text: a `String` in Swift and Kotlin.
- **App values.** An app keeps its own values on a record as extensions, under a key of
  its own domain written backwards, such as `com.example.myapp/notes`. The app writes
  its own Swift or Kotlin type for each value. `extensionJson` reads one key and
  `withExtensionJson` sets one; the library checks the key and the format's limits for
  extensions. The Swift package adds `Codable` helpers. The Kotlin library adds
  `extension` and `withExtension`, which take JSON text from the app's own JSON library.
- **JSON stays available.** Converters turn every record, revision, and answer into its
  desktop JSON and back. `RecordSnapshotBuilder.addRecordsJson` takes a host's or
  `ath`'s record list. `runOperation` takes the npm client's request.
- **Numbers.** The desktop already reads JSON numbers as 64-bit floating point and
  writes them as JavaScript does, so a typed value gives the desktop's text.
- **Names.** Types keep their Rust names. A name that would clash in Swift or Kotlin is
  renamed: `Environment` is `TrainingEnvironment`; a range calculation's `Operation`,
  `RecordKind`, and `Group` are `CalculationOperation`, `CalculationRecordKind`, and
  `CalculationGroup`; its options are `RangeRequest`. `CalculationGroup.None` is
  `ungrouped` in Swift, where `none` would mean an empty optional, and `UNGROUPED` in
  Kotlin.
- **Modules.** In Swift both generated files compile into the one `AthleticStandard`
  module. In Kotlin the core's types are in the package `ai.athleticstandard.core`,
  because each generated Kotlin file declares its own copy of UniFFI's helper types.
- **Editing.** Swift records have `var` fields, so app code changes one field of a
  copy. Kotlin records have `val` fields and change through `copy(...)`.
- **Failures.** One failure type, `AthleticStandardError`, has a case for each desktop
  error code (`invalid`, `not_found`, `stale`, `refused`, `migration_required`,
  `database`, `io`, and `error`) and three cases of its own: `malformed_json`,
  `unknown_shape`, and `closed`. A validation issue keeps its path as a list of
  segments, each either a field name or a list position, with the desktop code and
  message. `migration_required` carries the migration preview.

Rejected alternatives:

- Carry record bodies and results as JSON bytes, the first version of this decision.
  Rejected because every app would write its own types for 29 record types and keep
  them in step with the format by hand. Its two reasons do not hold: extensions stay
  JSON text, and the generated types come from the Rust model, so they are not a third
  definition.
- Write the Swift and Kotlin types by hand. Rejected because they would be a third
  definition to keep in step.
- Generate the types from the JSON Schema with a separate generator. Rejected because
  those types would not share the library's checks, and two generators would disagree
  on names and optional fields.
- Let apps write their extension types in Rust, so UniFFI generates them too. Rejected
  because each app would then build the native library itself, and an app's values
  belong to the app, not to the format.
- Return one error string. Rejected because an app must tell a stale edit from an
  invalid record without reading the message.

## D330. The packages include a host client with browser sign-in

Both packages include an optional client for `ath-host`: the `AthleticStandardHost`
Swift module and the `ai.athleticstandard.host` Kotlin package. Local files need no
account and no network. Connecting to a host is something the person chooses.

An app gives the client the host's address, its registered public client ID, and its
callback address. The client reads the host's protected-resource metadata and the
sign-in provider's discovery document, then runs the authorization code flow with S256
PKCE in the system browser: `ASWebAuthenticationSession` on iOS and a Custom Tab on
Android, as RFC 8252 asks for native apps. It checks that the callback carries the
`state` of the sign-in it started. It asks for a token for the host's resource
identifier (RFC 8707). It keeps the refresh token in the iOS Keychain or in Android
storage encrypted with a Keystore key, never in an athlete file or export. It
refreshes an expired token and supports cancelled sign-in and sign-out. An app that
already has a session can instead give the client a function that returns a current
access token for this host.

Writes keep the rules of D261. The client makes one `Idempotency-Key` per edit and
sends the same bytes with it after a lost reply. A correction carries the revision the
person edited. A stale answer keeps the person's edit for review. Connecting does not
link a local file or upload it. Keeping a local copy in step with a host is
[issue 58](https://github.com/mwhitham/ath/issues/58).

The sign-in code is the library's own, on the platform browser APIs, rather than the
AppAuth libraries, as `ath` does for its own host connection (D313). The flow needs
three requests: discovery, the code exchange, and the
refresh. Keeping them in the package means the packages have no third-party
dependency, and the tests run the whole exchange and refresh against a local test
provider on both platforms.

Rejected alternatives:

- Use AppAuth for iOS and Android. Rejected because it adds a dependency to every app
  for three requests.
- Show a sign-in form in the app. Rejected by RFC 8252 and D260: the app must never see
  the password.
- Give the app database credentials. Rejected by D266.

## D331. Platform floors and targets

- iOS 17 and later. The XCFramework has an arm64 device library, an arm64 and x86_64
  simulator library, and an arm64 and x86_64 macOS library, so `swift test` runs the
  bindings on a Mac without a simulator. iOS 17 matches the Swift host example.
- Android API 24 and later, for arm64-v8a phones and x86_64 emulators. Native code is
  built with NDK r29, which aligns libraries for 16 KB memory pages by default. The
  Android library compiles against API 36 with JDK 21.
- Rust 1.100.0 (`rust-toolchain.toml`) and UniFFI 0.33.0, locked in `Cargo.lock`. The
  Gradle and NDK versions are pinned in the Android build files.

Rejected alternatives:

- 32-bit Android ABIs (armeabi-v7a and x86). Rejected because each ABI adds a build and
  a test run, and API 24 phones that need them are rare.
- An iOS floor below 17. Rejected because the host client uses Swift concurrency
  features from that release, as the example does.

## D332. How the packages are released

- **Swift.** The Swift package is this repository, through a `Package.swift` at its
  root. Apps add `https://github.com/mwhitham/ath` by version. The release builds the
  XCFramework, zips it with fixed file times, and records its SHA-256 checksum. A
  release from `main` then makes one commit on top of the tested commit, changing two
  things: the binary target line of `Package.swift`, which names the zip on the GitHub
  release by address and checksum, and the generated Swift, added. The version tag
  names that commit, so Swift Package Manager installs the tested bytes. On every other
  commit the binary target is the XCFramework that `mobile/scripts/build-apple.sh`
  writes, for development and tests. A release from a pushed tag cannot add the commit,
  so its Swift package cannot be installed by version, and the release says so.
- **Android.** The release builds an Android archive with the generated Kotlin, both
  native libraries, a POM that declares the pinned JNA runtime, and sources and
  documentation jars. It is published to Maven Central as
  `ai.athleticstandard:athleticstandard`. The `ai.athleticstandard` namespace must be
  verified by the maintainer, through the `athleticstandard.ai` domain that already
  names the published schemas, before the coordinate is promised.
- A branch run builds both packages and tests them as installed: the Swift package from
  a clone of this repository with the release commit staged and tagged, and the Android
  library from a local Maven repository. It needs no publisher credentials. The release
  job requires those tests. It tags the Swift package release commit, adds the tested
  zip to the GitHub release, and uploads the checked Maven bundle. A last workflow then
  installs both from their public locations.
- A retry reuses the staged files. It skips an artifact already published with the same
  bytes and stops on a published version with different bytes. A missing registry
  credential blocks only publication. Publication stays with the maintainer.

Rejected alternatives:

- Keep the Swift package in a separate repository, such as
  `mwhitham/athleticstandard-swift`. Rejected because it is a second repository to
  create, protect, and keep in step, with its own token, while this repository is
  small enough for Swift Package Manager to fetch.
- Commit the XCFramework to this repository. Rejected because Swift Package Manager
  fetches the whole repository, and binary files would stay in its history.
- Commit the generated Swift on `main`. Rejected because generated files are build
  output (D327); only the release commit, which `main` never merges, holds them.
- Build the Rust code from source inside Swift Package Manager. Rejected because a Swift
  package cannot run Cargo.
- Publish through JitPack. Rejected because it builds on its own servers, so the
  published bytes would not be the tested ones.
- Publish to GitHub Packages. Rejected because reading from it needs a token.

## D333. One fixture bundle tests every platform

A desktop exporter writes a test bundle while the tests run. It holds each model
vector with its expected verdict, issues, and checked output, after the documented
historical exceptions and message changes. It holds each worked calculation example
as complete current records, a SQLite file built from them, the request, and the
desktop result or failure. It holds each coaching record example. Inputs are synthetic.
The bundle is not committed.

The Swift and Kotlin tests read the bundle and run every case through the installed
packages. Calculation cases run through both the memory and the SQLite entry points.
Each suite reports its run, skip, and failure counts. A new skip, a missing skill, or a
mismatch fails the run. The checked-in examples and golden files stay an independent
check, because the desktop tests already compare the desktop result with them.

Rejected alternatives:

- Copy the expected results into Swift and Kotlin test files. Rejected because a third
  copy of thousands of results would drift.
- Run only a sample of the cases on phones. Rejected because a rule that differs on one
  platform shows up only in the cases that exercise it.

## D334. The phone library ships as 3.1.0, and the Open Wearables plan moves to 3.2.0

Version 3.0.0 was released before the phone library was merged, so the phone packages
cannot carry that number. They ship as 3.1.0. Under
[D290](../v3.0.0/decisions.md#d290-version-300-under-a-clearer-version-rule) this is a
minor release: it
adds the `athleticstandard-mobile` crate, the Swift package, the Android library, the
`cli` feature, and library calls, and every 3.0.0 record, package, and database stays
valid. The record format does not change.

A database records the version that wrote it, and a new database must reach the
program's own version (`src/store/mod.rs`). So migration step 9 sets
`athleticstandard_version` to 3.1.0 and changes no table, as step 4 did for 2.1.0. A
3.0.0 program refuses a step-9 database, because its SQL schema step is newer, and asks
for an update. A 3.1.0 package declares 3.1.0; `ath import` in 3.1.0 also restores
every package version 3.0.0 restores.

The Open Wearables plan now follows as 3.2.0 with migration step 10. It keeps D272–D289.
This replaces the version and step that
[D317](../v3.0.0/decisions.md#d317-300-ships-before-the-open-wearables-plan) named for
it; the rest of D317 stands.

Rejected alternatives:

- 3.0.1. Rejected because D290 keeps a patch for fixes, and this release adds packages
  and library calls.
- Hold the phone packages until the Open Wearables plan, and ship both as 3.1.0.
  Rejected because the phone library is built and tested, and the Open Wearables plan
  is not built.
- Release 3.1.0 without a migration step. Rejected because a new database must reach
  the program's version, and every earlier version recorded its own.

## D335. A calendar-day bound on a range calculation covers the whole day

When `--from` or `--to` of `ath calculate` is a calendar day (`YYYY-MM-DD`), it covers
that whole day in the request's time zone, or else the athlete profile's default time
zone. With neither, the calculation is refused and asks for one. An exact UTC instant
stays as given and needs no time zone. This applies to every range calculation, as it
already did to the ones that group by day, week, or month, or read calendar days
(`coverage`, `correlation`). A provider period summary still compares provider dates,
and a workout drift reads one session.

The 1.0.0 specification (section 8) already says a date-only bound on `calculate` uses
the explicit or saved time zone before it becomes a time range. The 2.1.0 program, and
every version since, instead compared a day with the stored timestamps as text when
the calculation did not group: `2026-10-31T06:00:00.000Z` sorts after `2026-10-31`, so
`--to 2026-10-31` left out every reading of 31 October. The `summary` skill's own
example, `--from 2026-10-01 --to 2026-10-31 --timezone Europe/London`, lost its last day
and ignored the time zone.

A request with a day bound and no time zone, which used to give an answer that left
out the last day, is now refused. The two 2.1.0 reference cases this changes are named
in `tests/calculate_golden.rs`, and `tests/calculate_day_bounds.rs` tests the rule.

Rejected alternatives:

- Treat a day as a UTC day when no time zone is known. Rejected because every other
  calendar day in a calculation uses the athlete's time zone, and a UTC day silently
  moves the edges for anyone outside UTC.
- Keep the text comparison and document it. Rejected because it contradicts the 1.0.0
  specification and the `--to` help ("latest day"), and loses data without saying so.

## D336. `training_impact` says how much the athlete trained

`training_impact` on an injury or illness report (D310) records how much the athlete
trained over the past 7 days with the problem: `full` means fully, as planned;
`reduced` means less than planned; `none` means not at all. `ath log` asks "Over the
past 7 days, did you train fully (full), train less (reduced), or not train at all
(none)?" It is the athlete's own answer, for the athlete and for a coach the athlete
grants access, and no calculation reads it.

D310 named the field and its values but not their meaning, and the question asked
"did it change your training: full, reduced, or none?". That reads two ways: `none`
could mean the athlete did not train, or that training did not change, which are
opposite answers. The three values read most naturally as how much the athlete
trained, which is also how injury studies ask about training. Answers given to the
old question keep their values; the record cannot show which reading the athlete
meant.

Rejected alternatives:

- Read the values as how much the problem changed training (`none` for no change).
  Rejected because `reduced` does not fit an amount of change, and `full` would mean
  the opposite of its plain reading.
- Rename the values. Rejected because they are released in 3.0.0 records, and the
  meaning can be stated without a migration.
