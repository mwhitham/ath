# v3.0.0 progress

Status: **being built; not released.** The plan is [spec.md](spec.md).

| Step | What | Status |
|---|---|---|
| 1 | Plan, decisions D290–D317, device recordings study, reasoning guide | done |
| 2 | Shared shapes, `record_types` lookup table, migration step 8, version 3.0.0, retired workout fields | done |
| 3 | New record types and fields | done |
| 4 | Follow-up questions and `ath log` | done |
| 5 | Recordings and import changes | done |
| 6 | Calculations and their research | done |
| 7 | References and lookup command | done |
| 8 | Core and WebAssembly | done |
| 9 | `ath` connects to a host; host permissions; large writes; test kit | done: gate 2 passes, and the test kit passes against `ath-host` in both modes |
| 10 | Guides | done: each followed by an independent reader, and fixed |
| 11 | Synthetic journey and release evidence | done: gate 6 passes; release notes name step 8 |
| 12 | Phone library plan, decisions D325–D333 ([plan](appendix/mobile-library-plan.md)) | done |
| 13 | UniFFI crate, validation from the Swift package and the Android library | Mac and Android emulator pass; iPhone simulator not run |
| 14 | SQLite on phones: create, open, edit, close, reopen, save a copy, picked documents | Mac and two Android emulators pass; iPhone simulator and iCloud not run |
| 15 | Calculations from memory and SQLite through one reader interface | Mac and two Android emulators pass; iPhone simulator not run |
| 16 | Host client for Swift and Kotlin with browser sign-in | Mac and two Android emulators pass against a real host; live WorkOS not run |
| 17 | Release packaging, phone test runs, release gate | staged and installed locally; CI, simulator, and publication not run |

## Step 2: what was built

- Migration step 8 rebuilds `records` once and replaces the CHECK constraint on
  `record_type` with a foreign key to `record_types` (D292). `ath migrate` runs the
  steps in one transaction with foreign keys off, checks `PRAGMA foreign_key_check`
  before it commits, and switches them on again. The step's first statement stops it
  when foreign keys are on and records exist. `ath check` compares the rows of
  `record_types` with the version's list.
- Gate 4 (migration), locally: the 2.0.0 fixture and the 2.1.0 demo, each brought to
  step 7, move to step 8 with every row of every table unchanged
  (`tests/record_3_0_0.rs`). The npm 1.0.0 fixture goes through the full chain to
  step 8 in `tests/migration.rs`, row for row against the 2.1.0 migration.
- Gate 4 on a local libSQL server (sqld 0.24.32): a 2.1.3 copy of the invented demo
  moved to step 8 from the published file with every row unchanged, no broken link,
  and an unlisted record type refused. The guard stopped a run with foreign keys on
  and changed nothing.
- The host's qualification suite (`host_api.rs`, ignored by default) now passes
  against a local libSQL server: report save median 36 ms, demo package restore
  415 ms.
- Version 3.0.0 under the version rule of D290 (SPEC.md section 13). The 2.1.3
  migration and schemas are pinned in `tests/published_files.rs`.
- The shared shapes `sport`, `machine`, `machine_details`, `environment`, and
  `after` (`src/model/training.rs`, SPEC.md section 5.8).
- New writes refuse `maximum_heart_rate_bpm` and `resting_heart_rate_bpm` (D301).
  `ath correct` drops them and offers the maximum as an intensity reference.

## Choices made during the build

These follow the guide and the decisions. Each is open to review.

1. **Step 8 drops and recreates two views and two triggers.** A libSQL server uses
   SQLite 3.45, which refuses to rename a table while a view or trigger names a
   missing table, and it refuses temporary tables and `PRAGMA legacy_alter_table`.
   So step 8 drops `sql_v1_current_records`, `sql_v1_active_records`, and the two
   `record_revisions_record_type_matches_parent_*` triggers before the rebuild and
   creates them again with their published text.
2. **The host sends schema scripts one statement at a time to a libSQL server.**
   The libSQL client prints a batch's statements again from its own parse and drops
   the comma in `STRICT, WITHOUT ROWID`, so a remote database failed at step 7. This
   was a 2.1.3 bug; its live libSQL run was still pending.
3. **Empty shared shapes are refused.** `machine_details`, `environment`, and
   `after` each need at least one field, because an empty one says nothing.
   `threshold_reference` is refused without `work_above_threshold_kj`.
4. **Only the maximum is offered as an intensity reference.** `resting_heart_rate`
   is not an intensity-reference quantity, so `ath correct` drops it without an
   offer; resting heart rate comes from measured readings (D301).
5. **The host API description is not pinned yet.** It names the record schema
   folder of the current version, so it changes in 3.0.0. How a released API
   description is kept is a question for step 9.

## Open items carried forward

- The heart-rate zone and heart-rate load skills still show worked examples with a
  workout that holds `maximum_heart_rate_bpm`. Their tests store that workout the
  way an older program did. Step 6 moves both skills to the new operations, which
  read the maximum from an intensity reference.
- The host has no way yet to move a remote database from step 7 to step 8. Step 9
  adds it, with a provider restore point and a complete export first (D258). Done in step 9, part 3.
