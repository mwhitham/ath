# v3.0.0 decisions

Decisions continue after D271. D272–D289 stay reserved for the Open Wearables plan,
which follows this release (D317). The plan is [spec.md](spec.md).

## D290. Version 3.0.0, under a clearer version rule

This release is 3.0.0. The version rule in SPEC.md section 13 is replaced:

- **Patch:** fixes only. The format does not change.
- **Minor:** additions only. All existing data stays valid. New optional fields, new
  record types, new values in a list, and new tables are minor.
- **Major:** something existing data or programs relied on changes or goes away:
  removing or refusing a field, renaming, or changing a unit or a meaning.

The old rule named only optional fields, so most releases fell outside it and needed
an exception (D227, D254). The new rule says what each kind of change is, so no
exception is needed. 3.0.0 is major because new writes refuse two workout fields
(D301). Everything else in it is minor.

Rejected alternatives:

- 2.2.0 with a recorded exception. Rejected because it would be the third exception in
  a row.
- Keep the old wording. Rejected because it does not cover record types, list values,
  or tables.

## D291. New data follows the reasoning guide

Every proposal for new data is checked against
[What goes in the record](../../docs/what-goes-in-the-record.md). This decision adopts
the rules the guide marked as proposed:

- Independent tools and file formats count as evidence that an idea's meaning is
  settled (refines D118).
- A new record type is added only when the thing has its own identity and history.
- A new record type or list value is a minor change (D290).
- Accuracy comes before convenience. A value goes where it belongs.
- Ask the athlete for what measured data and preferences cannot show (D298).
- Names: one idea, one name everywhere; different shapes get different names; a plan
  and its result share names when they describe the same pieces; `planned_`,
  `expected_`, and no prefix mean told, forecast, and fact; authored records use
  `title`; every number field ends in its unit; and no brand names in field names,
  value lists, or the methods `ath` ships.
- Method-specific values and targets are allowed when they name their method. Skills
  supply the arithmetic.

The guide turns earlier decisions into one ordered set of questions, so each new
field is reasoned about the same way.

## D292. Record types are rows in a lookup table

Migration step 8 rebuilds `records` once and replaces the CHECK constraint on
`record_type` with a foreign key to a new table, `record_types`. Later releases add a
record type by inserting a row.

SQLite cannot change a CHECK constraint in place, so each new type needed a table
rebuild. A rebuild must switch foreign keys off, which some online databases do not
allow, and without that the old table's removal deletes linked rows. This release
rebuilds `records` anyway to add its new types, so the switch costs little now and
removes the rebuild from later releases.

`ath check` verifies the rows of `record_types` against the version's list, because
the database no longer refuses an unlisted type by itself.

Rejected alternatives:

- Keep the CHECK constraint. Rejected because every new record type would need
  another rebuild.
- Edit the stored schema text in place. Rejected because hosted databases do not allow
  it and it bypasses SQLite's checks.

## D293. A coach or the athlete approves exact versions

A new authored record type, `approval`, lists the exact record versions it approves
(`subjects`). Its author is a coach or the athlete. An agent or tool cannot approve.
A new version of a subject is not approved until approved again. Withdrawing saves a
new revision with status `cancelled`. Erasing a subject erases its approvals (D107).

Coaching skills already require the athlete's approval before saving advice (D228),
but nothing recorded it. Approval needs its own history, because it can be withdrawn
and has a different author from the plan.

Rejected alternatives:

- A field on the plan. Rejected because changing the plan to record approval creates
  the version the approval was meant to cover.
- A coaching note that mentions approval. Rejected because software cannot tell which
  versions it covers.

## D294. Thresholds and other intensity references

A new authored record type, `intensity_reference`, holds one dated value that training
intensity is set against: threshold power, threshold heart rate, threshold speed,
maximum heart rate, one-rep maximum, work capacity above threshold, peak power, or time
to exhaustion. It names its basis (`test`, `model`, `device`, `set`) and its method,
and points at its evidence.

The value in effect on a date is the latest one on or before that date, known at that
time, matching quantity, sport, machine, and movement. A value with `environment` or
`after` is used only when a plan or app names it. A tie is refused.

A threshold is a judgment or an estimate, so it is authored. The test it came from
stays a measured record. Pace is stored as speed. The name covers one-rep maximums and
maximum heart rate, which are not thresholds.

Rejected alternatives:

