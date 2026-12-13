# Athletic Standard 3.2.1 — a packaging fix for the Android library

Status: **being built; not released.** The decisions are D364–D367 in
[decisions.md](decisions.md). Progress is in [progress.md](progress.md).

Version 3.2.1 is a packaging fix. 3.2.0 was released on 8 December 2026, but its
Android library was never published. No Maven Central credential was set at the time.
When the upload ran later, Maven Central refused the library's POM, the file that
describes it to Maven, because the POM named no developers (D367).

## What 3.2.1 is

- The Android library's POM names its developers. The Maven name stays
  `ai.athleticstandard:athleticstandard`, and 3.2.1 is its first published version
  (D367).
- `mobile/scripts/stage-android.sh` fails when the POM lacks a field Maven Central
  requires. A branch run of the release workflow runs it, so the error that 3.2.0 met
  after its release now fails before one (D367).
- The software version is 3.2.1 in every program and package: `ath`, `ath-host`, the
  crates, the npm package, the Swift package, and the Android library (D366).
- The guides install the Swift package and the Android library at 3.2.1.

## What 3.2.1 is not

- It is not a format change. The record format version stays 3.2.0. New records,
  packages, and databases declare `athleticstandard_version` 3.2.0, and the JSON
  Schemas stay in `schema/3.2.0/` (D366).
- It has no migration step. A 3.2.0 database opens in 3.2.1 with no upgrade, and a
  database that 3.2.1 creates opens in 3.2.0.
- It changes no command, record type, field, calculation, skill, or host API. A host
  still reports record format 3.2.0.

D366 lists which version each program, package, and file reports.

The docs decisions D364 and D365 are recorded in this folder too, because they were
made after 3.2.0 was released. They change no program. Their study is
[appendix/docs-study.md](appendix/docs-study.md).

## Release

3.2.1 is released from `main` after this branch merges, through the usual process:
`release-commands.yml` and `release-cross-platform.yml` (D225, D251, D252, D332). The
maintainer then publishes the Maven deployment and runs `release-mobile-packages.yml`
to check both public installs.