- One citation in `build-history/v3.0.0/appendix/maximum-heart-rate-study.md` has an
  author surname that the pre-push word check flags. A push needs the maintainer to
  review that line.

## Step 3: what was built

- Four authored record types: `intensity_reference`, `event`, `approval`, and
  `calculation_result`, each with its model, typed table, writer, export and
  import, erasure, Zod mirror, generated schema, demo record, and tests. The store
  finds the intensity reference in effect on a date, as known at a time, and refuses
  a tie.
- New fields on earlier types: preferences on the athlete profile; sport, machine,
  environment, the original file's fingerprint, `field_basis.machine`, and standard
  device-total names on workouts; groups, roles, and targets on planned blocks, and
  sport and machine on planned sessions; `event_id` on goals and training plans;
  injury and illness reports; power, distance, and energy scores.
- A package that declares a version before 3.0.0 cannot hold a 3.0.0 record type,
  field, or list value.
- Tests: 804 Rust tests and 103 npm tests pass. With every 3.0.0 addition removed,
  the generated JSON Schema equals the published 2.1.3 schema exactly (144 additions
  in the package schema, 2 in the series schema, 4 in the manifest schema).

## Choices made in step 3

6. **One link table for references inside a record's data.** `record_links` holds
   approval subjects, event results, pinned targets, and the threshold an `after`
   counts from, with a role for each. A write checks the kind of record each link
   names. Plain ID links (`goals.event_id`, `training_plans.event_id`,
   `athlete_reports.first_report_id`) are columns, as earlier ID links are.
7. **Erasure follows every new link, as it follows earlier ones (D107).** Erasing a
   threshold erases the sessions that pin it. Erasing an event erases the goals and
   plans that name it. Erasing a workout erases an event that lists it as a result,
   as erasing a workout already erases the planned session it completed. The
   preview lists each one.
8. **An approval cannot approve an approval,** and needs at least one subject.
9. **Blocks nest through three shapes.** A shape that contains itself cannot be
   built by the model, so the session block, the child block, and the leaf block are
   three shapes with the same fields; the leaf has no `blocks`.
10. **Group rules.** `rounds` needs `round_count`; `amrap` needs `time_cap_s` and
    refuses `round_count`; `emom` needs `round_interval_s`, which no other format
    takes; `reps_by_round` has one number for each round; a group needs blocks and
    blocks need a group format.
11. **Target units.** An effort target's unit names its rating scale, such as
    `rpe_1_10`. Cadence uses the sport's unit (D304).
12. **Problem reports.** `side` is used only on an injury report. The other problem
    fields are used only on injury and illness reports. `first_report_id` names a
    report of the same type.
13. **Evidence is required** for `basis: test` and `basis: recorded`, and for every
    calculation result.
14. **The export manifest counts all 28 record types,** including those with no
    records, as 2.1.x counted all of its types.
15. **The demo holds one record of each 3.0.0 type.** The tests that compare with
    2.1.0 output read the preserved 2.1.0 fixture or leave the 3.0.0 records, their
    zero counts, and the step 8 columns out of the comparison.
16. **The threshold methods that the supplement opens to rowing** also accept a
    rowing machine for `critical_power_linear_work_time`, and
    `critical_speed_linear_distance_time` also writes
    `distance_capacity_above_threshold` (D319). Both are recorded here for step 6.

## Step 4: what was built

- `ath log` lists follow-up questions in its preview, with `question_count`, and
  takes answers with `--answer <id>=<value>`. At a terminal it says how many there
  are and asks each one; Enter skips it. A skipped answer leaves its field empty.
  `--assume` is accepted only for an assumable question when the athlete chose
  `ask_none`, and the value is labelled as assumed.
- The lift example works: "I just did a 405 lb back squat one-rep max" saves the
  workout with its set, and saves an `intensity_reference` for `one_rep_max`
  (183.70490985 kg, `basis: test`, the workout as evidence) only after yes to both
  questions.
- The injury example works: "Left knee pain since Tuesday" fills `injury`, `knee`,
  `left`, and the date, sets `problem_status: new`, and asks the onset and the
  training impact. A later report of the same knee asks whether it is the same
  problem and links the first report.
- A structured workout that names a sport and no machine takes the saved default,
  an answer, or an assumption; otherwise it is `unknown` and the question is listed.
- The tool skill lists every record type's questions in
  `skills/athletic-standard/references/questions.md`. The command-line changes are in
  [cli-changes.md](appendix/cli-changes.md).
- Tests: 816 Rust tests and 103 npm tests pass.

## Choices made in step 4

17. **Only a workout's machine can be assumed.** The lift and injury questions
    change what is saved, so with `ask_none` they are left unasked and their fields
    stay empty; no maximum is saved.
18. **A lift is converted to kilograms exactly** (1 lb = 0.45359237 kg) for the
    intensity reference. The workout's set keeps the pounds the athlete wrote.
19. **A lift that was not one full repetition** keeps the athlete's text on the
    workout, without a set.
20. **"Since Tuesday"** is the most recent Tuesday before the entry's date, in the
    athlete's time zone. Said on a Tuesday, it means a week earlier.
