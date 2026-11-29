# Command-line changes in 3.0.0

This file lists every deliberate difference between the 2.1.3 command line and
3.0.0. Anything not listed here keeps its 2.1.3 words, output, and exit status.
The 2.1.2 changes are in [the 2.1.2 list](../../v2.1.2/appendix/cli-changes.md).

## 1. `ath log` asks follow-up questions (spec section 8, D297, D298)

`ath log` reads two more kinds of plain text: a lift with a one-rep maximum, such
as `405 lb back squat one-rep max`, and an injury or illness, such as `left knee pain
since Tuesday`. A structured workout that names a sport and no machine is filled from
the athlete's saved default, or asked. Each open question appears in the `--json`
preview under `questions`, with `question_count`; answered and assumed ones appear
under `answered`, and ones the athlete's preference leaves out under `not_asked`.
The text preview lists them after the records. At a terminal, `ath log` says how
many questions there are and asks each one; Enter skips it.

Two repeatable options answer them: `--answer <question>=<answer>`, and, for an
assumable question when the athlete chose `ask_none`, `--assume
<question>=<answer>`. An answer to a question that does not exist, or a value it does
not accept, is refused and nothing is written. Every other plain-text entry and every
2.1.0 log case keeps its output: `tests/log_golden.rs` and `tests/cli_golden.rs`.
Tests: `tests/log_follow_up.rs`, `tests/cli_terminal.rs`, and `tests/cli_inventory.rs`.

## 2. `ath correct` drops two retired workout fields (D301)

A correction of a workout that holds `maximum_heart_rate_bpm` or
`resting_heart_rate_bpm` drops them. The preview lists them under `dropped_fields`
and offers the maximum as an intensity reference. Test: `tests/cli_edit.rs`.

## 3. Lists of every record type name the five 3.0.0 types

A message that lists every record type, such as the refusal of an unknown type in
`ath records list --type`, ends with `intensity_reference`, `event`, `approval`,
`calculation_result`, and `device_recording`. The export manifest counts all 29
types. `ath records list` gives each of the five a short summary, such as
`threshold_power 250W` or `power from 2026-08-10T17:25:00.000Z, 139 readings`.

## 4. `ath recordings` reads device recordings (spec section 4.7, D305)

`ath recordings <recording-id>` prints a recording's readings, each at its instant:
the recording's `start_at` plus the reading's offset. `--from` and `--to` keep the
readings inside a range, and `--revision` reads an earlier revision, so the readings
before a correction can still be read. Without a recording ID, `--quantity`,
`--from`, and `--to` read one quantity across every current recording with the
documented range query, which reads only the blocks that touch the range. `--limit`
caps the readings (default 100,000), and the output says when it stopped early.
`--json` gives the same readings as structured output. The root help lists the
command after `ath series`; every other help text and probe keeps its words. Tests:
`tests/recordings.rs`, `tests/cli_inventory.rs`, and `tests/cli_executable.rs`.

## 5. `ath import` reads every reading of a FIT file (spec sections 4.7 and 7)

A FIT workout no longer holds `heart_rate_samples` and `route`. Its heart rate,
positions, and every other quantity the file's records hold are device recordings
linked to it. The workout gains `sport`, `machine`, `activity_type`, the device's
totals, one segment per lap, `environment` from the weather, `original_file`, and
the resting heart rate setting under `supplied_fields`. A file with a session is
one workout per session; a file without one is one workout, as before.

The import report changes for a FIT file:

- `record_ids` lists the recordings and the device settings after the workout.
- `understood` adds `power`, `cadence`, `speed`, `distance`, `altitude`,
  `temperature`, `sport`, and `machine` when the file holds them. Heart rate and
  positions are still listed as `heart_rate_samples` and `route`.
- `left_out` adds a line for a renamed copy of a file already imported, for a
  device maximum heart rate setting that a stronger maximum keeps out, for a
  setting in a file with no sport, for positions from a virtual-riding app, and for
  what the file holds that is not read in this version: beat-to-beat times,
  running and pedalling form, grade and trainer resistance, and developer fields
  that do not say which standard field they stand for.
- Compressed timestamps are read. A file whose first data message has a compressed
  timestamp, before any full one, is left out with "a compressed FIT timestamp
  comes before any full timestamp"; 2.1.0 left out every file with a compressed
  timestamp, with "compressed FIT timestamps are left unread".

Every other import keeps its 2.1.0 output. Tests: `tests/import_fit.rs`;
`tests/import_garmin.rs` and `tests/cli_golden.rs` compare with 2.1.0 through
`tests/import_support/fit_fold.rs`, which puts each recording's readings back into
the workout and requires them to equal what 2.1.0 stored.

## 6. Every import fills `sport` and `machine`, and three importers read more (spec section 7)

