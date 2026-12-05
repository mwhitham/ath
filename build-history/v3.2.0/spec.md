# Athletic Standard 3.2.0 — access permissions, routes as recordings, and direct provider connections

Status: **being built; not released.** The decisions are D337–D362 in
[decisions.md](decisions.md). Progress is in [progress.md](progress.md).

Version 3.2.0 does three things:

- It replaces the seven coach permissions with data categories. Every recipient,
  whether a coach, an app, or a service, sees only the categories the athlete chose,
  through one filter in the core ([issue 76](https://github.com/mwhitham/ath/issues/76)).
- It keeps every GPS route as a `position` recording
  ([issue 69](https://github.com/mwhitham/ath/issues/69)).
- It lets `ath` read each provider's own API with the athlete's own credentials
  ([issue 79](https://github.com/mwhitham/ath/issues/79), with
  [53](https://github.com/mwhitham/ath/issues/53),
  [73](https://github.com/mwhitham/ath/issues/73), and
  [26](https://github.com/mwhitham/ath/issues/26)).

Local use does not change and needs no account (D75). The record stays "not an app,
not a coach, not medical advice": the record holds facts, and the athlete decides who
sees them.

## 1. The result

| Person | What they can do | What success looks like |
|---|---|---|
| Athlete | Share workouts with a coach and keep sleep, heart data, notes, and medical data private. Give an app only what it asks for. Pull Garmin, Polar, WHOOP, Withings, Ultrahuman, or Google Health data with their own developer app or key. | Nothing outside the chosen categories reaches anyone, in any form. Every pull keeps each value's provider meaning. |
| Coach | Read the categories the athlete granted. Add notes and programming. Change or withdraw their own records. | Sees no trace of a category they were not given. Every version of their own records is kept. |
| App developer | Ask for the categories the app needs when it first connects. | The athlete approves or trims the list. A "main app" gets the whole record. |
| Sync service builder | Sign in to a host as a service and add measured data in the categories its providers supply. | It reads only when data last arrived, never the data itself. |
| Host operator | Run the same host with finer permissions, guardians, an access log, and a yearly review. | Existing grants keep the same reach after the upgrade. |
| AI agent | Read a route as a recording, block by block, like any other reading. | One route shape everywhere. |

## 2. Scope

In 3.2.0:

- Data categories, sharing levels, and one filter in `core/src/access/` (section 4).
- The host's new grant shape, app approvals, service sign-in, data windows, end dates,
  the yearly review, the access log, guardians, private sharing, and coach changes to
  their own records (section 4).
- Routes as position recordings, and migration step 10 (section 5).
- The `connect/` crate, provider readers, `ath connect`, `ath disconnect`, `ath pull`,
  and `ath sync` (section 6).
- Garmin's Personal API in full, with FIT downloads; Polar routes; new data kinds in
  live connections; the Oura export fix (section 6).
- Generated pages: `docs/data-categories.md` and `docs/sync.md`.
- A notice file that credits Open Wearables (MIT) for adapted tables and rules.
- Version 3.2.0 (section 7).

Not in 3.2.0. These are the next set and have their own issues:

- The always-on sync service, `ath-sync`
  ([issue 80](https://github.com/mwhitham/ath/issues/80)). 3.2.0 builds the host side
  it needs: service sign-in, the add-measured-data permission, and `data_freshness`.
- Phone fetching, Apple Health and Health Connect connections, and phone ↔ host sync
  ([issue 81](https://github.com/mwhitham/ath/issues/81)).
- Release builds of every program and container images
  ([issue 82](https://github.com/mwhitham/ath/issues/82)).

## 3. Rules this plan follows

- [What goes in the record](../../docs/what-goes-in-the-record.md) (D291).
- Accuracy comes before convenience. A value goes where it belongs.
- The two-tier wall holds. Measured records need a source; athlete reports cannot
  claim one.
- When in doubt, data is not shared. Anything `ath` cannot name is never shared.
- Real health data never enters the repository. Tests use invented data only.

## 4. Access permissions (#76)

This replaces D315's seven permissions (D339). The rules are in D339–D348.

### 4.1 What a permission says

Every permission answers five questions:

| Question | Answer |
|---|---|
| Who | One named person, an app, or a service. There are no teams. A new coach's permissions can start as a copy of another coach's, and the athlete confirms them. |
| What | A data category (section 4.3). |
| How much detail | `status`: only whether data exists and when it last arrived. `summary`: one value per day or per session. `detail`: every reading. Each level includes the ones before it. |
| What they may do | `read`, `add`, `change`, or `delete`. |
| When | A data window and an end date (section 4.6). |

The owner always sees the whole record.

### 4.2 Sharing levels

Each category has a default level for coaches, separately for summary and detail.

| Level | Meaning |
|---|---|
| Allowed | On by default when sharing with a coach. The athlete can switch it off. |
| Optional | Off by default, shown in the main list. |
| Restricted | Off by default. Listed separately, with one line on what it reveals, and a confirm step. |
| Private | Off. Not in sharing lists. Shared only deliberately: one category, one named person, with an end date. Never offered to apps or services. |
| Never shared | `account_identity`. No permission can include it. |
| Unclassified | Anything `ath` cannot name yet. Never shared until a release classifies it. |

### 4.3 Categories

Default levels are written summary / detail. "—" means the category has no such level.
A category whose records have no readings shows the same records at summary and
detail.

| Group | Category | Covers | Default |
|---|---|---|---|
| Training | `completed_workouts` | Workouts without route or free text; laps, sets, sport, machine, device totals; benchmark definitions and results. | Allowed / — |
| | `workout_streams` | Every reading during a workout: its device recordings other than position, and its heart-rate samples. | — / Allowed |
| | `planned_workouts` | Training plans, planned sessions, and approvals. | Allowed / Allowed |
| | `goals_and_events` | Goals and events. | Allowed / Allowed |
| | `training_performance` | Intensity references (thresholds, maximum heart rate, one-rep maxes), VO2max, best efforts, predictions and their grades. | Allowed / Allowed |
| | `training_load` | Load and strain scores, saved training reviews. | Allowed / Allowed |
| | `session_feedback` | Effort, soreness, energy, and sleep-quality ratings. | Allowed / — |
| Recovery and daily life | `daily_recovery` | Recovery, readiness, stress, and Body Battery scores; nightly SpO2 and breathing averages. | Allowed / Restricted |
| | `daily_sleep` | Sleep sessions, their stages and totals, sleep scores. | Allowed / — |
| | `sleep_timeline` | Sleep stage by stage, minute by minute. | — / Restricted |
| | `daily_heart` | Resting heart rate, daily HRV (RMSSD and SDNN kept apart), heart-rate recovery, walking heart rate. | Allowed / — |
| | `continuous_heart` | All-day heart rate and beat intervals outside workouts. | — / Restricted |
| | `daily_activity` | Steps, active minutes, energy, floors, distance, daylight. | Allowed / Restricted |
| | `temperature` | Skin, wrist, and body temperature and their deviations, and score parts that come only from temperature. It can reveal cycle phase, pregnancy, and illness. | Restricted / Restricted |
| Body and nutrition | `body_size` | Height and body weight. | Optional / — |
| | `body_composition` | Body fat, lean mass, and similar. | Optional / — |
| | `nutrition` | What the athlete ate or drank, and readings of it. | Optional / Optional |
| Health | `injury_illness` | Injury and illness reports. | Optional / Optional |
| | `mood_and_stress_reports` | Mood and stress the athlete reported. | Optional / — |
| | `blood_pressure` | Blood pressure. | Restricted / Restricted |
| | `glucose_metabolic` | Blood glucose and similar. | Restricted / Restricted |
| | `cardiac_medical` | ECG, AFib, rhythm and blood-pressure alerts, vascular age. | Private |
| | `respiratory_medical` | Lung function, sleep apnea index, snoring. | Private |
| | `symptoms` | Symptoms. | Private |
| | `mental_health` | State of mind, PHQ-9, GAD-7, mindfulness. | Private |
| | `medications` | Medications, immunizations, inhalers, insulin. | Private |
| | `clinical_records` | Conditions, allergies, procedures, lab and urine tests, blood type, vision and hearing tests. | Private |
| | `mobility_and_falls` | Walking steadiness, speed, step length and asymmetry, falls. | Private |
| | `hearing_exposure` | Sound exposure. | Private |
| Reproductive and sexual health, and substances | `menstrual_cycle`, `pregnancy_and_menopause`, `sexual_activity`, `substance_use` | | Private |
| Location, personal, and system | `location` | Routes, position recordings, and time zone names. | Restricted / Restricted |
| | `environment_exposure` | Altitude and temperature readings that belong to no workout. A workout's own surroundings belong to the workout. | Optional / Restricted |
| | `profile_basics` | Name, birth year, sex, units, and sport preferences. | Optional / — |
| | `personal_notes` | All free text: workout names and descriptions, notes, tags, comments, and journal answers. | Private |
| | `attachments_and_files` | Attachments and original file fingerprints. | Restricted / Restricted |
| | `devices_and_connections` | Sources and devices. | Optional / — |
| | `data_freshness` | When each category last arrived and whether a connection needs attention. No device names. | Allowed (status) |
| | `account_identity` | Emails, provider account IDs, serial numbers, other people's names. | Never shared |
| | `raw_sensor_data` | Raw sensor readings beyond the recorded quantities. | Private |
| | `coaching_notes` | Coaching notes. A coach always sees their own. Other coaches' notes are Optional. | Optional / — |

### 4.4 Classification rules

1. **One filter, used everywhere data leaves the record.** Host reads for coaches,
   apps, and services; shared copies made by `ath export --share`; and the protocol's
   `access.filter` operation all call the same core function (D340).
2. **Classified by record type, field, and name**, not by record type alone. A
   workout's `route` is `location`; its `name` is `personal_notes`; its heart-rate
   samples are `workout_streams`. A provider summary or score is classified by its
   name. A supplied field or extension is classified by its key.
3. **Unknown means unclassified.** An unmapped `supplied_fields` key, a new summary or
   score name, an extension key, or a new list value is never shared.
4. **A test fails** when a closed list value or a model field has no class. Importers
   and mapping files declare the category of every name they create (D360).
5. **Derived records take the most sensitive category of their inputs.** Saved
   calculations, predictions and their grades, reviews, approvals, and intensity
   references with evidence are shown only to a recipient who may see every input
   (D341).
6. **Free text is `personal_notes`** unless a field is named as an exception. A record
   whose only content is free text is personal notes as a whole. WHOOP journal answers
   are such records (D342).
7. **No trace.** A link to a record the recipient cannot see is removed: evidence,
   subjects, workout links, and attachment links. A measured record's `source_id`
   stays, because a random ID alone says nothing. A part the recipient cannot see is
   left out, so a filtered record can lack a field the full record requires.
8. **The classification is generated** into
   [`docs/data-categories.md`](../../docs/data-categories.md), and
   `cargo test --test generated` fails when it is behind.

### 4.5 Recipients and operations

**Coaches** (D347):

- read per their permissions;
- add coaching notes, plans, sessions, approvals, events, and intensity references when
  granted `add` on the category;
- change or withdraw only what they wrote, freely, with every version kept and the
  athlete told through the owner's notices;
- never touch measured data or athlete reports (D255).

**Apps** (D343):

- list the categories they want when they first connect, and the athlete approves or
  trims the list from a main app;
- full access only for an app the athlete marks as "my main app";
- private data is never offered.

**Services** (D344):

- sign in as themselves, through a client the host names as a service;
- add measured data only in the categories the athlete granted for the providers the
  service fetches;
- change or delete only records they added, when the provider sends a newer version
  or a deletion;
- read only `data_freshness`.

### 4.6 Time

- **Data window.** By default the last 90 days before the grant, plus everything new.
  The athlete can change it per recipient and per category: a start date, all
  history, or an end date (D345).
- **End date.** None by default. Private sharing always has one.
- **Yearly review.** Once a year after a grant starts or was last reviewed, the host
  marks the record's review as due. An app shows who can see what, with one action to
  remove anyone.
- Every change takes effect on the next request (D262).

### 4.7 Access log

The host records who read what, grouped by recipient, category, and day. The owner
reads it through `GET /v1/athletes/{id}/access-log`. Apps and services appear the same
way as coaches (D345).

### 4.8 Guardians

- A record can name a guardian who approves or removes coaches, apps, and services for
  an athlete under the host's age of control (D346). Until then, those changes come
  from the guardian.
- On the day the athlete reaches that age, control passes to the athlete, who is shown
  everything the guardian set up.
- `docs/hosting.md` says that operators must follow local law on children's data.

### 4.9 Moving existing grants

| Today | Becomes |
|---|---|
| `read_workout_summaries` | `completed_workouts` summary |
| `read_workout_details` | `completed_workouts` + `workout_streams` detail, limited to workout recordings |
| `read_gps_routes` | `location` detail, workout routes only |
| `read_injury_illness_reports` | `injury_illness` |
| `read_training_setup` | `planned_workouts` + `goals_and_events` + `training_performance` |
| `add_coach_notes` | add `coaching_notes` |
| `add_programming` | add `planned_workouts`, `goals_and_events`, `training_performance` |

Existing grants convert automatically with the same reach, an all-history data window,
and no end date. Free text, which leaks through workout details today, needs
`personal_notes`. The old permission names stay accepted by the host API and are
converted the same way (D348).

### 4.10 Where it goes

- **`core/src/access/`** (new): the category list, the classification table, the
  permission types, the filter, the derived-data rule, and the write check. No file,
  database, or network access (D312), so the host, `ath`, and the phone library use
  the same code.
- **`host/src/directory.rs`**: the new grant shape; app permissions and "main app";
  service grants; the access log; guardians; notices; review dates; and a directory
  migration that converts existing grants.
- **`host/src/api.rs`**: every recipient read and write goes through the core filter
  and the operation check. The seven coach routes keep their paths and are served by
  the filter (D348).
- **`host/src/auth.rs`**: accept a token that belongs to a service as well as a person.
- **`host/src/shapes.rs` and `host/src/operations.rs`**: the new shapes and operations.
  The API description is regenerated into `schema/3.2.0/host-api.json` (D324, D348).
- **`src/`**: `ath export --share <access file>` writes a shared copy through the same
  filter, and the protocol gains `access.categories`, `access.classify`, and
  `access.filter`.
- **`src/import/` and `mappings/`**: importers and mapping files name a category for
  every name they create (D360).
- **Docs**: the generated `docs/data-categories.md`, and updates to `SPEC.md` section 9
  and `docs/hosting.md`.

### 4.11 The seven gaps

Each fix has a test that failed before it.

| Gap found on 3.0.0 | Fix |
|---|---|
| 1. `read_workout_details` returns any device recording's readings. | A recording is classified by its quantity and its workout link. A converted `read_workout_details` grant reads only recordings that belong to a workout. |
| 2. Location inside `supplied_fields`, `extensions`, and free text is not removed without `read_gps_routes`. | Supplied fields and extensions are classified by key; unknown keys are unclassified. Free text is `personal_notes`. |
| 3. Workout details return every `supplied_fields` and `extensions` value. | The same key classification. |
| 4. Saved calculations under `read_training_setup` can carry results from HRV or sleep data. | The derived rule: a saved calculation needs every input's category. |
| 5. WHOOP journal answers are stored as free text, including sensitive questions. | A record that is only free text is `personal_notes` as a whole. |
| 6. A grant has no data window and no end date. | Data windows and end dates. |
| 7. `SPEC.md` section 9 and `docs/hosting.md` describe coach access differently from the code. | Both describe the categories, and a test compares the documented coach routes with the operation table. |

## 5. Routes as position recordings (#69)

The rules are D349–D351.

- Every GPS route is a `position` recording linked to its workout. This replaces D38's
  rule against storing coordinates and the storage part of D175.
- The Apple, Garmin (GPX and activity JSON), and Strava GPX readers write position
  recordings instead of `workout_session.route`. When a route file has altitude,
  speed, or distance, each becomes its own recording. FIT already does this (D305).
- A route recording keeps each point's original instant. Its input start timestamp
  keeps the UTC offset the source wrote. Where the offset changes inside one route,
  the route is split into one recording per offset.
- Splits and elevation gain (D38) are worked out from the position and altitude
  readings by one function in the core, for every reader.
- `workout_session.route` stays in the format, so every older file, package, and
  database stays valid (D350). `ath` never writes it. A write that carries it is saved
  as sent and then moved, in the same write, exactly as migration step 10 moves stored
  routes.
- Migration step 10 moves stored `route` points into recordings with the same points,
  times, and offsets, and saves a new workout revision without `route`. Earlier
  revisions keep their points as history. Importing an older package moves them the
  same way.
- The `location` category covers every route, inline or recorded.
- `SPEC.md` and the format reference describe one route shape.

## 6. Provider connections (#79, #53, #73, #26)

The rules are D352–D359 and D361–D362.

### 6.1 Who syncs and who does not

One provider table in Rust holds each provider's row. It generates both
[`docs/sync.md`](../../docs/sync.md) and `ath connect list` (D353).

| Provider | Syncs automatically | How | What you need | If not, why, and who decided |
|---|---|---|---|---|
| Garmin | Yes | Personal API key | Your own Garmin Personal API key | — |
| Polar | Yes | AccessLink (OAuth 2) | Your own Polar developer app | — |
| WHOOP | Yes | API v2 (OAuth 2) | Your own WHOOP developer app | — |
| Withings | Yes | Public API (OAuth 2) | Your own Withings developer app | — |
| Ultrahuman | Yes | Partner API (OAuth 2) | Your own Ultrahuman developer app | — |
| Google Health | Yes | Google Health API (OAuth 2) | Your own Google Cloud project with the Google Health API | — |
| Strava | No: file import | `ath import` of the bulk export | The export from Strava's settings | The provider's terms |
| Oura | No: file import | `ath import` of the membership export | The export from Oura's membership hub | The provider's terms |
| Suunto | No: file import | `ath import` of FIT files | FIT files from the Suunto app | The provider gives no access to individuals |
| Coros | No: file import | `ath import` of FIT files | FIT files from the Coros app | The provider gives no access to individuals |
| Apple Health | No: file import | `ath import` of the Health export | The export from the Health app | The provider has no cloud API |
| Health Connect | No | — | — | The provider has no cloud API |
| Samsung Health | No | — | — | The provider has no cloud API |
| Open Wearables files | No: file import | `ath import --mapping open-wearables` | Files from an Open Wearables server you run | It is a server the athlete runs, not a provider; this project replaced its pull with direct connections (D338) |

### 6.2 The `connect/` crate

A new workspace crate, `athleticstandard-connect`. It holds no file or database code,
so `ath`, the phone library, and the sync service can share it (D357).

- **Provider table**: base address, sign-in kind, scopes, data read, window sizes,
  history limits, rate budget, and the sync table row.
- **Sign-in**: Garmin's key exchange (moved from `src/runtime/garmin_pull.rs`); OAuth 2
  with the athlete's own client ID and secret; a redirect to `http://127.0.0.1:<fixed
  port>` where the provider allows a local address, otherwise the athlete pastes back
  the address the browser lands on (Withings); PKCE where the provider supports it.
- **Token rules**: refresh 5 minutes before expiry; keep the old refresh token when the
  provider returns none; save a rotated refresh token before anything else; on a 401
  from a data call, refresh once and retry once; a 400 or 401 on refresh, or a full day
  of only 401 or 403, means "reconnect needed"; one lock around refresh.
- **HTTP**: size and time limits from `src/input_policy.rs`; no redirects; HTTPS only,
  except to this computer; errors are fixed sentences that never contain a key;
  credential-shaped values in responses are withheld; FIT files only from the
  provider's own hosts.
- **Rate limits**: each provider is paced to its budget and `Retry-After` is honoured.
  Otherwise a 429, or Withings status 601, waits 15, 30, then 60 seconds. After that
  the provider stops for this run and other providers carry on.
- **Windows**: Polar 28 days; Garmin daily summaries 31 days, HRV 28 days, activities
  14 days at 50 per page. A window that fails with a server error is split, down to one
  day.
- **History**: the first pull reads 90 days, capped by the provider's own limit (Polar
  allows 30 days of workouts and 28 days of sleep). Each later pull starts from the
  newest stored record of that source and data type, minus a look-back of 3 days. No
  position is stored. The match keys make a rerun safe (D97, D181, D182).

### 6.3 Readers

`src/import/<provider>_api.rs` for Garmin, Polar, WHOOP, Withings, Ultrahuman, and
Google Health (D358).

- Each reader is a `RouteReader` over in-memory pages. Each page is one preview and one
  apply.
- Records use `SourceType::Connector` and `ReceivedAtBasis::ConnectorReceivedTime`, and
  name the writer, route, and device (D45, D52, D183).
- Match keys use the provider's own ID first. Polar sleep is `sleep-<date>`, and Garmin
  naps are `nap-<start>`.
- Value rules adapted from Open Wearables fixes: an unreported sleep stage is absent,
  not 0; times stay in UTC on any computer; Polar's local time is converted with its
  offset subtracted; WHOOP cycles go on the local day; the day's highest Garmin Body
  Battery value is kept; Ultrahuman HRV is RMSSD; Google distance arrives in
  millimetres, and Google's shifting roll-up windows are not used.
- Workouts carry `sport`, `machine`, and the provider's label. `src/import/labels.rs`
  gains `polar`, `withings`, `ultrahuman`, and `google`.
- Readings go to `device_recording`. FIT files go through `src/import/fit.rs` and
  `src/import/fit_workout.rs`. Daily values become `provider_summary`, and vendor scores
  become `provider_score`. Every name a reader creates has a category (D360).
- Values keep their provider's meaning: `field_basis.value` is `provider`. HRV is
  stored as RMSSD or SDNN only where the provider documents which it is (D22).
- **Garmin Personal API in full**: daily summaries, sleep with naps and sleep score,
  stress and Body Battery, overnight HRV, and activities with their FIT files (#73).
- **Polar**: each exercise's route is requested and written as a position recording
  (#73).
- **New data kinds** (#53): thresholds, device settings, and per-second power, cadence,
  and speed map to the same fields the file imports use. D361 lists what each live
  connection returns, and what a live connection gives that no export file does.
- **Oura** (#26): the current membership export, with one semicolon CSV per API model,
  a `score` column, and nested JSON cells, imports readiness, sleep score, contributors,
  and SpO2. A recognised file whose filled columns made no record is counted in the
  preview (D359).

### 6.4 Commands

- `ath connect <provider>` stores the client ID and secret, or the Garmin key, in the
  password store, then signs in.
- `ath connect list` prints the sync table. `ath connect status` shows each
  connection's state.
- `ath disconnect <provider>` cancels the login at the provider, then deletes it. Data
  already in the record stays.
- `ath pull <provider> [--from] [--to] [--yes] [--json]` and `ath pull --all`.
  `ath pull garmin --date` keeps working.
- `ath sync on | off | status` runs scheduled pulls through the computer's own
  scheduler (D356). It is off by default and switched on per provider, after a confirm
  step. Nothing else switches it on. It is refused while a sync service fetches that
  provider. Every active provider is listed, with its own off switch.
- `skills/athletic-standard/references/cli.md` and the JSON Schema are regenerated.

### 6.5 Credit

`NOTICE.md` credits Open Wearables (MIT) for the provider field tables and bug-fix rules
adapted here, with its licence text. The Rust is written for `ath`. Nothing is copied
from the Open Wearables Android SDK repository, which has no licence.

## 7. Version and database

- 3.2.0 is a minor release under D290 (D337). It adds categories, permissions, host
  tables, protocol operations, commands, and a crate. It removes and refuses nothing:
  `workout_session.route` stays valid.
- Migration step 10 sets `athleticstandard_version` to 3.2.0 and moves stored routes
  into recordings (section 5). A 3.1.0 program refuses a step-10 database and asks for
  an update.
- New packages declare 3.2.0. `ath import` restores 3.2.0 packages and every version
  3.1.0 restores.
- The host directory has its own step: existing grants convert, existing connected
  apps become main apps, and the new tables are added (D339, D343).
- The Open Wearables pull plan is replaced, and D272–D289 stay unadopted (D338).

## 8. Verification

Before any commit, the four checks in [AGENTS.md](../../AGENTS.md) pass. Regenerate
every generated file after a change to the model, a command or its help, the protocol,
or the host API.

Done when:

- The test fails for any closed list value or model field without a class.
- A recipient without a category gets no trace of it anywhere: records,
  `supplied_fields`, `extensions`, free text, evidence links, and calculations. Tested
  with invented records.
- All seven gaps have a test that failed before the fix.
- Existing grants convert with the same reach.
- Data windows, end dates, the yearly review, the access log, app approvals,
  guardians, private sharing, and coach changes each have tests.
- Each importer's tests show a route stored as a position recording, with invented
  points. A database with stored `route` points migrates to recordings with the same
  points and times.
- Each reader is tested with invented pages and golden route files. A fake provider
  server on `127.0.0.1` covers code exchange and refresh rotation; 401, refresh, and
  retry; 429 and 601 back-off; paging and window splitting; revocation; and a key never
  appearing in output.
- Fake Garmin and Polar servers produce position recordings for a pulled workout.
- The generated pages are current.

## 9. Build order

| Step | Work | Done when |
|---|---|---|
| 0 | This plan and D337–D362 | Committed |
| 1 | Access categories, the filter, the host, the seven gaps, importer categories, docs | Section 8's access items pass |
| 2 | Routes as recordings, migration step 10, version 3.2.0 | Section 8's route items pass |
| 3 | `connect/`, readers, commands, Garmin in full, Polar routes, new data kinds, Oura, `docs/sync.md`, notice | Section 8's connection items pass |

## 10. Maintainer checks

These need real accounts or devices, so code alone cannot finish them. They are listed
in [progress.md](progress.md).

- Pull once from each provider with a real developer app or key: Garmin, Polar, WHOOP,
  Withings, Ultrahuman, and Google Health. Public evidence is rounded and has no dates,
  routes, or device lists.
- Run `ath sync on` once on macOS, Linux, and Windows, and check the scheduler entry.
- Sign in to a host as a service with a real sign-in provider.
- Import a current Oura membership export.