21. **An injury with no earlier open report of the same region and side** is
    `problem_status: new`, because the record shows no earlier one.

## Step 5, part 1: device recordings

- `device_recording` is the 29th record type (D305). Its record holds the measured
  fields, the quantity, unit, reading kind, start and end, window length, reading
  count, pauses, and a list of blocks. The readings are in
  `device_recording_blocks`, one row per window and part, each with its own
  version, the revisions it is current for, and a SHA-256 of its readings text.
- A correction writes a new version of only the blocks whose readings changed; the
  old version stays and ends at the new revision. A recording can be read at any
  revision.
- The documented range query (`RANGE_BLOCKS_SQL` in `src/store/recording.rs`)
  seeks the partial index on `(quantity, first_ms)` among current blocks.
- A package carries each recording as `recordings/<id>.ath-recording.json`, with
  every version of every block. Restore checks each block's hash and count; a merge
  adds the versions the database lacks. Erasing a route erases the results that
  read it and leaves the power recording; an older workout with embedded
  coordinates is listed in the erasure preview.
- `ath recordings` reads one recording, at its current or an earlier revision, or
  one quantity across recordings in a time range. `ath records list` gives each of
  the five 3.0.0 types a short summary. Both changes are in
  [cli-changes.md](appendix/cli-changes.md), changes 3 and 4.
- Gate 1: the 90-day test reads one minute from 1 block. The five-year release run
  (1,825 days of power, built in release mode) read 1 block in 0.92 ms. The check
  with an independent `sqlite3` program is part of step 11's release evidence.
- Gate 3 passes: `tests/recordings.rs`.
- Tests: 824 Rust tests and 103 npm tests pass; 16 are ignored, including the
  five-year run.

## Choices made in step 5

22. **A window is about 300 readings at the recording's usual spacing**, in whole
    seconds, from 1 second to 1 hour. The usual spacing is the median time between
    readings, so one long gap does not stretch every window.
23. **A window with more than 2,000 readings or 256 KiB of readings text is split
    into parts.** Each part is its own block row and version.
24. **A package stores block readings as JSON text, byte for byte as in the
    database,** so the hash in the record checks the file without re-encoding.
25. **`ath recordings` returns at most 100,000 readings unless `--limit` says
    otherwise,** and says when it stopped early. That is about a day of one-second
    readings.

## Step 5, part 2: the FIT reader

- The decoder reads every base type, arrays, 64-bit values, developer fields,
  compressed timestamps, and chained files. The three 2.1.0 faults in the device
  settings study (section 1.1) are fixed: a `float32` is a float, a definition with
  developer fields keeps the reader in place, and compressed timestamps are read.
- An activity becomes one workout per session with sport and machine, device
  totals, laps, weather, and `original_file`, and one device recording per
  quantity: heart rate, position, power, cadence, speed, distance, altitude, and
  temperature. Timer stops are pauses. Running and walking cadence is doubled.
- Zone settings become device intensity references under D303, D321, and D323. A
  renamed copy of a file is found by its fingerprint and left out.
- Import matching gained three rules (`src/import/rules.rs`): a recording follows
  its workout's ID and is left out with it, a device setting is written only when
  the device's own value changed, and a fingerprint already stored leaves the file
  out. Readings travel through staging and are written in pieces of at most
  500,000 readings.
- Migration step 8 adds `workout_sessions.original_file_sha256` with an index, so
  the fingerprint lookup reads one index entry.
- The 2.1.0 comparisons fold each FIT recording back into its workout and require
  the readings to equal what 2.1.0 stored.
- Tests: 835 Rust tests and 103 npm tests pass; 16 are ignored.

26. **A FIT session is a workout.** A multisport file is one workout per session;
    the second has the key `<file>#session-2`. A file with no session is one
    workout, as in 2.1.0.
27. **A recording starts at its own first reading,** so its windows are counted from
    the first time the device recorded that quantity (spec section 4.7).
28. **The FIT reader keeps 2.1.0's names for heart rate and positions** in
    `understood` (`heart_rate_samples` and `route`) and adds the other quantity
    names.
29. **A device setting's effective date is the workout's date in the athlete's time
    zone,** or its UTC date when the profile names none. Its `method` names where it
    came from: `fit_time_in_zone`, `fit_zones_target`,
    `fit_session_threshold_power`, or `fit_user_profile`.
30. **A user profile's maximum heart rate for running or cycling** is saved only for
    the workout's own sport, with the workout's machine, and only when the file's
    zone settings hold no maximum. The all-sports maximum is saved with no sport.
31. **A setting from a file with no sport is not saved,** and the import says so,
    because a threshold needs a sport and machine (D294).
32. **A repeated import of the same file keeps each device setting's first
    `authored_at`,** so it matches instead of becoming a correction.
33. **Rowing-machine and ski-erg power is marked `computed_by_source`** whatever the
    manufacturer, because those monitors work out watts from the flywheel (D323,
    rule 14).

## Step 5, part 3: Apple, WHOOP, and Strava

- Every importer fills `sport` and `machine` from its label (`src/import/labels.rs`),
  and matching fills an `unknown` machine from the athlete's saved default (D297).
