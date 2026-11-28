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

## Connect to a host

Local files need no account and no network. Connecting to an `ath-host` is optional
([D330](../build-history/v3.0.0/decisions.md#d330-the-packages-include-a-host-client-with-browser-sign-in)).
The Swift module `AthleticStandardHost` and the Kotlin package `ai.athleticstandard.host`
hold the same client. It needs no native library.

Give it the host's address, the app's registered public client ID, and its registered
callback address, then sign in. The client reads the host's protected-resource
metadata and the sign-in provider's discovery document, opens the provider in the
system browser with the authorization code flow and S256 PKCE, checks that the
callback carries this sign-in's `state`, and asks for a token for the host's resource.
It refreshes the token before it expires.

```swift
import AthleticStandardHost

let configuration = HostSignInConfiguration(
    hostURL: URL(string: "https://records.example.org")!, clientID: "client_01EXAMPLE",
    redirectURI: URL(string: "org.example.athlete:/oauth/callback")!)
let signIn = HostSignIn(configuration: configuration, store: KeychainTokenStore(configuration: configuration))
try await signIn.signIn(browser: SystemBrowser { window })  // ASWebAuthenticationSession
let host = signIn.client()
let me = try await host.me()  // the records this person owns
```

```kotlin
val configuration = HostSignInConfiguration(
    hostUrl = "https://records.example.org", clientId = "client_01EXAMPLE",
    redirectUri = "org.example.athlete:/oauth/callback",
)
val signIn = HostSignIn(configuration, KeystoreTokenStore(context))
signIn.signIn(CustomTabsBrowser(activity))  // away from the main thread
val host = signIn.client()
```

On Android, add the `INTERNET` permission, and route the callback address to the
library's redirect activity in the app's manifest. The library declares neither, so
an app that only uses local files gets neither:

```xml
<uses-permission android:name="android.permission.INTERNET" />
<activity android:name="ai.athleticstandard.host.SignInRedirectActivity" android:exported="true"
    android:launchMode="singleTask">
    <intent-filter>
        <action android:name="android.intent.action.VIEW" />
        <category android:name="android.intent.category.DEFAULT" />
        <category android:name="android.intent.category.BROWSABLE" />
        <data android:scheme="org.example.athlete" />
    </intent-filter>
</activity>
```

Call `CustomTabsBrowser.cancelPendingSignIn()` from the activity's `onResume` when the
person comes back without signing in.

Tokens stay in the iOS Keychain (`KeychainTokenStore`) or in a private file encrypted
with an Android Keystore key (`KeystoreTokenStore`), never in an athlete file or
export. `signOut()` forgets them. An app that already has a session for this host and
app can skip `HostSignIn` and give `HostClient` a function that returns a current
access token.

**Writes.** `prepareRecordCreation`, `prepareCorrection`, and `prepareDeletion` build a
`PreparedWrite`: the exact request bytes and a new `Idempotency-Key`. Keep it with the
unsent edit, and send the same `PreparedWrite` again after a lost reply; the host
returns the first answer and writes nothing new. A correction carries the revision the
person edited. If the record changed since, the host answers `stale`; keep the
person's edit for review. Connecting never links a local file or uploads it. Keeping a
local copy in step with a host is [issue 58](https://github.com/mwhitham/ath/issues/58).

**Setting up WorkOS.** Follow [docs/hosting.md section 6.5](../docs/hosting.md#65-recipe-workos-authkit).
Register each app as a public OAuth application under Connect, and register its
callback address exactly. iOS and Android apps with different client IDs are different
apps to the host: a coach grant names one client ID, so each needs its own grant. Set
the host's public address as the Resource Indicator and the host's `audience`.

**Tests.** `mobile/scripts/host-test-env.sh` starts a real `ath-host` and
`host/examples/test-sign-in-provider.rs`, a test-only provider that answers like the
WorkOS recipe and signs with the fixed test key. The tests sign in through a stand-in
browser, write with retries, refresh and rotate tokens, and check a stale correction, a
key reused for another request, a cancelled and a foreign callback, a revoked coach,
and a disconnected app. They do not run the system browser or a real WorkOS account;
that check belongs with [issue 57](https://github.com/mwhitham/ath/issues/57).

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

## Release

Both packages ship with each release and carry its version
([D332](../build-history/v3.0.0/decisions.md#d332-how-the-packages-are-released)).
Publication stays with the maintainer.

- `mobile/scripts/stage-apple.sh <folder>` builds the release XCFramework, zips it with
  fixed file times, and writes two copies of the Swift package repository: one whose
  manifest names the release asset by address and checksum, and one, tagged with the
  version, whose manifest points at the zip inside it. They differ only in that line.
  A consumer package resolves the tagged copy by version and runs the package tests on
  this Mac and on an iPhone simulator. `apple-report.json` records the hashes, slices,
  and tool versions.
- `mobile/scripts/stage-android.sh <folder>` publishes the Android library to a local
  Maven repository and checks that its POM declares the JNA runtime. The consumer app
  in `android/consumer/` resolves the library by coordinate from there, builds a shrunk
  release APK, checks that every native library in it is aligned for 16 KB pages, and
  runs the library's tests through the installed copy in a debug and a shrunk release
  build on every connected device. `android-report.json` records the results.
- The `mobile-apple` and `mobile-android` jobs in `.github/workflows/validate.yml` run
  both scripts for every release check. The release job then adds the tested zip and
  both reports to the GitHub release, and uploads the tested Maven bundle to Maven
  Central as a deployment that the maintainer publishes there. With no Central
  credential, it skips that upload and says the release is partial.
- After that, the maintainer runs `.github/workflows/release-mobile-packages.yml` for
  the tag. It writes the Swift package repository from the tagged sources, checks the
  zip on the release against the tested checksum, tags the repository, and installs
  both packages from their public locations. A version already published with the
  same bytes is kept; one with different bytes stops the run.

The proposed public coordinates are `ai.athleticstandard:athleticstandard` on Maven
Central and the Swift package repository `mwhitham/athleticstandard-swift`. Before the
first release, the maintainer verifies the `ai.athleticstandard` namespace on Maven
Central, creates the Swift package repository, and adds the `MAVEN_CENTRAL_USERNAME`,
`MAVEN_CENTRAL_PASSWORD`, `MAVEN_SIGNING_KEY`, `MAVEN_SIGNING_PASSPHRASE`, and
`SWIFT_PACKAGE_REPOSITORY_TOKEN` secrets to the `release` environment.

An Android app that uses the library should keep only the two ABIs it ships, because
JNA carries more:

```kotlin
android { defaultConfig { ndk { abiFilters += setOf("arm64-v8a", "x86_64") } } }
```