- A record named `threshold`. Rejected because a one-rep maximum is not a threshold.
- One fixed threshold per athlete. Rejected because values differ by sport, machine,
  and conditions.
- Leave the power-model values to extensions. Rejected because several tools already
  compute them, and naming the method keeps the record neutral.

## D295. Sport, machine, and machine details

Records that need sport context use two fields: `sport` (what the body is doing) and
`machine` (the machine that produced the numbers). `machine` is required wherever
`sport` is present, and includes `none` and `unknown`. Optional `machine_details`
holds manufacturer and model.

Thresholds and results must be compared only when the numbers are produced the same
way: a rowing-machine threshold does not apply on water. Garmin's FIT format already
separates sport and sub-sport. `unknown` keeps an unsaid machine from becoming a guess.

Rejected alternatives:

- One flat list including machines. Rejected because it grows with every combination.
- Sport plus an indoor flag. Rejected because indoors does not mean a machine (an
  indoor track or pool) and a ski erg is not skiing.

## D296. Environment and after

Two shared objects describe conditions. `environment` holds altitude, temperature,
humidity, and indoor or outdoor. `after` holds time, distance, work, and work above
threshold since the start of a session or event, with the threshold it is counted
from. The field that holds `after` says its role: a threshold applies after it, a
block starts after it, a key effort comes after it.

Surroundings and the athlete's state partway through a session are different ideas.
Keeping them apart lets one plain name, `after`, read correctly everywhere. Training
load and body weight are referenced as evidence, not copied.

Rejected alternatives:

- One `conditions` object holding both. Rejected because its field names had to carry
  "already done" on their own and became hard to read.

## D297. Athlete preferences, and how a workout's machine is filled

`athlete_profile` gains `preferences`: main sports, machine defaults per sport, how
many follow-up questions to ask, and how the athlete wants to be spoken to. An agent
saves them only after the athlete confirms.

A workout's machine comes from the source, then the athlete's statement, then the
saved default, then a question or, with `ask_none`, an assumption from context. Only
then is it `unknown`. `field_basis.machine` records which (`source`, `athlete`,
`preference_default`, `assumed`).

Preferences are the athlete's own statements and travel with the record to every app.
They are not the excluded model preferences of SPEC.md section 10.

## D298. Fill in, then ask; never guess silently

For every field, fill in what measured data or saved preferences show. Ask for the
rest. Say how many questions there are, allow skipping, and leave a skipped answer
empty. When the athlete chose not to be asked, an agent may assume from context and
labels the value as assumed. Each new record type lists its follow-up questions in the
tool skill.

A record is only as good as its inputs. A typed "405 lb back squat" saved only as a
note loses the lift. A silent guess looks like a fact.

## D299. Events

A new authored record type, `event`, describes a race or competition: title, dates,
priority, event type, segments with sport and machine, expected environment, key
efforts, and the results afterwards. `completion_status` records what happened.
Goals and training plans gain `event_id`. A goal with an event has no `target_date`.

Several goals can share one event, and an event is rescheduled or cancelled on its
own. Segment labels match the result's segment labels, so plan and result line up.
Sport details stay in the sport's extension, which may sit on the event.

Rejected alternatives:

- Event fields on each goal. Rejected because shared events would be copied.
- `status` inside authorship for the outcome. Rejected because it mixes whether the
  record is in effect with what happened at the race.

## D300. Groups and targets on planned blocks

Planned blocks gain groups (`rounds`, `amrap`, `emom`, `for_time`, at most two levels
deep), roles, movements, sport and machine, per-round reps, calorie amounts, an end
condition, `after`, and targets. A target is a range, fixed or a percent of an
intensity reference. A percent uses the reference in effect on the session date as
known when the session started, unless the target pins one record. A
method-dependent target names its method; `ath` works it out and asks the writer when
the method is missing. A fixed load stays in `planned_weight_kg`.

Coaches expect targets to follow the current threshold. Using the value known at the
session start keeps every past prescription checkable.

Rejected alternatives:

- Store resolved watts. Rejected because they can be worked out again and would go
  stale.
- Pin every target to one threshold record. Rejected because a plan written weeks
  ahead would ignore a new test.

## D301. Two workout fields are retired