- Apple: indoor flag and weather as `environment`; `WorkoutStatistics`, climb,
  descent, and speed totals; cycling power, cadence, and speed as recordings with
  pauses; the cycling threshold power estimate as a device intensity reference.
- WHOOP: a "yes" to feeling sick is an illness report, and a "yes" to an injury
  or pain question an injury report (D310).
- Strava: original FIT uploads, plain or `.fit.gz`, give the row's workout its
  recordings, totals, laps, sport, machine, and settings.
- The provider matcher now links recordings to their workout and applies the device
  setting rule, as the keyed matcher does.
- The changes are in [cli-changes.md](appendix/cli-changes.md), change 6.
- Step 5 is done: release gates 1 and 3 pass (`tests/recordings.rs`).
- Tests: 841 Rust tests and 103 npm tests pass; 16 are ignored.

34. **Apple running power and running speed stay sample series,** as 2.1.0 stores
    them. Only the cycling types, which 2.1.0 did not read, become recordings.
    Moving the running types would change where every earlier Apple import keeps
    them; it can be a later change.
35. **An Apple workout has no `original_file`.** The smallest file that holds it is
    the whole `export.xml`, which changes with every export, so a fingerprint would
    make each new export rewrite every workout.
36. **`HKWeatherHumidity` from 0 to 100 is the percent itself;** from 100 to 10,000
    it is divided by 100, because exports write `7600 %` for 76%.
37. **Apple's cycling threshold power has machine `unknown`,** because Apple does
    not say whether the rides were on a trainer. It applies automatically only after
    the athlete says which machine (D295).
38. **The saved default machine fills only `unknown`.** A machine the source named
    is never replaced.
39. **The WHOOP import key keeps the 2.1.0 kind,** so re-importing an export saved
    before 3.0.0 corrects the old report instead of adding a second one. Only a
    2.1.0 note becomes an illness and only a 2.1.0 soreness report an injury.
40. **A Strava row's original FIT file gives the sport and machine,** because the
    device's label says more than the typed activity type.
41. **A renamed copy is found only within one route.** The same FIT file imported
    from Garmin and from Strava stays two records, one per source.
42. **A cycling reading belongs to the first workout whose time holds it.** One
    outside every workout is counted as left out.
43. **An Apple workout's own climb wins over the climb worked out from its route,**
    and a `WorkoutStatistics` total fills a total only when the workout's
    attributes and metadata do not give it.

## Step 6, part 1: calculations on one workout, and the threshold arithmetic

- Calculations now read device recordings and intensity references
  (`src/calculate/recorded.rs`, `recorded_inputs.rs`, `workout_ops.rs`) and list
  every record and revision they read (D302).
- New skills: `best-efforts` (`best_mean_efforts`, D306), `power-zones`
  (`time_in_power_zones`), `work-capacity-balance`
  (`work_capacity_balance_exponential`, Skiba et al., 2012), and
  `plan-against-result` (`planned_blocks_against_laps`).
- `heart-rate-zones` and `training-load-heart-rate` move to new operations,
  `time_in_zones_from_maximum_reference` and `banister_trimp_from_references`.
  They read the maximum from an intensity reference and the resting heart rate
  from the latest measurement on or before the day. The old operations keep their
  arithmetic (D230).
- `src/calculate/thresholds.rs` holds the arithmetic of the 17 threshold methods
  and the two maximum heart-rate estimates, with every worked example in the three
  studies as a test (36 tests).
- An unedited calculation copy installed by 2.1.2 or 2.1.3 is now recognised and
  updated (D231). The list held only the 2.0.0 to 2.1.1 files, so such a copy
  would have kept the retired workout field.
- The supplement's three-parameter example (4.3) printed 6 iterations; its own
  stopping rule gives 5, which an independent script confirms. The study now says
  5 and explains the correction.
- Tests: 882 Rust tests and 103 npm tests pass; 16 are ignored.

44. **The best-efforts gap rule.** D306 names a gap rule without stating it. A
    reading holds its value until the next reading for at most 5 seconds
    (`max_gap_s`); a timer stop ends the hold; a second no reading holds is
    uncovered; a stored zero is a value. An effort counts only when every second is
    held. Readings are read on a one-second grid from the recording's start.
45. **Power zones use seven levels at 55, 75, 90, 105, 120, and 150 % of threshold
    power,** the scheme in common use. They are `zone:` lines, so an athlete can
    change them.
46. **Work-capacity balance treats an uncovered second as no spending,** with
    recovery going on through it. When a workout has two power recordings, the one
    with more covered seconds is used.
47. **Plan against result pairs blocks with laps by position.** A rounds group
    repeats its blocks; any other group is one step. A percent target uses the
    reference it pins, else the one in effect when the workout started (D300).
48. **A maximum heart rate with no sport is used when the workout's sport has none
    of its own,** and the result names the one used (D320).

## Step 6, part 2: threshold and maximum heart-rate skills, and saved results

- `critical-power` runs 10 operations, `critical-speed` 7, and
  `maximum-heart-rate` 2: the 17 threshold methods of the two studies and the two
  maximum heart-rate estimates (D320, D322). `src/calculate/window.rs` reads each
  method's inputs: a window of workouts with the requested sport and machine, or
  the one test workout a person names.
