# Athletic Standard 3.1.0 — the library for iPhone and Android apps

Status: **built; not released.** The decisions are D325–D336 in
[decisions.md](decisions.md). The approved plan is
[mobile-library-plan.md](appendix/mobile-library-plan.md). Progress is in
[progress.md](progress.md), and the evidence in
[release-evidence.md](appendix/release-evidence.md).

Version 3.1.0 lets an iPhone or Android app use the Athletic Standard library directly.
UniFFI generates a Swift package and an Android library from the Rust library, so an
app gets the same record checks, messages, calculations, and file handling as `ath`
(D325). The record format does not change.

Local use does not change and needs no account (D75). Offline sync with a host is
separate work ([issue 58](https://github.com/mwhitham/ath/issues/58)).

## 1. Scope

In 3.1.0:

- The `athleticstandard-mobile` crate in `mobile/`, the Swift package `AthleticStandard`
  for iOS 17 and later, and the Android library `ai.athleticstandard:athleticstandard`
  for API 24 and later (D325, D331).
- Record checks, with every record, part of a record, list of allowed values, and
  calculation answer as a generated Swift and Kotlin type, and typed failures (D329).
- Real athlete files on a phone through the existing store, and picked documents worked
  on through a private copy (D327, D328).
- Calculations from records an app supplies and from a file, through one reader
  interface. The settings, methods, and receipts move into the core (D326).
- A host client with browser sign-in for Swift and Kotlin (D330).
- A `cli` feature, on by default, that the phone build turns off (D327).
- Release packaging and one fixture bundle that tests every platform (D332, D333). The
  Swift package is this repository, installed by version.
- App guides for Swift and Android, with tested examples that are starting points for
  an app.
- A calendar-day bound on any range calculation covers the whole day in a time zone
  (D335).
- `training_impact` says how much the athlete trained (D336).
- The `zip` library moves from 2.6 to 9.9 for its security fixes.
- Version 3.1.0 and migration step 9 (section 2).

Not in 3.1.0:

- Any record field, record type, or list value.
- Device recordings in a memory snapshot. Calculations that read them run on a file
  (D326).
- Offline sync with a host (issue 58).
- Publishing. The maintainer publishes the packages (D332).

## 2. Version and database

- 3.1.0 is a minor release under D290: it adds packages and library calls, and all
  3.0.0 data stays valid (D334).
- Migration step 9 sets `athleticstandard_version` to 3.1.0 and changes no table. A
  3.0.0 program refuses a step-9 database and asks for an update.
- New packages declare 3.1.0. `ath import` restores 3.1.0 packages and every version
  3.0.0 restores.
- The Open Wearables plan follows as 3.2.0 with migration step 10 and keeps D272–D289
  (D334).

## 3. Verification and release gates

Before any commit, the four checks in [AGENTS.md](../../AGENTS.md) pass. Regenerate
every generated file after a version change.

Release gates (all must pass):

1. **Model vectors.** Every recorded model vector runs through the Swift package and
   the Android library with the desktop outcome, apart from the documented skips.
2. **Calculations.** Every worked example and reader case gives the desktop result
   through a phone `Database`. Through a memory snapshot it gives the desktop result,
   or the documented refusal for a calculation that reads device recordings.
3. **Round trip.** On each platform the desktop `ath` creates a file, the phone library
   edits it, and the desktop `ath` finds the edit, the earlier revision, and a passing
   `ath check`.
4. **Installed packages.** The Swift package installed by version and the Android
   library installed by coordinate pass every phone test. Every native library in a
   shrunk release APK is aligned for 16 KB pages.
5. **Host client.** Both clients pass their tests against a real `ath-host` and the
   test sign-in provider.
6. **iPhone simulator.** The Swift tests pass on an iPhone simulator.
7. **Guides.** Every code sample in the Swift and Android guides is an unchanged
   region of an example app, and the examples' tests pass on a Mac and on the Android
   emulators.
