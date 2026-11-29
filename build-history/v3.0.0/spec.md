# Athletic Standard 3.0.0 — training records, device recordings, and one engine everywhere

Status: **plan approved by the maintainer on 2026-11-27; not built; not released.**
The decisions are D290–D317 in [decisions.md](decisions.md). The study behind the
device recordings is [device-recordings-study.md](appendix/device-recordings-study.md).

Version 3.0.0 lets the record hold what coaches and endurance athletes plan and
measure: thresholds, events, structured intervals, coach approval, power and other
second-by-second readings, saved calculation results, and injury and illness
reports. It runs the same rules and arithmetic wherever an app runs, including
edge platforms and browsers, through one Rust core. It lets `ath` connect to a
record stored on a host.

Local use does not change and needs no account (D75). The record stays "not an app,
not a coach, not medical advice": the record holds facts and names methods; skills
supply the arithmetic and the coaching.

## 1. The result

| Person | What they can do | What success looks like |
|---|---|---|
| Athlete | Log a lift, a threshold, an event, an injury in plain words. Skip any follow-up question. Import a ride and keep every reading. | Nothing is guessed silently. Every reading the device supplied is kept and can be corrected or erased. |
| Coach | Approve an AI-drafted plan. Set thresholds and events. Write intervals as a percent of a threshold, with repeats, AMRAPs, and EMOMs. Read what the athlete allowed. | The approval names the exact versions approved. Targets follow the athlete's current threshold. |
| App developer | Check records and run calculations inside an edge platform or a browser, using the same engine as `ath`. Cite an exact record from outside the record. | Same answers as `ath`, from the npm package. |
| Host operator | Serve coaches with seven permissions. Pass a test kit that proves the owner can take the complete record away. | Long recordings sync once and completely, even after an interruption. |
| AI agent | Ask for an average, a best effort, or one minute of readings. | Gets the answer and the recording it came from, not the whole ride. |

## 2. Scope

In 3.0.0:

- The record changes in section 4, migration step 8 (section 5), and version 3.0.0
  under a clearer version rule (section 13).
- The calculation methods in section 6, each with code, a skill file, tests, and a
  decision.
- Import changes in section 7, including second-by-second FIT data and device
  threshold settings.
- Follow-up questions (section 8).
- A standard record reference and a lookup command (section 9).
- A Rust core without file, database, or network access, and a WebAssembly build of
  it in the npm package (section 10).