- `ath apply` takes `--set name=value`, runs a window method without `--record`,
  and saves a `calculation_result` with `--save --yes` (D308). Every result lists
  `references_to_save` and what a person must confirm first; a fit that is not
  acceptable lists nothing to save. The change is in
  [cli-changes.md](appendix/cli-changes.md), change 7.
- The worked examples run the main study's 7.1, 7.4, and 7.5 from recordings, and
  the maximum heart-rate study's step-rate rule and age formula.
- `docs/contributing-a-calculation.md` explains how to add a method.
- Step 6 is done: every worked example runs, and the research is in the appendix.
- Tests: 884 Rust tests and 103 npm tests pass; 16 are ignored.

49. **One skill holds a family of operations.** A threshold skill's block lists its
    operations with `operation:` lines; the first is the default, and `--set
    operation=` chooses another.
50. **A saved result's numbers are every number in the method's result,** named by
    their path, with units read from the names. A true or false label is saved as 1
    or 0 with unit `boolean`, because a calculation value is a number (D308).
51. **The tool writes the calculation result** (`author_type: tool`, with the
    operation as `calculation_version`). An intensity reference saved from it is
    written by the person who confirms it, through `ath log`, citing the result.
52. **A window of `window_days` days ends on `end_date`, both included,** in the
    athlete's time zone: 90 days ending 31 October start on 3 August.

## Step 7: references and the lookup command

- `src/store/lookup.rs` reads and writes the text form
  `athleticstandard:<database_id>/<record_id>@<revision>` and answers a lookup
  (D311). `ath lookup` runs it, and gives the reference to a record in this
  database from its bare ID.
- All six answers are tested through the command: available, changed since,
  deleted, erased, not found (no record, and no such revision), and another
  database (`tests/lookup.rs`). The plan's "five answers" counts changed since and
  deleted together; both are tested.
- SPEC section 9a and [cli-changes.md](appendix/cli-changes.md), change 8.
- Tests: 886 Rust tests and 103 npm tests pass; 16 are ignored.

53. **An erased record answers `erased` before anything else,** and names no record
    type, because erasure leaves only a marker without values.
54. **A deleted record answers `deleted` even when a later revision exists,** because
    deletion is the newer fact.
55. **A revision number the record never had answers `not_found`.**

## Step 8: one core, with a WebAssembly build

- `core/` (`athleticstandard-core`) holds the record model and its checks, the JSON
  rules, the threshold arithmetic, and the exact statements a save needs
  (`save.rs`). It has no file, database, or network access. `src/` re-exports it,
  so every existing path still works, and runs the save statements on SQLite.
- `core/src/engine.rs` answers one JSON request: `version`, `model.validate`,
  `save.statements`, and `thresholds.<operation>`. The protocol's validator calls
  it too, so the native program and the WebAssembly build run one function.
- `wasm/` (`athleticstandard-wasm`) exports three functions (`ath_alloc`,
  `ath_call`, `ath_free`) and imports nothing. It adds no logic and no new
  dependency.
- **Gate 5 passes:** 7,452 requests, 0 different (`tests/wasm_gate.rs`, run with
  `--ignored` because it builds the module). The requests are every case of every
  model vector, the save statements of every current record in the demo database,
  and the threshold worked examples.
- **Size:** 1,793,841 bytes; 433,388 bytes with gzip and 316,832 with brotli. That
  is under Vercel's edge limit of 1 MB after gzip on its smallest plan, and far
  under Cloudflare Workers' 64 MiB uncompressed limit.
- The npm package ships the module as `athleticstandard/core/wasm`, loaded by
  `athleticstandard/core`. `pack.mjs` takes the tested module with `--core`, as it
  takes the tested executables; the module is not committed.
- Tests: 887 Rust tests and 104 npm tests pass; 17 are ignored, including gate 5.

56. **Gate 5 compares the core's operations, not database calculations.** The core
    has no database by design (D312), so a calculation that reads records runs in
    the native program. Everything the core does is compared byte for byte.
57. **The WebAssembly interface is three plain functions with JSON text,** so it
    needs no bindings library and runs in any WebAssembly host.
58. **Building the module needs the `wasm32-unknown-unknown` target.** It was
    installed on this machine with `rustup target add wasm32-unknown-unknown`.

## Step 9, part 1: the seven coach permissions

- `ath-host` has the seven permissions of D315: `read_workout_summaries`,
  `read_workout_details`, `read_gps_routes`, `read_injury_illness_reports`,
  `read_training_setup`, `add_coach_notes`, and `add_programming`.
- New coach routes: a workout's details and recordings, a recording's readings,
  injury and illness reports, the training setup, and programming of intensity
  references, events, and approvals of plans. The owner switches permissions off
  with `PUT /v1/athletes/{id}/grants/{grant_id}/permissions`. The routes are in
  `schema/3.0.0/host-api.json` and `docs/hosting.md`, sections 7.5, 7.6, and 8.
- Tests: `host/tests/host_api.rs`, in directory mode and remote mode. 889 Rust tests
  and 104 npm tests pass; 17 are ignored.