New writes refuse `maximum_heart_rate_bpm` and `resting_heart_rate_bpm` on workouts.
Saved workouts stay valid until edited; an edit drops the field and offers its number
as an intensity reference. The athlete's maximum heart rate lives in
`intensity_reference`. Resting heart rate comes from measured readings. This amends
D172. D172 also said FIT files do not include the athlete's maximum heart rate. A FIT
file can include the maximum heart rate setting the device uses for zones
(`zones_target`, `max_heart_rate`), which is a setting, not the workout's peak.

The fields existed only so one-record calculations could reach them (D158). Nothing
filled them, and their names read like the workout's peak, which imports already store
as the `max_heart_rate` summary.

Rejected alternatives:

- Keep them, unused. Rejected because a field whose name reads like the workout's
  peak invites wrong use, and few records hold a value.
- Move old values in the upgrade. Rejected because upgrades do not change athlete
  records (D211).

## D302. A calculation reads every record it needs

A calculation reads every record it needs, not only the one it was run on, and lists
each record and revision in its result. This amends D158.

Accuracy comes before convenience. Putting athlete-level values on each workout so a
calculation could reach them is how D172's fields arose.

## D303. Device threshold settings become intensity references when they change

When an import finds a device's threshold or zone setting, and the device's own value
has changed since its last device reference, `ath` writes a new
`intensity_reference` with `basis: device`, authored by `ath` as a tool. The newest
value in effect wins, whoever set it. Which devices provide which settings is
researched first (#52).

The athlete should not retype values their device already knows. Writing only on
change avoids one record per workout.

## D304. Power, cadence, and speed totals; power, distance, and energy scores

Device totals use standard summary names on workouts and laps: average and maximum
power, work, average and maximum cadence, and average and maximum speed. Cadence uses
rpm, steps per minute, or strokes per minute by sport. Benchmark scores gain power,
distance, and energy, each with a test length in the definition.

## D305. Device recordings keep every reading in bounded blocks

Every supported reading a device supplies is kept. Each device recording of a quantity
is a measured record with its own ID, source, and revisions. A route is its own
recording. Readings are stored in blocks covering fixed clock windows counted from the
recording's first timestamp, sized for about 300 readings, split when over a cap. A
correction saves only the affected blocks. `ath` does the arithmetic locally and gives
an AI the result and the recording it came from, or only the readings it asked for.

The current one-record-per-reading form costs about 1.9 KB per reading, about 62 MB
for a three-hour ride with three streams. The study measured about 508 KB for the same
ride in blocks. The record type's names, encoding, and caps are fixed during the build
and must pass the release gates in spec section 14. If a gate fails, readings move to
one small indexed row per reading before release. The study is
[device-recordings-study.md](appendix/device-recordings-study.md).

Rejected alternatives:

- One record per reading. Rejected for size.
- Keep only the original file. Rejected because it breaks D25 and some sources have no
  file.
- One array per stream. Rejected because a correction copies the whole stream and a
  long recording can exceed hosted row limits.

## D306. Best efforts are a calculation

Best efforts are worked out from recordings when asked, and saved only as a
calculation result. They are not fields on the workout.

The readings are the one source. A stored copy could go stale.

## D307. A workout records its original file's fingerprint

Workouts gain `original_file`: the SHA-256, format, size, name, path inside a zip, and
whether the file holds this workout or a whole account export. The fingerprint is of
the smallest file that holds the workout. The file itself is not kept; D153 stands
(#54).

It proves which file a workout came from and catches a renamed duplicate file.

## D308. Saved calculation results

A new authored record type, `calculation_result`, saves one result: the calculation,
the method, the calculation file's fingerprint, every setting used, the period, the
results, and every record read. It is saved only when asked. It does not change when
inputs change.

Results disappear today when the command ends. Outside tools save their own methods
in the same shape, so no method is built into the record.

## D309. Methods ship as code, skill, tests, and a decision

Each calculation method has its arithmetic in `src/calculate/` under a brand-free
operation name, a skill file, tests including a worked example (D246), and a decision
with its sources. This release ships best efforts, power zones, new heart-rate zone
and load operations, work-capacity balance (the published exponential model),
thresholds from rides, a maximum heart-rate estimate, and plan against result.
Thresholds from rides and the maximum heart-rate estimate need research first. A new
guide explains how to contribute a method.

Apps do not carry their own copies of formulas; `ath` does the arithmetic (D312).

## D310. Injury and illness reports

`report_type` gains `injury` and `illness`, with side, onset, onset date, problem
status, training impact over the past 7 days, and a link to the first report of the
same problem. These reports come only from the athlete's own answers, including a
device app's journal. A WHOOP "yes" to feeling sick becomes `illness`; a "no" stays as
today. Coaches may read them when granted (D315).

An injury or illness changes training and is information a coach needs. Soreness is
expected after training and stays its own type. Nothing here is a diagnosis (D228).

## D311. A standard reference to a record

A reference from outside a record has three pieces: `database_id`, `record_id`, and
`revision`. Its text form is `athleticstandard:<database_id>/<record_id>@<revision>`.
A lookup answers available, changed since, deleted, erased, not found, or wrong
database. `ath` gains a lookup command.

Nothing enforces a link across databases, so the lookup answers matter most. A
registered URN namespace is unnecessary for this.

## D312. One core, with a WebAssembly build

A new workspace package, `core/`, holds the model, checks, arithmetic, and the exact
database changes a save needs, with no file, database, or network access. A thin
`wasm/` package builds it as WebAssembly for the npm package. iPhone and Android
builds follow later (#64).

Edge platforms and browsers cannot run the `ath` program. Teams that share one Rust
core across platforms use this layout, and moving native-only work out of a
WebAssembly build keeps it small enough for edge platforms.

Rejected alternatives:

- Edge apps go through `ath-host` only. Rejected because a record check would need a
  server round trip.
- Apps build their own checks from JSON Schema and Zod. Rejected because they miss
  rules and all arithmetic.

## D313. `ath` connects to a record on a host

`ath` gains a way to sign the owner in to a host, download the complete record, keep a
local copy in step, and send the owner's changes. This partly supersedes D254, which
kept all network code out of the CLI. The host itself stays a separate program.

An athlete must be able to use their record in `ath` whoever hosts it.

## D314. The owner can always download the complete record

Any host that says it stores Athletic Standard records must let the owner download the
complete record, in the standard export format, at any time. The host test kit checks
it.

This keeps the promise that the record is the athlete's, for hosts the project does
not build.

## D315. Coach permissions on `ath-host`

A coach can be granted: read workout summaries, read workout details, read GPS routes,
read injury and illness reports, read training setup (goals, events, thresholds,
plans, saved calculations), add coach notes, and add programming (plans, sessions,
thresholds, events, and approvals of plans). The athlete approves the set and can
switch any off. This extends D262.

Coaches need detailed data and injury information to coach safely. Routes stay
separate because location is sensitive.

## D316. Edge platform databases are not supported yet

Storing records in edge platform databases such as Cloudflare D1 or Durable Objects is
not supported in 3.0.0. A builder who tries should use a store with a real transaction
per athlete, keep the version in the metadata table (D258), make every save all or
nothing with the revision check inside it, use the engine (D312), and pass the test
kit (D314). A study follows (#61).

## D317. 3.0.0 ships before the Open Wearables plan

This release uses migration step 8 and D290 onward. The Open Wearables plan follows as
3.1.0 with migration step 9 and keeps D272–D289, so neither plan renumbers its
decisions.

## D318. A value from the athlete's own recordings has basis `recorded`

`intensity_reference.basis` gains a fifth value, `recorded`: a value taken from the
athlete's own ordinary recordings, such as the highest heart rate held for 5 seconds
in the past year. This amends D294. The maintainer approved it on 2026-11-28.

A recorded peak is neither a planned test nor a formula. Calling it a test makes an
ordinary run look like a formal maximal test. A recorded maximum is usually below the
true maximum, and the label tells a reader that. The study is
[maximum-heart-rate-study.md](appendix/maximum-heart-rate-study.md).

Rejected alternatives:

- `test` with the workout as evidence. Rejected because it calls an ordinary session
  a test.
- `model`. Rejected because no formula produced the value.

## D319. Aerobic thresholds and the distance capacity above critical speed

`intensity_reference.quantity` gains four values. This amends D294.

| `quantity` | Unit |
|---|---|
| `aerobic_threshold_heart_rate` | bpm |
| `aerobic_threshold_power` | W |
| `aerobic_threshold_speed` | m/s |
| `distance_capacity_above_threshold` | m |

The three aerobic quantities need `sport` and `machine`, as the threshold quantities
do. The aerobic threshold is the lower of the two thresholds that lab tests and some
devices report; `threshold_power`, `threshold_heart_rate`, and `threshold_speed` stay
the upper one. `distance_capacity_above_threshold` is the distance a runner, rower, or
swimmer can cover above critical speed, the counterpart of
`work_capacity_above_threshold` for speed. It needs `sport` and `machine`.

Coaches set easy-training zones from the aerobic threshold, and devices such as Polar
already export one. Adding the quantities now avoids keeping those values in source
fields and moving them later. The maintainer approved it on 2026-11-28.

Rejected alternatives:

- Keep the aerobic threshold in source fields and add a quantity later. Rejected
  because the value has a settled meaning now and the move would be easy to forget.
- Keep the distance capacity in the calculation result only. Rejected for the same
  reason; the calculation that produces it ships in this version.

## D320. A labelled estimate of maximum heart rate

`ath` ships two ways to estimate maximum heart rate. This amends D172, narrowly.

- `highest_heart_rate_held_5_s`: the highest heart rate held for 5 seconds in the
  athlete's heart-rate recordings of the past 365 days, with spikes and readings that
  match the running step rate left out and listed. It is saved with `basis: recorded`
  and is a lower bound.
- `age_formula_208_minus_0_7_age`: 208 − 0.7 × age, for ages 18 to 80. It runs only
  when the athlete asks for it or agrees to it. It is saved with `basis: model`, and
  every answer that uses it says it may be about 10 bpm off.

Neither is saved without the athlete's yes, even with `ask_none` (D298). The zone and
load calculations never fall back to a formula on their own. When no maximum is in
effect they report it missing. When the workout's sport has no maximum of its own,
they may use the maximum with no sport and say which one they used.

D172 refused every age estimate. Its real rule is "never guess silently", and a
labelled estimate the athlete asked for keeps that rule. The other published formulas
and the tests get method names only, so values from outside tools are labelled the
same way. The study is [maximum-heart-rate-study.md](appendix/maximum-heart-rate-study.md).

Rejected alternatives:

- Also ship 220 − age. Rejected because it has no research basis and one formula is
  easier to explain.
- Keep D172 unchanged. Rejected because it leaves an athlete who wants a starting
  value with nothing labelled.
- Use the single highest reading. Rejected because one bad reading becomes the
  maximum.

## D321. A device's maximum heart rate setting does not replace a stronger value

When an import finds a device's maximum heart rate setting, `ath` writes it as an
`intensity_reference` with `basis: device` only if no maximum with basis `test`,
`recorded`, or `set` is in effect for that sport and machine. Otherwise it reports the
difference and writes nothing. This amends D303 for maximum heart rate only; the other
device settings follow D303.

Devices often start the setting from 220 − age. Under D303 alone, a factory default
could replace a lab test as the value in effect.

## D322. Threshold methods shipped in 3.0.0

`ath` ships every threshold method with published evidence, each under its own
operation name (D230, D309). The arithmetic is in
[thresholds-from-rides-study.md](appendix/thresholds-from-rides-study.md) and
[threshold-methods-supplement.md](appendix/threshold-methods-supplement.md). This
extends D309.

- Results are shown first. A result is saved as an intensity reference only when a
  person asks. If nobody confirmed that the efforts were maximal, the saved record
  says so in its note.
- Calculations do not write `peak_power` from the critical power fits. A recorded
  best short effort may be saved as `peak_power` with `basis: recorded` where the
  supplement specifies it.
- `distance_capacity_above_threshold` is written by the critical speed methods
  (D319).
- The skills are `critical-power`, which holds the power methods and the fixed
  fraction rules, and `critical-speed`, which holds the speed methods.

The maintainer asked for every method that exists with evidence, not only the three
the first study recommended.

## D323. How file imports map device settings, labels, and readings

These rules come from the device settings study for issue #52
([device-settings-study.md](appendix/device-settings-study.md)). The maintainer
approved them on 2026-11-28.

1. A FIT file can hold a threshold setting in its zone settings, in the session's
   zone record, and on the session. The session's zone record wins, because it is what
   the device used for that workout.
2. A threshold from a FIT file's zone settings gets the sport and machine of the
   workout in the same file.
3. A smart trainer with the athlete's own bike is `stationary_bike`.
4. A device's resting heart rate setting is kept in the workout's `supplied_fields`.
   It is a setting, not a measurement (D301).
5. HIIT, cross training, and similar labels become `functional_fitness`.
6. A device's own temperature sensor writes a temperature recording and summaries
   only. Weather values fill `environment`.
7. A session's average altitude stays a summary. It does not fill
   `environment.altitude_m`.
8. `environment.indoor` is set only from an explicit indoor flag, never from a
   machine label.
9. A FIT developer field is read only when it declares the standard field it stands
   for. Other developer fields are listed as left out.
10. Strava power totals are written only when the original file has power readings.
11. Polar's anaerobic threshold becomes `threshold_heart_rate` and its aerobic
    threshold becomes `aerobic_threshold_heart_rate` (D319).
12. A device's own fitness test result has `basis: test` with the test workout as
    evidence when that workout is in the record, and `basis: device` otherwise.
13. Speed and distance from a virtual-riding app are kept as recordings marked as
    computed by the app. Its position in a virtual world is left out.
14. Rowing-machine watts that the monitor computes from pace are kept as a power
    recording marked as computed.
15. A ski erg is `sport: cross_country_skiing` with `machine: ski_erg` (D295).

## D324. The host API description is kept with each release

The host API stays at version 1 in 3.0.0, because every 3.0.0 change to it adds
something and removes nothing. Its description is generated into
`schema/<version>/host-api.json` beside that version's record schemas, and a released
copy never changes. `schema/host-api/1/openapi.json` stays as released with 2.1.3.

The description links to the record schemas of its version, so it changes with every
release. Keeping one copy per release lets a builder read the exact API of the version
they run. The maintainer approved it on 2026-11-28.

Rejected alternatives:

- API version 2 for 3.0.0. Rejected because nothing an existing app uses changes.

## D325. Phones get the library through UniFFI, in version 3.0.0

An iPhone app and an Android app call the Rust library through bindings that UniFFI
generates. The Swift package and the Android library hold no second implementation of
the record rules, checks, or calculations. Swift and Kotlin code adds only what each
platform owns: file pickers and file access, browser sign-in, and secure token storage.
This is [issue 64](https://github.com/mwhitham/ath/issues/64). The approved plan is
[mobile-library-plan.md](appendix/mobile-library-plan.md).

This is the iPhone and Android build that D312 left for later. The packages report
library version 3.0.0 and ship with the 3.0.0 release, under the single version rule
(D152). They add no record field and no database migration.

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

## D329. Values cross the boundary as JSON text, and failures are typed

Record bodies, results, and receipts cross between Rust and Swift or Kotlin as UTF-8
JSON bytes, read and written by the library's own JSON code. Options, validation
issues, and failure kinds are generated types. One failure type,
`AthleticStandardError`, has a case for each desktop error code (`invalid`,
`not_found`, `stale`, `refused`, `migration_required`, `database`, `io`, and `error`)
and three cases of its own: `malformed_json`, `unknown_shape`, and `closed`. A
validation issue keeps its path as a list of segments, each either a field name or a
list position, with the desktop code and message.

Rejected alternatives:

- Generate a Swift and a Kotlin type for every record shape. Rejected because record
  extensions and the exact text of numbers would not survive the round trip, and the
  published shapes would have a third definition to keep in step.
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
AppAuth libraries, as `ath` does for its own host connection (D313). The flow needs three requests: discovery, the code exchange, and the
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

- **Swift.** The release builds the XCFramework, zips it, and records its SHA-256
  checksum. A separate Swift package repository holds a `Package.swift` that names the
  release asset by address and checksum, with the generated Swift sources. Its version
  tag points at the commit that names the tested checksum. The proposed repository is
  `mwhitham/athleticstandard-swift`. The maintainer creates it.
- **Android.** The release builds an Android archive with the generated Kotlin, both
  native libraries, a POM that declares the pinned JNA runtime, and sources and
  documentation jars. It is published to Maven Central as
  `ai.athleticstandard:athleticstandard`. The `ai.athleticstandard` namespace must be
  verified by the maintainer, through the `athleticstandard.ai` domain that already
  names the published schemas, before the coordinate is promised.
- A branch run builds both packages, installs them from a temporary Swift package
  repository and a local Maven repository, and tests them, without publisher
  credentials. The release job requires those tests. It uploads the tested archive,
  publishes the checked Maven bundle, tags the tested Swift manifest, and then installs
  from both public locations.
- A retry reuses the staged files. It skips an artifact already published with the same
  bytes and stops on a published version with different bytes. A missing registry
  credential blocks only publication. Publication stays with the maintainer.

Rejected alternatives:

- Commit the XCFramework to this repository. Rejected because Swift Package Manager
  fetches the whole repository, and binary files would stay in its history.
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