Each importer fills a workout's `sport` and `machine` from the source's own label,
with `field_basis.machine: source` (D297). A label that does not say where the
athlete trained gives machine `unknown`. Matching then fills an `unknown` machine
from the athlete's saved default for the sport, with `field_basis.machine:
preference_default`; a source's own machine is never replaced. The label tables are
in `src/import/labels.rs`.

- **Apple Health.** A workout gains `environment` from `HKIndoorWorkout`,
  `HKWeatherTemperature`, and `HKWeatherHumidity`, totals from `WorkoutStatistics`
  when its attributes and metadata do not give them, `HKElevationAscended`,
  `HKElevationDescended`, `HKAverageSpeed`, and `HKMaximumSpeed`. Cycling power,
  cadence, and speed records inside a workout become device recordings linked to
  it, with its pauses; one outside every workout is counted under the new skip
  reason "cycling readings outside any workout". The cycling threshold power
  estimate becomes an intensity reference with `basis: device`, written only when
  the value changed. These types were counted before as "unmapped HealthKit type".
- **WHOOP.** A "yes" to "Feeling sick or unwell?" is an `illness` report, and a
  "yes" to an injury or pain question an `injury` report (D310). The import key
  keeps the 2.1.0 kind, so a report stored before 3.0.0 is corrected, not doubled.
- **Strava.** A row's original FIT upload, plain or `.fit.gz`, is read with the FIT
  reader: its readings become recordings linked to the row's workout, and its
  totals, laps, sport, machine, and zone settings join it. An upload that cannot be
  read is left out with the reason. Strava's own power columns stay under their
  own names (D323, rule 10).

Tests: `tests/import_labels.rs`. The 2.1.0 comparisons remove the new workout fields
and read the new report kinds back as `note` and `soreness` through
`tests/import_support/v3_0_0.rs`.

## 7. `ath apply` runs threshold methods and saves results (spec section 6; D308, D322)

- `--record` is needed only by a calculation on one record. Without it, such a
  calculation is refused with 2.1.0's words: "error: required option '--record
  <id>' not specified".
- A threshold calculation (`critical-power`, `critical-speed`,
  `maximum-heart-rate`) reads a window of workouts and takes no `--record`, except
  its field tests, which read the one workout a person names.
- `--set <name>=<value>`, once for each, passes a threshold method's parameters,
  such as `sport=cycling` and `operation=critical_power_hyperbolic`. Any other
  calculation refuses it.
- `--save` previews the `calculation_result` the run would save, with
  `write_confirmed: false`; `--save --yes` saves it and prints its record ID. `--yes`
  without `--save` is refused.
- A result on a window has no `record_id`; the text output names the operation
  instead.

The help for `ath apply` lists the new options; every other help text keeps its
words. Tests: `tests/calculate_save.rs`, `tests/cli_inventory.rs`, and
`tests/cli_executable.rs`.

## 8. `ath lookup` reads a standard reference (spec section 9, D311)

`ath lookup <reference>` reads `athleticstandard:<database_id>/<record_id>@<revision>`
and answers `available`, `changed_since`, `deleted`, `erased`, `not_found`, or
`wrong_database`. A bare record ID, with `@<revision>` if wanted, gives the reference
to that record in this database and its answer. `--json` gives the answer with what
the lookup can say: the record type, current revision, and the times of the
revision, the change, the deletion, or the erasure. An erased record's answer names
no record type. The root help lists the command after `ath records`. Tests:
`tests/lookup.rs`, `tests/cli_inventory.rs`, and `tests/cli_executable.rs`.

## 9. `ath host` keeps a local copy of a hosted record (spec section 11, D313)

`ath host connect <url>` signs the owner in through the system browser, with the
authorization code flow and PKCE, and downloads the complete record into a new local
database. `--client-id` names the app ID the host's sign-in provider gave `ath`.
`--athlete` picks a record when the owner has more than one, `--issuer` names the
provider when the host does not, and `--to` names the new file. The refresh token is
kept in the computer's password store; `ATH_HOST_TOKEN`, an access token, takes its
place for scripts.

`ath host sync` receives the host's changes and then sends the changes made here, as
partial packages, so both copies hold the same history. `ath host status` shows what
waits to be sent. A record changed here and on the host is held as it is here and
not sent; `ath host resolve <record-id> --keep host|mine` settles it. `ath host
sign-in` signs in again, and `ath host disconnect` forgets the host and its saved
sign-in. Every other command works on the local copy, offline too.

`ath host test-kit <url>` is the host test kit (D314): it checks that the host lets
the owner download the complete record in the standard export format, and exits 1
when it does not. `--write` also checks that an export made right after a write
holds it.

The root help lists the command after `ath export`. Tests: `host/tests/sync.rs`,
`host/tests/test_kit.rs`,
`tests/cli_inventory.rs`, and `tests/cli_executable.rs`.