59. **GPS needs its own permission on top of workout details.** Details without it
    leave out the workout's `route` and its position recordings, and a position
    recording's readings are refused.
60. **A coach approves plans and planned sessions only,** under `add_programming`.
    An approval of anything else is refused.
61. **Switching a permission off raises the access epoch,** as revocation does, so a
    coach write already waiting fails. Adding one needs a new offer the athlete
    approves.

## Step 9, part 2: large writes in pieces

- `ath-host` takes a large write in pieces (#62). The owner starts a staged write
  with its records, sends each recording's readings in numbered pieces, and commits.
  Four new routes: `POST /v1/athletes/{id}/staged-writes`, `GET` and
  `PUT .../pieces/{record_index}/{piece}` on one staged write, and
  `POST .../commit` with an `Idempotency-Key`. They are in
  `schema/3.0.0/host-api.json` and `docs/hosting.md` section 7.4.
- In remote mode, a change whose JSON is larger than 1 MiB is not written to the
  replication log, because a libSQL server refuses one value of more than about
  5 MB. Another host copy finds the gap and rebuilds its working copy from the
  server. The host and the library's `commit_replicated` follow the same rule
  (`MAX_LOGGED_CHANGESET_BYTES`).
- Gate 2 passes: `host/tests/staged_writes.rs` sends a three-hour ride with eight
  recordings (24 pieces, 86,400 readings) and a 24-hour ride (24 pieces, 86,400
  readings), interrupted at several points. Each finishes exactly once. Nothing is
  visible on either host copy before its commit. It runs in directory mode and in
  remote mode with two host copies. `tests/replica.rs` checks the log rule in the
  library.
- 892 Rust tests and 104 npm tests pass; 17 Rust tests and 1 npm test are ignored.

62. **A staged write names each recording's piece count when it starts.** Without
    it, the host cannot tell a finished upload from an interrupted one, and a commit
    after the first hour would save a short ride. A commit is refused until every
    piece has arrived, and names the first missing one.
63. **Each piece is checked against its recording when it arrives.** A reading that
    does not fit its quantity, such as a number for a position, is refused at once,
    not at the commit. The same piece sent again changes nothing; a different piece
    under the same number is a conflict.
64. **Pieces wait on the local disk of the host copy that received them,** for at
    most 24 hours, as uploads do for one hour. They are not cleared when the host
    restarts, so an upload can resume after a restart.
65. **The commit's receipt is keyed on the write ID.** A repeat with the same key
    gets the first answer even after the pieces are removed, so a client that lost
    the answer can ask again safely.

## Step 9, part 3: `ath-host migrate`

- `ath-host migrate --config <file> --backup <folder> [--athlete <id>]` brings each
  athlete's database from SQL step 7 to step 8. It refuses to run while a host uses
  the data folder. A host that meets a step-7 database refuses that record and
  logs that `migrate` is needed.
- Directory mode runs the library's migration with its verified backup (D124).
- Remote mode (D258), in order: a copy of every table of the server database,
  checked row for row; a trial migration of a second copy, the database check, and
  the complete package with every attachment from the bucket; the server's steps in
  one transaction with foreign keys off and `PRAGMA foreign_key_check` before the
  commit; a row-for-row comparison of the server with the trial copy. A failure
  before the server transaction leaves the server unchanged.
- Gate 4 on the stand-in server: the invented 2.1.0 demo, brought to step 7, moves
  to step 8 with every row of every step-7 column unchanged and the new tables
  empty, in both modes (`host/tests/migrate.rs`). With an attachment file missing
  from the bucket, the export fails and the server stays at step 7.
- `docs/hosting.md` section 10.8 is the operator's procedure.
- 894 Rust tests and 104 npm tests pass; 17 Rust tests and 1 npm test are ignored.

66. **The restore point in remote mode is the host's own checked copy of the server
    database,** for every provider. A plain libSQL server has no restore point a
    program can ask for, so the host cannot rely on one. On Turso Cloud, the guide
    also tells the operator to note the time, because the provider's point-in-time
    restore can return each database to it. The complete package is the second
    safeguard D258 asks for.
67. **The package comes from a migrated copy, not from the server.** This version
    cannot read a step-7 database as a record, so the trial migration runs first and
    the export is made from its result. The trial also proves that the step runs on
    this data before the server is touched.
68. **`migrate` moves only from step 7.** Every database a 2.1.3 host made is at step
    7. An older server database is refused with advice to export it and restore the
    package, because step 2 needs the library's repair, which runs only on a local
    file.

## Step 9, part 4: partial packages and the sync merge

- `ExportOptions::records` exports only the named records, each with its complete
  history, recordings, attachments, deletions, and erasure markers. The manifest
  then says `partial: true` (SPEC.md section 8.4). A partial package merges only
  into the database it came from and never restores an empty one.
- `package::sync::merge_changes` merges a partial package for a sync (D313). It
  erases and deletes as the other copy did, keeps a record that is further on
  here, and handles a record changed on both copies: a host refuses the package,
  and a local copy keeps the incoming history after it saves the person's version
  in a review folder. `records_changed_since` lists what changed from the change
  log.
- Tests: `tests/sync.rs`, six cases. 900 Rust tests and 104 npm tests pass; 17 Rust
  tests and 1 npm test are ignored.

69. **A sync moves complete record histories, as partial packages, in both
    directions.** Both copies then hold the same revisions with the same times and
    authors, so the package merge rule (D40, D90) decides every later sync the same
    way on both sides. Sending only the new data through the ordinary write routes
    would give each revision a new time on the host, and the two histories would
    never match again.
70. **The partial export filters the export's own queries.** Views with the
    tables' names in SQLite's `temp` schema hold only the chosen records, and every
    export query reads through them. A second copy of the export code would drift
    from the first.
71. **A host never loses a person's change in a conflict; a local copy saves it.**
    The host refuses a package with a record changed on both copies. The local copy
    takes the host's history and writes the person's version to a review file, which
    the command names. The person then corrects the record again if they want their
    version back.
72. **A merge with nothing new changes nothing,** not even the database revision, so
    a repeated sync is cheap and a repeated push is safe without a write receipt.
73. **Choice 71 is replaced: a local copy holds a record changed on both copies, and
    the person chooses.** D91 says a merge never chooses a conflict, and taking the
    host's version on its own would do that. The sync merges everything else and
    leaves the record as it is here. `package::sync::resolve_held` then keeps the
    host's history, or keeps the host's history with the person's version as a new
    revision on top, so both versions stay in the record. The person's version is
    saved to a file until the choice is complete.

## Step 9, part 5: `ath` connects to a host

- `ath host connect <url>` signs the owner in through the system browser
  (authorization code with PKCE, a loopback redirect, `resource` set to the host)
  and downloads the complete record into a new local database. `ath host sync`
  receives the host's changes and sends the local ones as partial packages.
  `ath host status`, `ath host resolve`, `ath host sign-in`, and `ath host
  disconnect` complete the set (`build-history/v3.0.0/appendix/cli-changes.md`,
  change 9). Every other command works on the local copy offline.
- The host gains `GET /export?since=<revision>`, the partial package of what
  changed, and `POST /merge`, which takes the owner's partial package. A merge
  refuses a coach's revision, deletion, or new coach authorship, and notes
  erasures in the directory before it makes them. `docs/hosting.md` sections 6.3
  and 7.9.
- The library holds the client (`runtime::host_sync`, `runtime::sign_in`) and the
  zip helpers the host used (`package::zipped`), so `ath` and the host pack
  packages the same way.
- Tests: `host/tests/sync.rs` runs two devices against one host in directory mode,
  and against two host copies in remote mode: offline logs, a ride with 10,800
  readings, a change from another app, a record changed on both devices and
  resolved, an erasure, and a refused coach authorship. It also signs in through an
  invented sign-in provider and drives the commands in-process. 906 Rust tests and
  104 npm tests pass; 17 Rust tests and 1 npm test are ignored.

74. **A sync receives first, then sends.** The host's changes are merged before the
    local ones go, so a record changed on both sides is found on the device, where
    the person can choose, and the host refuses only in a race.
75. **The local copy is a new file.** `connect` refuses an existing file, so no local
    record is replaced by a download. To bring an existing local record to a host,
    restore its package into an empty hosted record with `PUT /package`, then
    connect.
76. **No secret is written beside the database.** The connection file holds the
    host's address, the athlete ID, the database ID (D256), and the two revisions
    the last sync reached. The refresh token is in the password store.
    `ATH_HOST_TOKEN` gives an access token to scripts instead.
77. **A partial package from the same database merges into an empty record.** A
    device's first sync to a new hosted record would otherwise look like a restore,
    which a partial package may never do.

## Step 9, part 6: the host test kit, the guide for other hosts, and the npm client

- `ath host test-kit <url>` checks that a host lets the owner take the complete
  record away (D314): the export downloads, is a complete package, matches its
  digest, restores and passes `ath check`, holds every record the change list
  names, and is the same on a second download; with `--write`, it holds a write
  made just before. Sync support is reported as optional. It exits 1 when a
  required check fails.
- The kit passes against `ath-host` in directory and remote mode, and fails an
  invented host whose export has a wrong digest and leaves a listed record out
  (`host/tests/test_kit.rs`).
- `docs/hosting.md` section 13 is for builders of other hosts: the kit, keeping
  account IDs in the app with the `database_id` beside them (D256), and the
  guidance for edge platform databases (D316). The limits table lists staged
  writes and the replication log rule.
- The npm host client has the seven permissions and every new route: partial
  exports, merges, staged writes, narrowing a grant, and the coach's workout
  details, recordings, problem reports, training setup, and programming. A test
  against `ath-host` sends a recording in pieces and merges a partial package.
- Step 9 is done. 909 Rust tests and 105 npm tests pass; 17 Rust tests and 1 npm
  test are ignored.

78. **The test kit is an `ath` command, not a Rust test.** A builder of another host
    may not use Rust; `ath` installs through npm, so any builder can run the kit
    against their own address.
79. **The kit uses the export route of host API version 1.** D314 asks for the
    complete record in the standard export format. The published API names one
    route for it, so a host that passes serves every client the same way.
80. **The kit reads only, unless asked to write.** A real record is not changed by a
    check. `--write` adds one note, so it is for test records.

## Step 11, part 1: gate 6, the synthetic journey

- Gate 6 passes (`host/tests/journey.rs`). The athlete works through the real `ath`
  commands on a local copy connected to `ath-host`, and the coach through the host
  API: a threshold and an event; a plan and a session with a power target pinned to
  the threshold, drafted by an agent; the coach's approval of both, received by
  `ath host sync`; an invented 20-minute FIT ride imported with its recordings,
  which completes the session through `ath correct`; `ath apply power-zones --save
  --yes`; an injury report and a correction of it; `ath export`, and a restore with
  `ath init --empty` and `ath import` that passes `ath check`. The restored record
  matches the host's export, and every reference in it resolves: 6 versioned
  references through `ath lookup`, each available or changed since, and 4 record IDs,
  each available.
- 910 Rust tests and 105 npm tests pass; 17 Rust tests and 1 npm test are ignored.

## Step 11, part 2: `ath-host migrate` on a libSQL server

- On a real libSQL server (sqld 0.24.32), foreign keys stayed on inside the
  migration's transaction, so step 8 could not run. A statement sent outside a
  transaction runs on its own stream, so the pragma sent first was lost. The
  pragma and `BEGIN IMMEDIATE` now go in one batch, the transaction checks that
  foreign keys are off, and a failure rolls it back.
- `host/tests/migrate.rs` gains a test against a libSQL server, skipped by default
  like the qualification suite. The invented 2.1.0 demo at step 7 moved to step 8
  on the server in 0.55 s, with every step-7 row unchanged. The qualification suite
  passes on the same server: scenarios in 5.9 s, a report save in 53 ms (median).

## Step 10: the guides, checked by an independent reader

- An independent reader followed each guide in a clean checkout. `hosting.md`
  could be followed: the host built and served, and every route that needs no
  sign-in matched. `contributing-a-calculation.md` and `upgrading-to-3-0-0.md`
  could not be followed as written.
- Fixed from that reading:
  - The calculation guide gives the real path of the threshold arithmetic
    (`core/src/thresholds.rs`), says only `core/` is in the WebAssembly build,
    names every place an operation must be connected for one-record and window
    methods, says skills are built in by `build.rs`, and names
    `SKILLS_ADDED_AFTER_2_1_0` in `tests/cli_golden.rs`.
  - The upgrade guide gives `ath migrate --yes` and `--confirm-migration`, the
    `ath init --yes --empty` step before restoring a package, and the true way to
    save a maximum heart rate: log an `intensity_reference`, dated on or before the
    workouts. `ath correct` shows the old maximum but does not save it.
  - The hosting guide says the API description is built, lists
    `staging/writes/`, says `--days` above 90 is cut to 90, and puts "Keeping a
    copy in step" at 7.8 before "Not in version 1 yet" at 7.9.
- Step 10 is done.

## Step 11, part 3: release evidence and release notes

- [release-evidence.md](appendix/release-evidence.md) records the checks and all six
  gates. Gate 1 was also run by the stock `sqlite3` program on a five-year invented
  file (21,900 blocks): the documented query visited 7 blocks and returned 1, which
  held the minute's 60 readings.
- [release-notes.md](appendix/release-notes.md) is the draft release text. It names
  migration step 8 and its one-time rebuild of `records` first.
- Step 11 is done, and so is the build of 3.0.0. Nothing was pushed or published.

## Step 13: the UniFFI crate and the first phone builds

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
  accepted on the build machine; it has not run yet.

## Step 14: real athlete files on phones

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
  SQL step 8.
- The desktop round trip runs on each platform: the desktop `ath` creates the file, the
  phone library corrects one reading, closes and resumes the file, and saves it, and the
  desktop `ath` checks the saved file. Results are in step 17.
- Not run: the iPhone simulator (it needs Xcode's license accepted on this machine),
  and the iCloud Drive picker on a signed-in device.

## Step 15: calculations from memory and from a file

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

## Step 16: the host client with browser sign-in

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

## Step 17: release packaging and the phone release gate

- `mobile/scripts/stage-apple.sh` and `mobile/scripts/stage-android.sh` build the
  release packages, install them the way an app does, and run every phone test
  through the installed copy. Results are in
  [release-evidence.md](appendix/release-evidence.md#6-iphone-and-android-packages).
- The Android consumer app keeps only the library's two ABIs, because JNA carries
  more. Its shrunk release build needed two test-only rules, both in the consumer: the
  AndroidX test libraries name annotation classes they do not ship, and the test APK
  uses the app's copies of the Kotlin standard library and `androidx.tracing`. The
  library's own consumer rules needed no change.
- The `mobile-apple` and `mobile-android` jobs in `validate.yml`, the
  `publish-mobile` job in `release-cross-platform.yml`, and
  `release-mobile-packages.yml` are written but have not run on GitHub. The 16 KB
  emulator run is local only: GitHub's Linux runners have no 16 KB x86_64 image.
- Runnable examples: the consumer app is the Android example, and
  `swift run AthleticStandardExample` is the Swift one. The Android example ran
  offline on an emulator. The Swift example builds; its window was not opened.