- `ath` connecting to a record on a host (section 11, issue #58).
- Host permissions, the complete-download rule and its test kit, and large writes
  sent in pieces (section 12, issues #60 and #62).
- A guide for contributing a calculation method.

Not in 3.0.0 (tracked as issues):

- Identity that works across hosts (#51).
- Live-connection mappings for the new data (#53).
- Keeping original workout files (#54).
- A new database ID for a deliberately separated copy (#55).
- Ready-made host builds and container image (#56), live sign-in tests (#57), a host
  setup skill (#59), storage in edge platform databases (#61), pending live runs
  (#63), and iPhone and Android builds (#64).

## 3. Rules this plan follows

- [What goes in the record](../../docs/what-goes-in-the-record.md) is the guide for
  every new field (D291). Its proposed rules are adopted by D291.
- Accuracy comes before convenience. A value goes where it belongs. A calculation
  reads every record it needs and lists each one (D302).
- One idea has one name everywhere. Different shapes get different names. No brand
  names in fields, value lists, or the methods `ath` ships (D291).
- Fill in what measured data or saved preferences show. Ask for the rest. Never
  guess silently (D298).
- The two-tier wall holds. Every new record type below says its class.

## 4. The record in 3.0.0

### 4.1 Shared shapes

**`sport`** (what the body is doing): `running`, `walking`, `cycling`, `swimming`,
`rowing`, `cross_country_skiing`, `strength`, `functional_fitness`, `other`.

**`machine`** (required wherever `sport` is present): `none`, `treadmill`,
`stationary_bike`, `air_bike`, `rowing_machine`, `ski_erg`, `other`, `unknown`.
`unknown` means the source did not say. It never matches a threshold automatically.

**`machine_details`** (optional): `manufacturer`, `model`.

**`environment`** (all optional): `altitude_m`, `temperature_c`, `humidity_pct`
(0–100), `indoor` (boolean). It describes the surroundings only.

**`after`** (all optional, counted from the start of the session or event):
`time_s`, `distance_m`, `work_kj`, `work_above_threshold_kj`, and
`threshold_reference` (`{record_id, revision}`, required with
`work_above_threshold_kj`). The field that holds it says what it is for: a threshold
applies after it, a block starts after it, a key effort comes after it.

### 4.2 `approval` (authored, new record type)

| Field | Type | Required | Meaning |
|---|---|---|---|
| `authorship` | authored metadata | yes | Author is a coach or the athlete. `status` is `active` or `cancelled`. |
| `subjects` | list of `{record_id, revision}`, at least one | yes | The exact versions approved. Each is an authored record. |
| `note` | text | no | The approver's comment |

An approval covers only the versions it names. Withdrawing it saves a new revision
with `cancelled`. Approving a whole plan lists the plan and each session. Typical
order: the agent saves `draft`; the app saves the `active` version; the approval
names that version (D293).

### 4.3 `intensity_reference` (authored, new record type)

| Field | Type | Required | Meaning |
|---|---|---|---|
| `authorship` | authored metadata | yes | Evidence lists the tests, workouts, or device values it came from |
| `quantity` | list below | yes | |
| `value`, `unit` | number, unit fixed by `quantity` | yes | |
| `sport`, `machine`, `machine_details` | shared shapes | for power, speed, threshold heart rate, and the three power-model values | |
| `movement` | text | for `one_rep_max` | Same wording as strength sets |
| `effective_date` | date | yes | |
| `basis` | `test`, `model`, `device`, `set` | yes | `test` needs evidence |
| `method` | text, open list | yes | Names the test or model |
| `environment`, `after` | shared shapes | no | A value for given conditions |
| `note` | text | no | |

| `quantity` | Unit |
|---|---|
| `threshold_power` | W |
| `threshold_heart_rate` | bpm |
| `threshold_speed` | m/s |
| `maximum_heart_rate` | bpm |
| `one_rep_max` | kg |
| `work_capacity_above_threshold` | kJ |
| `peak_power` | W |
| `time_to_exhaustion` | s |

The value in effect on a date: among values known at that time, with the same
quantity, sport, machine, and movement, and with no `environment` or `after`, take the
latest `effective_date` on or before the date. A tie is refused. A value with
`environment` or `after` is used only when a plan or app names it (D294).

### 4.4 `event` (authored, new record type)

| Field | Type | Required |
|---|---|---|
| `authorship` | authored metadata | yes |
| `title` | text | yes |
| `completion_status` | `planned`, `completed`, `skipped`, `did_not_finish`, `cancelled` | yes |
| `start_date`, `end_date` | dates | `start_date` yes |
| `start_at` | UTC timestamp | no |
| `priority` | `A`, `B`, `C` | no |
| `event_type` | text | no |
| `segments` | list of `{label, sport, machine, machine_details, distance_m, expected_duration_s}`, at least one | yes |
| `expected_environment` | `environment` | no |
| `key_efforts` | list of `{description, after, expected_duration_s}` | no |
| `description` | text | no |
| `result_record_ids` | list of record IDs (workouts or benchmark results) | no |

Segment labels match the result's segment labels. A sport's details go in its
extension, which may sit on the event (for example `org.athleticstandard/hyrox-race`).
`goal` gains `event_id`; a goal with `event_id` has no `target_date`.
`training_plan` gains `event_id` (D299).

### 4.5 Planned sessions and blocks

`planned_session` gains `sport`, `machine`, and `machine_details`.

A block may hold child blocks, at most two levels deep:

| Field | Type | Meaning |
|---|---|---|
| `blocks` | list of blocks | Children |
| `group_format` | `rounds`, `amrap`, `emom`, `for_time` | How the group runs |
| `round_count` | positive integer | For `rounds`, `emom`, `for_time` |
| `time_cap_s` | seconds | Required for `amrap`, optional for `for_time` |
| `round_interval_s` | seconds | Required for `emom` |

New optional fields on any block: `block_role` (`warm_up`, `work`, `recovery`,
`rest`, `cool_down`), `movement`, `sport`, `machine`, `machine_details`,
`reps_by_round`, `planned_energy_kcal`, `ends_by` (`time`, `distance`, `reps`,
`energy`, `open`), `targets`, and `after`.

A target:

| Field | Type | Meaning |
|---|---|---|
| `quantity` | `power`, `heart_rate`, `speed`, `cadence`, `load`, `effort`, `work_capacity_used` | |
| `low`, `high` | numbers | Same number twice for one value |
| `unit` | the quantity's unit, or `%` | |
| `relative_to` | an `intensity_reference` quantity | For `%` |
| `relative_to_record` | `{record_id, revision}` | Pins one threshold |
| `method` | text | Required for `work_capacity_used` |

A percent target uses the threshold in effect on the session date, as known when the
session started. Resolved numbers are not stored. A fixed load stays in
`planned_weight_kg`; a `load` target is always a percent of `one_rep_max`. A block
with a threshold-relative target needs a sport and machine of its own or from the
session. `ath` works out every method-dependent target. If a target needs a method and
names none, `ath` asks the person writing it (D300).

### 4.6 Workouts

`workout_session` gains `sport`, `machine`, `machine_details`, `environment`,
`original_file`, and `field_basis.machine` (`source`, `athlete`,
`preference_default`, `assumed`).

`original_file`: `sha256`, `format` (`fit`, `gpx`, `tcx`, `apple_health_export`,
`other`), `byte_count`, `file_name`, `entry` (path inside a zip), and `scope`
(`workout` or `account_export`). The fingerprint is of the smallest file that holds
the workout. The file itself is not kept (D153 stands; D307).

Standard summary names for device totals, on the workout and on each lap:
`average_power`, `max_power` (W), `work` (kJ), `average_cadence`, `max_cadence` (rpm
for cycling, steps/min for running, strokes/min for rowing, swimming, and ski erg),
`average_speed`, `max_speed` (m/s) (D304).

New writes refuse `maximum_heart_rate_bpm` and `resting_heart_rate_bpm`. Workouts
already saved stay valid until edited. An edit drops the field and offers its number
as an `intensity_reference` (D301).

### 4.7 Device recordings (measured, new record type)

A recording is one device's recording of one quantity, such as one power meter's
power for one ride. It has its own record ID, source, and revisions. A workout links
to its recordings; a recording can exist before a workout is known. A GPS route is
its own recording, so it can be erased without touching power. Every supported
reading the device supplied is kept with its value, unit, time or interval, and
order. A measured zero, a gap, and a timer stop stay distinct.

Readings are stored in blocks covering fixed clock windows counted from the
recording's own first timestamp. The window length is chosen once per recording so a
normal window holds about 300 readings. A window over the size cap splits; its
neighbours do not change. Empty windows are not stored. A correction saves new
versions of the affected blocks only. Earlier revisions keep the blocks they used.

The record type's name, field names, block encoding, and caps are fixed during the
build and must pass the three release gates in section 14. If a gate fails, readings
move to one small indexed row per reading under the same recording before release
(D305). Existing `measurement_sample` records and the heart-rate and route lists in
older workouts stay readable and writable as their versions specify. New FIT imports
write recordings for heart rate, route, power, cadence, speed, distance, altitude,
and temperature.

### 4.8 `calculation_result` (authored, new record type)

| Field | Type | Required |
|---|---|---|
| `authorship` | authored metadata; evidence lists every record and revision read | yes |
| `calculation` | text (the calculation's name) | yes |
| `method` | text (the operation name, D230) | yes |
| `method_file_sha256` | text | no |
| `parameters` | list of `{name, value}`: every setting the method used | yes, may be empty |
| `period_start`, `period_end` | dates | no |
| `results` | list of `{name, value, unit}` | yes |
| `note` | text | no |

Saved only when asked, after a preview. A saved result does not change when its
inputs change; a stale result is visible through its evidence (D308).

### 4.9 Athlete reports

`report_type` gains `injury` and `illness`. New optional fields: `side` (`left`,
`right`, `both`), `onset` (`sudden`, `gradual`), `onset_date`, `problem_status`
(`new`, `ongoing`, `resolved`), `training_impact` (`full`, `reduced`, `none`, over the
past 7 days), and `first_report_id`. They come only from the athlete's own answers,
including a device app's journal (D310).

### 4.10 Athlete preferences

`athlete_profile` gains `preferences`: `main_sports` (list of `sport`),
`machine_defaults` (list of `{sport, machine, machine_details}`),
`follow_up_questions` (`ask_all`, `ask_required_only`, `ask_none`), and
`communication` (text). An agent saves them only after the athlete confirms (D297).

### 4.11 Benchmark scores

`score_type` gains `power`, `distance`, and `energy`. Definitions gain
`score_duration_s`, required for those three. `Score` gains `power_w`, `distance_m`,
and `energy_kcal`. Higher is better for power, distance, energy, reps, and load; lower
for time. A zero is refused (D249, D304).

### 4.12 Who may write what

A coach may author `coaching_note`, `training_plan`, `planned_session`, `approval`,
`intensity_reference`, and `event` (extends D255). An agent or tool cannot author an
approval.

## 5. Database: migration step 8

`008-version-3-0-0.sql` and its runner:

- Rebuilds `records` once and replaces the record-type CHECK constraint with a lookup
  table, `record_types`, referenced by a foreign key. Later record types are inserted
  as rows (D292).
- Adds typed tables for `approval`, `intensity_reference`, `event`,
  `calculation_result`, and recordings, with their child tables.
- Adds nullable columns where typed tables index new fields (for example
  `goals.event_id`, `training_plans.event_id`).
- Sets the version to 3.0.0 and the SQL step to 8.
- `ath check` verifies the rows of `record_types` against the version's list.

The rebuild is tested on local files and on a libSQL server before release, with the
foreign-key rules the remote backend enforces. `ath migrate` keeps its preview,
verified backup, and single transaction (D124, D211). On a host, a provider restore
point and a complete export come first (D258).

## 6. Calculations

Each method has four parts: the arithmetic in `src/calculate/` under a brand-free
operation name, a skill file, tests including a worked example (D246), and a decision
with its sources (D309).

| Calculation | Notes |
|---|---|
| Best efforts | Best average power or speed over 5 s, 1 min, 5 min, 20 min, 60 min, from recordings, with a declared gap rule (D306) |
| Power zones | Time in each zone from the threshold in effect |
| Heart-rate zones, new operation | Maximum from `intensity_reference`; old operation unchanged (D230) |
| Heart-rate training load, new operation | Maximum from `intensity_reference`, resting from the latest measured resting heart rate on or before the date |
| Work-capacity balance | The published exponential model; needed for `work_capacity_used` targets |
| Thresholds from rides | Research first: which published power-duration models to ship |
| Maximum heart-rate estimate | Research first: age formulas, highest sustained recorded value, field and lab tests, accuracy, labelling (D172 may change) |
| Plan against result | Lines up planned blocks with workout laps |

Installed calculation files that nobody edited are updated (D231). A new guide,
`docs/contributing-a-calculation.md`, explains how to add a method.

## 7. Imports

- The FIT reader reads power, cadence, speed, distance, altitude, temperature, sport
  and sub-sport, session and lap totals, and the zone settings. Running cadence is
  doubled to steps per minute. Gaps and zeros stay distinct.
- Device threshold settings (FIT `zones_target`; Apple cycling threshold power;
  others found by research #52) write a new `intensity_reference` with
  `basis: device`, authored by `ath` as a tool, only when the device's own value
  changes. The newest value in effect wins, whoever set it (D303).
- Workouts get `sport` and `machine` from the source's labels, then the athlete's
  saved defaults, then a question, in that order (D297).
- WHOOP journal: "Feeling sick or unwell?" answered yes becomes `illness`; an injury
  or pain question answered yes becomes `injury`; a "no" stays as today (D310).
- `original_file` is filled as in section 4.6. A FIT fingerprint also catches a
  renamed duplicate.

## 8. Follow-up questions

`ath log` and the tool skill fill in what measured data and preferences show, say how
many questions there are, let the athlete skip any, and preview before saving. A
skipped answer stays empty. With `ask_none`, an agent may assume from context and the
value is labelled `assumed`. Each new record type lists its questions in the tool
skill (D298).

## 9. References

A standard reference has three pieces: `database_id`, `record_id`, `revision`. Inside
a record, references stay `{record_id, revision}`. For free text, the form is
`athleticstandard:<database_id>/<record_id>@<revision>`. A lookup answers `available`,
`changed_since` or `deleted`, `erased`, `not_found`, or `wrong_database`. `ath` gains a
command to look one up (D311).

## 10. One engine: core and WebAssembly

The workspace gains `core/` (`athleticstandard-core`): the record model, checks,
arithmetic, and the exact database changes a save needs, with no file, database, or
network access. `src/` calls it. `wasm/` (`athleticstandard-wasm`) is a thin
WebAssembly wrapper. Its build ships inside the npm package and is not committed. The
existing test examples run against it. Its size is measured against edge platform
limits. iPhone and Android builds come later (#64) (D312).

## 11. `ath` connects to a host

`ath` signs the owner in through the system browser, downloads the complete record,
keeps a local copy in step through the changes endpoint, sends the owner's changes to
the host, and works offline on the local copy (D313, #58).

## 12. Hosts

- Coach permissions on `ath-host`: read workout summaries; read workout details;
  read GPS routes; read injury and illness reports; read training setup (goals,
  events, thresholds, plans, saved calculations); add coach notes; add programming
  (plans, sessions, thresholds, events, approvals of plans). The athlete approves
  the set and can switch any off (D315).
- Any host that says it stores Athletic Standard records lets the owner download the
  complete record in the standard export format at any time. The test kit checks it
  (D314, #60).
- Large writes go to a remote database in pieces, commit once, and stay invisible
  until complete (#62).
- Edge platform databases are not supported in 3.0.0. Guidance for builders who try:
  prefer a store with a real transaction per athlete; a metadata-table version is
  acceptable (D258); every save is all or nothing and fails if someone else saved
  first; use the engine for the rules; pass the test kit (D316, #61).
- `docs/hosting.md` gains: account IDs stay in the app, and the `database_id` is
  stored beside them to recognise the record (D256).

## 13. Versions

- Version 3.0.0 under the clearer rule: patch for fixes only; minor for additions
  that keep all existing data valid (optional fields, record types, list values,
  tables); major when something existing data or programs relied on changes or goes
  away. 3.0.0 is major because the two workout fields are refused (D290).
- 2.x packages and databases upgrade with `ath migrate` and import. Older programs
  refuse a step-8 database by its version.
- The Open Wearables plan follows as 3.1.0 with migration step 9 and keeps D272–D289
  (D317).
- The release notes name migration step 8 and its one-time table rebuild.

## 14. Verification and release gates

Before any commit, the four checks in [AGENTS.md](../../AGENTS.md) pass. Regenerate
every generated file after model, command, protocol, or host API changes.

Release gates (all must pass):

1. **Finding one minute.** An independent client finds one minute among five years of
   invented recordings with stock SQLite, through the documented query, touching only
   the relevant blocks.
2. **Interrupted uploads.** A three-hour eight-channel ride and a 24-hour ride sent to
   a host and interrupted at several points finish exactly once, with nothing partial
   visible.
3. **Complete round trip.** Correct one reading, export, restore into an empty
   database, and match every reading and both versions. Erase a route: coordinates
   and dependent results go, power stays, and an old workout with embedded
   coordinates appears in the erasure preview.
4. **Migration.** 2.1.x fixtures move to step 8 with history unchanged, locally and
   on a libSQL server.
5. **One engine.** The WebAssembly build gives the same results as `ath` on every
   test example.
6. **A synthetic journey.** Threshold and event, an AI-drafted plan with targets
   approved by a coach, a completed ride with recordings, a saved calculation, an
   injury report, a correction, export, and restore, with every reference resolved.

Use invented data only.

## 15. Build order

| Step | Work | Done when |
|---|---|---|
| 1 | This plan, D290–D317, the study, the guide | Approved |
| 2 | Shared shapes, `record_types` lookup table, migration step 8, version 3.0.0, retired workout fields | Gate 4 passes; all existing tests pass |
| 3 | `approval`, `intensity_reference`, `event`, planned-block groups and targets, preferences, injury and illness, benchmark scores, `original_file`, `calculation_result` | Each has model, SQL, writer, export and import, erasure, generated files, and tests |
| 4 | Follow-up questions and `ath log` changes; tool skill questions | The lift and injury examples work as described |
| 5 | Recordings, FIT reader, Apple and WHOOP import changes | Gates 1 and 3 pass |
| 6 | Calculations, including research for thresholds from rides and maximum heart rate | Every worked example runs; research written into the appendix |
| 7 | References and lookup command | All five answers are tested |
| 8 | Core and WebAssembly | Gate 5 passes |
| 9 | `ath` connects to a host; host permissions; large writes in pieces; test kit | Gate 2 passes; the test kit passes against `ath-host` |
| 10 | Guides: hosting, contributing a calculation, upgrading to 3.0.0 | A reader can follow each from a clean checkout |
| 11 | Synthetic journey and release evidence | Gate 6 passes; release notes name step 8 |

## 16. References

- [What goes in the record](../../docs/what-goes-in-the-record.md)
- [Device recordings study](appendix/device-recordings-study.md)
- [2.1.3 plan](../v2.1.3/spec.md) · [Hosting guide](../../docs/hosting.md) ·
  [SQL contract](../../spec/sql/README.md)
- Issues #51–#64
