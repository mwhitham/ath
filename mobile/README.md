# Build an iPhone or Android app

The Athletic Standard library runs inside iPhone and Android apps. It is the same Rust
library as the desktop `ath` program, so an app gets the same record checks, messages,
calculations, and file handling
([D325](../build-history/v3.1.0/decisions.md#d325-phones-get-the-library-through-uniffi-in-version-310)).
The library is the record and its rules. The app is yours: its screens, its flows,
and the data it adds.

- **iPhone:** the Swift package in this repository. Read the [Swift guide](swift/README.md).
- **Android:** the Android library `ai.athleticstandard:athleticstandard`. Read the
  [Android guide](android/README.md).

Both guides follow the steps below and show code from the example apps, which are
tested. Each example is a starting point: copy it, rename it, and change it.

## 1. Look around

Run an example app. It creates a file, adds a reading and a workout, edits the
workout, stores the app's own value on it, and runs two calculations.

- iPhone: [Examples/AthleticStandardExample](swift/Examples/AthleticStandardExample/README.md).
  `swift run AthleticStandardExample` runs it on a Mac.
- Android: [example](android/example/README.md). Open `mobile/android/example` in
  Android Studio.

Read [what goes in the record](../docs/what-goes-in-the-record.md) and the field
reference, [SPEC.md](../SPEC.md). Two rules shape every app:

- **Measured records and athlete reports never mix.** A measured record, such as a
  reading or a workout, names the source it came from. An athlete report, such as how
  the athlete felt, cannot name one. The library refuses a record that breaks this.
- **Sources stay apart.** Each device, export, or form the app writes from is its own
  source. Calculations never pool two sources, and values typed in by hand never enter
  a device calculation.

## 2. Choose where the athlete's data lives

| Choice | What it means | What it needs |
|---|---|---|
| **On the phone** | The record is one `.ath.sqlite` file in the app's storage. It works offline. The athlete can save a copy to iCloud Drive or another location, or export a package. | Nothing else. |
| **On a host you run** | The record lives on an `ath-host` server. The athlete can share it with a coach and use it from several devices. | A server running `ath-host`, and a sign-in provider ([docs/hosting.md](../docs/hosting.md)). |
| **Both, kept in step** | Not available on phones yet ([issue 58](https://github.com/mwhitham/ath/issues/58)). | — |

An app can offer both of the first two. They stay separate: connecting to a host never
uploads the phone's file.

Where to keep the file on the phone
([D328](../build-history/v3.1.0/decisions.md#d328-where-a-phone-keeps-the-file)):
recommend the app's own storage, and keep other locations selectable.
`FileLocationAdvice.recommendation` holds the suggested wording. A file in the app's
storage opens in place. A file the person picks from another location is edited
through a private copy and saved back only if nobody changed it meanwhile, so a sync
service cannot lose an edit.

## 3. Start the project

Create the app in Xcode or Android Studio, then add the library:

- iPhone: add the package `https://github.com/mwhitham/ath` by version.
- Android: add `implementation("ai.athleticstandard:athleticstandard:3.2.1")`.

Use version 3.2.1 or later on both. Version 3.2.1 is a packaging fix: the Android
library was never published at 3.2.0. The two versions read and write the same
record.

Each guide lists the rest of the setup, such as the Android manifest entries a host
connection needs.

## 4. Write the app

Every record type, every part of a record, every list of allowed values, and every
calculation answer is a Swift and a Kotlin type
([D329](../build-history/v3.1.0/decisions.md#d329-records-and-results-are-generated-swift-and-kotlin-types)).
The guides cover, in order:

1. Open the athlete's file, and migrate a file an older version wrote.
2. Add sources, readings, and workouts.
3. Read records.
4. Change and delete records. An edit names the revision the person edited, so an
   edit made on a copy that changed since is refused, and nothing is lost.
5. Check a form before saving it.
6. Keep the app's own values on a record.
7. Run calculations on the file or on records in memory.
8. Let the person pick a file from another location.
9. Connect to a host.

**The app's own values.** Data the format does not define, such as how the athlete
felt during a workout in the app's own words, goes in the record's `extensions`, under
a key of the app's domain written backwards, such as `com.example.myapp/feeling`. The
app writes its own Swift or Kotlin type for the value. The library checks the key and
the size limits. If a value would be useful to every app, propose it as a record
field instead ([docs/what-goes-in-the-record.md](../docs/what-goes-in-the-record.md)).

**The app's own calculation settings.** A calculation skill is a text file whose
`ath-calculation` block names one of the library's methods and its settings, such as
`window_days: 28` for `hrv-change` ([docs/skills.md](../docs/skills.md)). To run a
method with other settings, pass an edited copy of the skill's text as
`CalculationSkill.Text`; `shippedSkillText` gives the original. A new method is new
arithmetic in the library
([docs/contributing-a-calculation.md](../docs/contributing-a-calculation.md)).

**Threads.** Database calls do file and SQLite work on the calling thread, so call
them away from the main thread. A `Database` runs one call at a time. A finished
`RecordSnapshot` cannot change and can be shared between threads.

## 5. If you chose a host

1. Run `ath-host`, from the Docker image or from source
   ([docs/hosting.md](../docs/hosting.md)).
2. Set up sign-in with the WorkOS recipe
   ([docs/hosting.md section 6.5](../docs/hosting.md#65-recipe-workos-authkit)) or
   another provider that meets the guide's rules.
3. Register the app with the provider as a public application, with its exact
   callback address. iPhone and Android apps with different client IDs are different
   apps to the host: a coach grant names one client ID, so each needs its own grant.
4. Use the host client in the app: `AthleticStandardHost` in Swift and
   `ai.athleticstandard.host` in Kotlin
   ([D330](../build-history/v3.1.0/decisions.md#d330-the-packages-include-a-host-client-with-browser-sign-in)).
   It signs in through the system browser and keeps the token in the Keychain or in
   storage encrypted with an Android Keystore key, never in an athlete file.
5. Plan for an app that did not create the record. The app that creates it is a main
   app with the whole record. Any other app asks the athlete for data categories and
   sees only what the athlete approves, until the athlete makes it a main app
   ([D343](../build-history/v3.2.0/decisions.md#d343-apps-ask-for-categories-and-a-main-app-has-the-whole-record)).
   The host client has a call for each step, and for sharing by category, the yearly
   review, the access log, notices, and guardians
   ([D363](../build-history/v3.2.0/decisions.md#d363-the-phone-host-clients-cover-the-320-access-routes)).

## 6. Ship the app

The library is under the MIT license ([LICENSE](../LICENSE)). It can go into any app,
as long as the app keeps the license notice, such as on its acknowledgements screen.

## 7. Stay current

Each release raises the version of both packages with the desktop program. Change the
version in Xcode or in Gradle, and read the release notes on the
[GitHub release](https://github.com/mwhitham/ath/releases). A release that changes the
database adds a migration step; the app migrates a file after a backup, as step 4
shows.

## 8. Ask for what is missing

Open an issue or a pull request on [mwhitham/ath](https://github.com/mwhitham/ath)
rather than changing a copy of the library. A copy must build and host its own native
library and merge every later release by hand. [CONTRIBUTING.md](CONTRIBUTING.md)
says how to build and test the library itself.
