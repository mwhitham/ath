# Upgrading to 3.0.0

Version 3.0.0 adds thresholds, events, approvals, saved calculation results, and
second-by-second device recordings to the record. It adds threshold methods from
rides and runs, a reference to a record that any program can look up, one Rust core
with a WebAssembly build, and a way for `ath` to keep a local copy of a record on a
host. The plan and its decisions are in
[build-history/v3.0.0](https://github.com/mwhitham/ath/blob/main/build-history/v3.0.0/spec.md).

3.0.0 is a major version because two workout fields that existing records hold are
now refused in new writes (D290, D301). Everything else is added.

## The program

Check what you have with `ath --version`.

- From 2.x, run `ath --update`. It updates `ath` with the tool that installed it, and
  replaces the tool skill and any calculation skill you never edited.
- From an earlier version, run `npm install -g athleticstandard@latest`, then
  `ath skill install` in each folder that has agent skills.

## A database

A 2.1.3 database is at SQL schema step 7; 3.0.0 writes step 8. An older 2.x
database goes through each step it is missing, in the same run. `ath` refuses to
write to an older database until it is migrated.

First look at the plan. It names the steps, the backup it will make, and the
database ID:

```sh
ath migrate
```

Then apply it. At a terminal, `ath migrate --yes` asks you to type the database ID.
In a script, give it:

```sh
ath migrate --yes --confirm-migration <database-id>
```

It makes a verified backup beside the database, then migrates in one transaction.
Step 8 rebuilds the `records` table once, so record types become rows of a
new `record_types` table, and adds the tables for the new record types and
recordings. Every record, revision, and typed row stays as it was. Then check it:

```sh
ath check
```

A 2.x program refuses a step-8 database. To go back, put the backup that
`ath migrate` named in place of the database.

A 2.x package restores into a new, empty 3.0.0 database:

```sh
ath init --yes --empty
ath import <package> --yes
```

`ath init` without `--empty` writes its own records, and a package from another
database is not merged into them.

## A hosted record

An operator moves every athlete's database with `ath-host migrate` while no host
copy is serving. It keeps a restore copy of each database first; in remote mode it
also keeps the complete package. [hosting.md](hosting.md) section 10.8 is the
procedure.

## Records

New record types:

- `intensity_reference`: a threshold, a maximum heart rate, or another value that
  calculations and planned sessions read, with its date and how it was found.
- `event`: a race or competition, with its date and segments.
- `approval`: an athlete's or coach's approval of exact versions of authored
  records, such as a training plan and its sessions.
- `calculation_result`: a saved result of `ath apply`, with the inputs it read.
- `device_recording`: second-by-second readings of one quantity, such as power or
  heart rate, stored in blocks so a long ride reads quickly.

New fields include an athlete's preferences, injury and illness reports with their
body region, side, onset, and status, benchmark scores in power, distance, or
energy, a workout's `sport`, `machine`, and environment, groups and targets in
planned blocks, and the original file a workout came from.
[SPEC.md](https://github.com/mwhitham/ath/blob/main/SPEC.md) lists every field.

### The two retired workout fields

A workout no longer holds `maximum_heart_rate_bpm` or `resting_heart_rate_bpm` in
new writes (D301). A maximum belongs to the athlete, not to one workout.

- Records that hold them stay as they are and export as before.
- `ath correct` on such a workout drops both fields, lists them under
  `dropped_fields`, and shows the maximum it held under
  `offered_intensity_reference`. It does not save it.
- `heart-rate-zones` and `training-load-heart-rate` now read the maximum from a
  `maximum_heart_rate` intensity reference. Log one before you run them, as a
  structured `intensity_reference` record with `ath log` (the `maximum-heart-rate`
  skill shows the record). The `maximum-heart-rate` skill can work a value out
  from your recordings or your age; it saves the calculation, not the reference,
  so log the reference after you check the value.
- A reference counts for a workout only when its `effective_date` is on or before
  the workout's date (SPEC.md section 6.25). Date it early enough to cover the
  workouts you want to read.

## Imports

- A FIT file brings every reading as device recordings, with the device's own
  threshold settings as intensity references
  ([cli-changes](https://github.com/mwhitham/ath/blob/main/build-history/v3.0.0/appendix/cli-changes.md), change 5).
- Every import fills `sport` and `machine`. The Apple, WHOOP, and Strava importers
  read more: cycling recordings, FTP, environment, illness, injury, and the original
  FIT files in a Strava export (change 6).
- `ath recordings` reads a recording's readings, or one quantity across recordings
  in a time range.

## Calculations

New skills: `best-efforts`, `critical-power` (10 methods), `critical-speed`
(7 methods), `maximum-heart-rate`, `power-zones`, `work-capacity-balance`, and
`plan-against-result`. `ath apply` runs a threshold method over a window of
workouts without `--record`, takes `--set name=value`, and saves its result with
`--save --yes`. [contributing-a-calculation.md](contributing-a-calculation.md)
explains how to add a method.

`ath skill install` (and `ath --update`) replaces a calculation skill you never
edited. A copy you edited is kept and still runs its old method.

## References and lookup

A record can be named anywhere as
`athleticstandard:<database_id>/<record_id>@<revision>`. `ath lookup <reference>`
says whether it is available, changed since, deleted, erased, not found, or in
another database ([SPEC.md](https://github.com/mwhitham/ath/blob/main/SPEC.md) section 9a).

## Working with a host

`ath host connect <url> --client-id <app ID>` signs you in through the browser and
downloads your record into a new local database. Every `ath` command then works on
it, offline too. `ath host sync` receives the host's changes and sends yours. A
record changed on both sides waits until you choose with `ath host resolve`.
`ath host test-kit <url>` checks that a host lets you take the complete record away.

## JavaScript callers

- `athleticstandard/core` loads the WebAssembly core: the validator, the exact
  statements a save needs, and the threshold arithmetic, with no file or network
  access.
- The host client from `connectHost` has the seven coach permissions and the new
  routes: staged writes for long recordings, partial exports and merges, and the
  coach's workout details, recordings, problem reports, training setup, and
  programming.
- The Zod schemas mirror the new types and fields.

## The full list

Every deliberate command-line change is in
[cli-changes.md](https://github.com/mwhitham/ath/blob/main/build-history/v3.0.0/appendix/cli-changes.md).
