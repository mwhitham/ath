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

## Real athlete files

`Database` opens one `.ath.sqlite` file through the desktop store
([D327](../build-history/v3.0.0/decisions.md#d327-phones-open-the-same-sqlite-file-through-the-existing-store)).
Edits run the same record operations the npm client runs, with the same inputs and
outputs as UTF-8 JSON, so they get the same checks and messages:

| Call | What it does |
|---|---|
| `Database.create(path, options)` / `Database.open(path, options)` | Create a new file, or open one. Options: `readOnly`, `allowOutdatedSchema`, `expectedDatabaseId`. An outdated file is refused with `MigrationRequired`, which carries the desktop migration preview. |
| `info()` | The database ID, revision, versions, and whether it takes writes. |
| `getRecord`, `listRecords`, `recordRevisions` | Read current records and history as JSON. |
| `writeRecords`, `writeRecordChanges`, `correctRecord`, `deleteRecord` | Edit records. A correction carries the revision the person edited; a stale one is refused with `Stale` and changes nothing. |
| `runOperation(name, input)` | Any other listed record, query, view, or calculation operation of the npm client. |
| `migrationPreview()`, `migrate(backupPath)` | Preview a migration, then run it after a verified backup. |
| `saveCopy(destination)` | Write a verified single-file copy, including edits still in SQLite's companion log, with its SHA-256. |
| `close()` | Close the file. In Kotlin this is `closeDatabase()`, because Kotlin's `close()` frees the native object. |

A handle runs one call at a time. Calls do file and SQLite work on the calling
thread, so call them away from the main thread. The binding resolves the system links
in front of app folders (`/var` on iOS, `/data/user/0` on Android) before it opens a
file. The desktop store refuses a path through a symbolic link.

## Calculations

Calculations run the desktop methods on records from memory or from a file
([D326](../build-history/v3.0.0/decisions.md#d326-calculations-ask-for-their-data-through-one-reader-interface)).
Both entry points give the desktop JSON: the `ath apply --json` object and the
`ath calculate --json` receipt.

- **From memory.** `RecordSnapshotBuilder` takes batches of current records as a JSON
  array, the shape `listRecords` returns. Supply the sources, the athlete profile, and
  the samples the calculation reads; deleted records may be included. A batch with an
  invalid record or a repeated ID is refused and leaves the builder as it was.
  `finish()` gives a `RecordSnapshot`, which cannot change and can be shared between
  threads. The records supplied are all the data a calculation sees: a range input
  whose source is missing is left out, and a missing profile means no saved timezone.
- **From a file.** `Database.apply` and `Database.calculate` read the file inside one
  read snapshot.
- `apply(recordId, skill)` runs one calculation skill on one record. `skill` is
  `CalculationSkill.Shipped(name)` for a skill shipped with the library, or
  `CalculationSkill.Text(text)` for an edited copy. A coaching skill or a range
  calculation is refused with the command that runs it.
- `applyWith(recordId, skill, parameters)` takes the options of `ath apply --set`. A
  threshold method may run without a record and takes `name=value` parameters, such
  as `operation` and `end_date`. Every other skill needs a record and takes none.
- A `RecordSnapshot` does not hold device recordings yet. The 3.0.0 methods that read
  recordings or the intensity reference in effect, such as `heart-rate-zones`,
  `training-load-heart-rate`, and the threshold methods, are refused from memory with a
  message that says to run them on a database. Run them on a `Database`.
- `calculate(request)` runs one of the eight range calculations. `RangeRequest` has the
  options `ath calculate` takes; `RangeGroup.Ungrouped` is the desktop's `none`.
- `shippedCalculationNames()` and `shippedSkillText(name)` read the shipped skills.

Calendar days use the bundled timezone data, never the phone's own timezone, so the
same request gives the same answer on every device.

### Where to keep the file

Recommend local storage, and keep iCloud Drive and other locations selectable
([D328](../build-history/v3.0.0/decisions.md#d328-where-a-phone-keeps-the-file)).
`FileLocationAdvice.recommendation` holds the suggested wording: "We recommend
keeping your working file on this device. Editing the same file on two devices
through iCloud Drive can cause sync conflicts."

- A file in the app's own folder (`FileLocationAdvice.localFolder`) opens in place with
  `Database.open`. An edit is saved when it commits.
- A document picked from another location opens with `PickedDocument.open`. It copies
  the document into a working folder (with file coordination on iOS, through the
  content URI on Android) and records its SHA-256. Edits commit to the working copy.
  `save()` writes a verified copy and replaces the document only if it still has the
  recorded content. Otherwise it throws `DocumentChangedElsewhere` (Swift) or
  `DocumentChangedElsewhereException` (Kotlin), and `saveCopy(to:)` writes a new
  document instead. A failed save keeps every local edit.
- `hasUnsavedEdits()` tells the two facts apart: the edit committed locally, and the
  picked document received it.
- `state` and `PickedDocument.resume` reopen the working copy after the app restarts.
  On Android, take a persistable permission for the document's URI.
- A single-file save does not carry attachment files. Use a package export for them.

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

Both scripts also run the desktop round trip. `mobile/scripts/roundtrip.sh create` has
the desktop `ath` create a file with one reading. The phone tests open it as a picked
document, correct the reading, close and resume it, and save it. Then
`roundtrip.sh verify` has the desktop `ath` check the saved file: the same database ID,
the reading at revision 2, revision 1 kept, and `ath check` passing.

`test-apple.sh` needs a full Xcode whose license has been accepted for the simulator
run. On this Mac it uses `swift test`.
