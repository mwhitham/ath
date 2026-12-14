# Athletic Standard Format Specification v3.3.0

**Status:** current format
**Live local file:** `athlete.ath.sqlite`
**Portable package:** `athlete.ath.json` plus generated files
**Normative model:** the Rust record model in [`core/src/model/`](core/src/model/) and its
semantic checks
**Generated JSON Schemas:** [`schema/3.3.0/`](schema/3.3.0/), generated from that
model. The published 2.0.0, 2.1.0, 2.1.1, 2.1.2, 2.1.3, 3.0.0, 3.1.0, and 3.2.0
schemas stay in [`schema/2.0.0/`](schema/2.0.0/), [`schema/2.1.0/`](schema/2.1.0/),
[`schema/2.1.1/`](schema/2.1.1/), [`schema/2.1.2/`](schema/2.1.2/),
[`schema/2.1.3/`](schema/2.1.3/), [`schema/3.0.0/`](schema/3.0.0/),
[`schema/3.1.0/`](schema/3.1.0/), and [`schema/3.2.0/`](schema/3.2.0/).

Version 2.0.0 adds workout names, descriptions, text results, heart-rate
samples, strength sets, route points, and `supplied_fields` for names the
software does not understand yet. The behavior is in
[`build-history/v2.0.0/spec.md`](build-history/v2.0.0/spec.md).

Version 2.1.0 adds one optional object, `field_basis` (section 5.7), and reads
a JSON file through a mapping file. A version 1.0.0 or 2.0.0 database upgrades
with `ath migrate`. The behavior is in
[`build-history/v2.1.0/spec.md`](build-history/v2.1.0/spec.md).

Version 2.1.1 changes no record field. It replaces the program with one Rust
library and one native `ath` executable. A version 2.1.0 database upgrades with
`ath migrate` to SQL schema step 5, which adds one internal table. The behavior is
in [`build-history/v2.1.1/spec.md`](build-history/v2.1.1/spec.md).

Version 2.1.2 adds three optional things. An athlete report can be a
`session_effort` and can name the workout it describes (section 6.11). A strength
set can name its movement and whether its weight is per implement (section 6.7).
A version 2.1.1 database upgrades with `ath migrate` to SQL schema step 6, which
adds one nullable column. The calculation methods that changed, and the coaching
skills, are in [`build-history/v2.1.2/spec.md`](build-history/v2.1.2/spec.md).

Version 2.1.3 adds one author variant: a human coach can author and change coaching
notes, training plans, and planned sessions (sections 4.3 and 5.1). A version 2.1.2
database upgrades with `ath migrate` to SQL schema step 7, which adds four internal
tables (section 7.3). The optional host program that uses them is planned in
[`build-history/v2.1.3/spec.md`](build-history/v2.1.3/spec.md).

Version 3.0.0 adds thresholds, events, approvals, interval targets, device
recordings, saved calculation results, and injury and illness reports. It is in
[`build-history/v3.0.0/spec.md`](build-history/v3.0.0/spec.md). A version 2.1.3
database upgrades with `ath migrate` to SQL schema step 8. Step 8 rebuilds the
`records` table once, so that record types are rows in a lookup table,
`record_types` (section 7.2). Every record and revision stays as it is.

Version 3.1.0 changes no record field. It adds the library for iPhone and Android
apps. A version 3.0.0 database upgrades with `ath migrate` to SQL schema step 9,
which records the version and changes no table. The behavior is in
[`build-history/v3.1.0/spec.md`](build-history/v3.1.0/spec.md).

Version 3.2.0 changes no record field. Every GPS route is a `position` device
recording linked to its workout (section 6.29). A version 3.1.0 database upgrades
with `ath migrate` to SQL schema step 10, which records the version and moves the
routes stored inside workouts into recordings. The plan is in
[`build-history/v3.2.0/spec.md`](build-history/v3.2.0/spec.md), and
[Upgrade to 3.2.0](https://ath.fit/docs/reference/upgrades/upgrade-to-3-2-0) explains the upgrade.

Version 3.3.0 records what equipment an athlete has, when they can train, and what
they eat or avoid, on the athlete profile (section 6.1). A new authored record,
`nutrition_target` (section 6.30), holds a daily nutrient target that the athlete or a
coach sets. A version 3.2.0 database upgrades with `ath migrate` to SQL schema step 11,
which records the version and adds the new record type and its table. The plan is in
[`build-history/v3.3.0/spec.md`](build-history/v3.3.0/spec.md), and
[Upgrade to 3.3.0](https://ath.fit/docs/reference/upgrades/upgrade-to-3-3-0) explains the upgrade.

Athletic Standard is an open, local-first record for one athlete's training and
recovery data. SQLite is the sole live local record. JSON is an explicit, complete
package for export, import, inspection, and backup.

Local use needs no account, network connection, subscription, or hosted service.

## 1. One logical model, two encodings

The Rust model in `core/src/model/` defines athlete-owned records. Each record shape is
declared once there, and its checks include the rules JSON Schema cannot express
([semantic rules](build-history/v2.1.1/appendix/semantic-rules.md)). The npm package
keeps Zod schemas with the same accepted and refused inputs for JavaScript callers.
SQLite and the JSON package encode the same logical records.

| Encoding | Use |
|---|---|
| SQLite | Live local record read and written by `ath` |
| JSON package | Complete portable snapshot used by explicit export and import |

An exported package does not update when the database changes. Editing a package
does not change the database. A package changes SQLite only through a confirmed
import.

Dense samples live in SQLite. They use generated JSON series files only inside an
exported package.

## 2. Record IDs, revisions, and database revisions

Every logical record has a stable lowercase UUIDv7 `record_id`. New records and new
database IDs use UUIDv7. A UUIDv7 time component helps database insertion order. It
is not an event timestamp.

A correction keeps the `record_id` and creates the next positive integer record
revision. Revision 1 has `previous_revision: null`. Every later revision points to
the previous integer.

The database also has a nonnegative `database_revision`. One committed athlete-data
transaction increments it once, even when that transaction writes several records.

Links to a current logical record use its UUIDv7 ID. Evidence and historical links
use both `record_id` and `revision`:

```json
{
  "record_id": "01890f3e-e7d3-7cc0-88c8-000000000010",
  "revision": 2
}
```

## 3. Time and dates

Every normalized instant is UTC text with fixed millisecond precision:

```text
YYYY-MM-DDTHH:mm:ss.SSSZ
```

Fixed-width UTC timestamps sort in instant order in SQLite. Importers may round a
source instant to the nearest millisecond for the normalized field. They preserve
the original timestamp text separately.

A calendar date is `YYYY-MM-DD`. A date-only provider record remains date-only.
Import must not invent midnight or any other instant.

Calendar calculations use an explicit IANA timezone such as `America/Chicago`, or
the saved `athlete_profile.default_time_zone`. They refuse when a timezone is needed
and neither is available. A profile timezone is a calculation choice. It is not
evidence that all historical records happened there.

Provider reporting periods remain distinct from calendar dates. See
[Provider reporting periods](#53-provider-reporting-periods).

## 4. Record lifecycle envelopes

### 4.1 Current record

Every current record has these fields:

| Field | Type | Meaning |
|---|---|---|
| `record_id` | lowercase UUIDv7 | Stable logical record ID |
| `record_type` | one of 30 values | Selects the typed `data` object |
| `created_at` | UTC timestamp | Time the Athletic Standard record was created |
| `current_revision` | positive integer | Latest retained revision |
| `is_deleted` | boolean | Whether normal deletion hides the record from current views |
| `data` | typed object | Complete current logical state |
| `extensions` | optional object | Namespaced extension values that inherit the parent record class |

`extensions` keys use reverse-DNS names (`owner.example/name`). Values are bounded
JSON. They cannot add a `source_id` to athlete-reported records. Unknown keys
inside a valid envelope are preserved through SQLite and package round trips.
Unknown fields outside `extensions` are still refused.

A normally deleted record remains a current envelope with `is_deleted: true`. Its
data and revisions remain until a retention rule or privacy erasure removes them.

### 4.2 Retained revision

Every retained revision has:

| Field | Type | Meaning |
|---|---|---|
| `record_id` | lowercase UUIDv7 | Owning record |
| `record_type` | record type | Must match the current record |
| `revision` | positive integer | This revision number |
| `previous_revision` | integer or `null` | `null` for revision 1, otherwise `revision - 1` |
| `became_known_at` | UTC timestamp | When this state became available to the database |
| `became_known_at_basis` | enum | `local_write`, `provider_import`, `package_restore`, or `package_merge` |
| `changed_by` | record actor | Actor that made the change |
| `data` | typed object | Complete state at this revision |
| `extensions` | optional object | Same envelope as the current record at this revision |

A correction cannot use a `became_known_at` earlier than the prior revision.
Historical prediction and backtest queries use revision knowledge time, not only the
event time inside `data`.

### 4.3 Record actors

`changed_by`, `deleted_by`, and link creators use one of:

```json
{ "author_type": "athlete" }
```

```json
{
  "author_type": "agent",
  "agent": "agent-name",
  "agent_version": "1.2.3"
}
```

```json
{
  "author_type": "tool",
  "tool": "ath",
  "tool_version": "1.0.0"
}
```

```json
{
  "author_type": "coach",
  "coach": "Coach name when written",
  "coach_id": "6f1c2e4a-3b5d-4c7e-9f80-1a2b3c4d5e6f"
}
```

`agent_version` is optional. Tool versions are semantic versions.

The coach actor is new in 2.1.3. `coach` is a nonempty name. `coach_id` is a
lowercase UUID in the 8-4-4-4-12 form, assigned by the host that accepted the change.
The name and ID record who wrote the change. They grant no access. A coach may change
only `coaching_note`, `training_plan`, `planned_session`, `intensity_reference`,
`event`, and `approval` records; the last three are new in 3.0.0 (section 6). A coach
cannot change a measured record, an athlete report, or any other record type, and
cannot delete a record.

### 4.4 Normal deletion

A deletion has:

| Field | Type | Meaning |
|---|---|---|
| `record_id` | UUIDv7 | Deleted record |
| `record_revision` | positive integer | Revision that was current when deleted |
| `deleted_at` | UTC timestamp | Deletion time |
| `deleted_by` | record actor | Actor that deleted it |

The deletion names an existing retained revision. It hides the record from current
queries without removing its values or history.

### 4.5 Privacy erasure marker

Privacy erasure may leave only:

| Field | Type | Meaning |
|---|---|---|
| `record_id` | UUIDv7 | Stable ID that was erased |
| `erased_at` | UTC timestamp | Erasure time |
| `reason_code` | enum | `athlete_request`, `legal_requirement`, `recorded_in_error`, or `other` |

The marker has no foreign key to `records`, because the parent may be gone. It
contains no record type, health value, event time, source detail, free text,
revision, or attachment hash.

### 4.6 Provider import key

Provider imports match future rows through:

| Field | Type | Meaning |
|---|---|---|
| `record_id` | UUIDv7 | Existing Athletic Standard record |
| `match_key_method` | nonempty string | Versioned route recipe |
| `match_key` | nonempty string | Stable route-specific key |
| `imported_at` | UTC timestamp | Time the key was recorded |

The current methods are `apple_health/v1`, `whoop_csv/v1`, and `oura_csv/v1`.
A provider record ID is used when available. Otherwise the route uses stable source
fields and a collision position for otherwise indistinguishable rows.

The same key and content is a match. The same key with changed content creates a
revision. An unresolved duplicate or conflicting correction is refused rather than
matched by guess.

## 5. Shared logical objects

### 5.1 Authorship

Authored records use one `authorship` object:

| Field | Type | Meaning |
|---|---|---|
| `author` | authored-record author | Who wrote the claim |
| `authored_at` | UTC timestamp | When it was written |
| `evidence` | evidence reference array | Ordered exact record revisions used |
| `content_version` | positive integer | Version of the authored content |
| `status` | enum | `draft`, `active`, `completed`, `superseded`, or `cancelled` |

An athlete author is `{ "author_type": "athlete" }`.

An agent author requires `author_type: "agent"`, `agent`, and `model`. It may also
have `agent_version` and `model_version`.

A tool author requires `author_type: "tool"`, `tool`, `tool_version`, and
`calculation_version`.

A coach author has the same fields as the coach actor (section 4.3): `author_type:
"coach"`, `coach`, and `coach_id`. Only `coaching_note`, `training_plan`,
`planned_session`, `intensity_reference`, `event`, and `approval` records may have a
coach author. A `prediction_result_link` cannot name a coach as `created_by`.

### 5.2 Input timestamp receipts

Source and report times preserve source text in an input receipt:

| Field | Required | Type |
|---|---|---|
| `timestamp_text` | when supplied | nonempty string |
| `timestamp_missing_reason` | when text is absent | missing-reason enum |
| `timestamp_basis` | with timestamp text | `source_instant`, `source_offset_timestamp`, `source_local_timestamp_with_documented_offset`, or `reconstructed_from_series_start` |
| `utc_offset_text` | when supplied | nonempty string |
| `utc_offset_missing_reason` | when offset text is absent | missing-reason enum |
| `utc_offset_meaning` | with offset text | `documented_recording_offset`, `provider_cycle_offset`, `route_rendering_offset`, or `meaning_not_documented` |
| `source_time_zone` | when supplied | nonempty source timezone name |
| `source_time_zone_meaning` | with source timezone | `apple_health_object_creation_time_zone` |

Missing reasons are `not_provided_by_source`, `not_exposed_by_route`, and
`not_applicable`. A supplied value cannot also carry its missing reason.

### 5.3 Provider reporting periods

A provider reporting period has:

| Field | Required | Type |
|---|---|---|
| `period_type` | yes | provider-period enum |
| `provider_period_id` | no | nonempty string |
| `provider_date` | no | calendar date |
| `start_at`, `end_at` | no | normalized UTC timestamps |
| `input_start_timestamp`, `input_end_timestamp` | no | input timestamp receipts |
| `timezone_offset_text` | no | preserved offset text |
| `timezone_offset_meaning` | with offset text | offset-meaning enum |
| `timezone_offset_missing_reason` | no | missing-reason enum |

At least one of `provider_period_id`, `provider_date`, or `start_at` is required.
An end cannot precede a start.

The period types are:

- `whoop_physiological_cycle`
- `oura_activity_day`
- `oura_sleep_day`
- `oura_calendar_day`
- `oura_day_unspecified`
- `apple_activity_summary_day`

These values must not be renamed to a generic day or silently combined with
midnight-to-midnight calendar totals.

`ath calculate provider-period-summary` groups records by one exact period type.
It requires `--period-type`. `--record-kind` keeps measurements, provider scores,
provider summaries, and summaries nested in sessions separate. The operation uses a
stored provider date when present. Otherwise it uses the stored period start. It
does not invent a timestamp or apply a calendar timezone.

### 5.4 Measured record fields

The seven measured record types are `point_measurement`, `measurement_sample`,
`sleep_session`, `workout_session`, `benchmark_result`, `provider_summary`, and
`provider_score`. Their `data` objects all include:

| Field | Required | Type |
|---|---|---|
| `source_id` | yes | source record UUIDv7 |
| `provider_record_id` | no | nonempty source record ID |
| `provider_reporting_periods` | no | provider reporting period array |
| `received_at` | yes | normalized UTC timestamp |
| `received_at_basis` | yes | `provider_supplied`, `connector_received_time`, `file_modified_time`, `import_time`, or `local_write_time` |
| `supplied_fields` | no | names the source sent that are not typed fields |
| `field_basis` | no | the basis the software assigns to the stored values (section 5.7) |

The source foreign key is required. A source of type `manual` marks a hand-entered
measurement or benchmark result. It does not turn that record into device evidence.

### 5.5 Source values and summaries

A source value has:

| Field | Required | Type |
|---|---|---|
| `standard_value` | yes | number |
| `standard_unit` | yes | nonempty string |
| `input_value` | when supplied by source | number |
| `input_value_missing_reason` | when input value is absent | missing-reason enum |
| `input_unit` | when supplied by source | nonempty string |
| `input_unit_missing_reason` | when input unit is absent | missing-reason enum |

Exactly one of each input value and its missing reason is present. The same rule
applies to the input unit.

A source-reported summary adds a required nonempty `summary_type`. Sleep sessions,
workout sessions, and workout segments use arrays of these summaries. A provider
summary remains a source fact even when samples also exist.

### 5.6 Score

A score is an object with at least one of:

| Field | Type |
|---|---|
| `duration_s` | positive number |
| `reps` | positive integer |
| `weight_kg` | positive number |
| `power_w` | positive number (3.0.0) |
| `distance_m` | positive number (3.0.0) |
| `energy_kcal` | positive number (3.0.0) |

A zero score is refused. A higher score is better for power, distance, energy,
reps, and load; a lower score is better for time (D249, D304).

### 5.7 Field basis

`field_basis` is an optional object that the software writes. It says on what
basis a value was stored. It is not a field the source sent, so it is never inside
`supplied_fields`. Every measured record type may carry it (D185, D187, D192). Every
measured record an import or `ath log` writes from version 2.1.0 on has
`field_basis.value`.

| Field | Values |
|---|---|
| `value` | `provider`: the writer computed or recorded the value and gives it as its own. A provider score stays that provider's score |
| | `provider_or_aggregator`: the provider or a service that passed the data on, such as Open Wearables or Junction, computed the number, and the record does not say which |
| | `hrv_mean_rmssd`: the source documents the field as the mean RMSSD, as Junction does for `average_hrv` |
| | `provider_documented_rmssd`: the source column says heart-rate variability without the statistic, and WHOOP or Oura documents it as RMSSD |
| | `calculated_on_import`: the software calculated the value from the source's own samples, such as Apple sleep totals, RMSSD from an Apple beat list or ECG, and ECG beat intervals |
| | `entered_by_hand`: a person entered the value, or an agent entered it through `ath log`. It was not read from a device file or service |
| `activity_type` | `provider_label`: the writer named the activity. The software may drop Apple's `HKWorkoutActivityType` prefix and change the letter case |
| | `aggregator_normalized`: a service that passed the data on, such as Open Wearables, chose the activity word |
| `route_summaries` | `calculated_on_import`: the software calculated the workout's elevation gain or kilometre splits from its route: an Apple Health route file, or, from 3.2.0, a Garmin, Strava, or FIT route's position and altitude readings (D351) |

From 3.0.0 a workout may also have `field_basis.machine`: `source` (the source's
own label), `athlete` (the athlete said so), `preference_default` (the athlete's
saved default for the sport), or `assumed` (an agent assumed it from context
because the athlete chose not to be asked) (D297, D298). It needs `machine`.

A record written before version 2.1.0 has no `field_basis`. It stays valid.
`ath migrate` does not add one.

### 5.8 Sport, machine, environment, and after

Version 3.0.0 adds shared shapes for training context (D295, D296). Each has one
meaning wherever a record uses it. The record types that use them are added in
the same version.

| Shape | Values |
|---|---|
| `sport` | What the body is doing: `running`, `walking`, `cycling`, `swimming`, `rowing`, `cross_country_skiing`, `strength`, `functional_fitness`, `other` |
| `machine` | The machine that produced the numbers: `none`, `treadmill`, `stationary_bike`, `air_bike`, `rowing_machine`, `ski_erg`, `other`, `unknown`. Required wherever `sport` is present. `unknown` means the source did not say, and it never matches a threshold automatically |
| `machine_details` | `manufacturer` and `model`, nonempty strings, at least one of them |
| `environment` | The surroundings only: `altitude_m`, `temperature_c`, `humidity_pct` (0 to 100), `indoor` (boolean). At least one field |
| `after` | What was already done, counted from the start of the session or event: `time_s`, `distance_m`, `work_kj`, `work_above_threshold_kj`, each zero or more, at least one of them. `threshold_reference` (`{record_id, revision}`) is required with `work_above_threshold_kj` and used only with it |

The field that holds `after` says its role: a threshold applies after it, a block
starts after it, a key effort comes after it.

## 6. The 30 record types

### 6.1 `athlete_profile`

| Data field | Required | Type |
|---|---|---|
| `name` | no | nonempty string |
| `birth_year` | no | integer, 1900 through 2100 |
| `sex` | no | `male` or `female` |
| `display_units` | no | `metric` or `imperial` |
| `default_time_zone` | no | valid IANA timezone |
| `preferences` | no | preferences object (3.0.0) |
| `equipment` | no | array of equipment items (3.3.0) |
| `training_schedule` | no | training schedule object (3.3.0) |
| `nutrition` | no | food needs object (3.3.0) |

Stored measurement units do not change with `display_units`.

`preferences` holds the athlete's own statements (D297): `main_sports` (an array of
`sport`), `machine_defaults` (an array of `{ sport, machine, machine_details? }`,
one per sport), `follow_up_questions` (`ask_all`, `ask_required_only`, or
`ask_none`), and `communication` (nonempty text about how the athlete wants to be
spoken to). It needs at least one of them. An agent saves preferences only after
the athlete confirms. They are not the excluded model preferences of section 10.

`equipment`, `training_schedule`, and `nutrition` (3.3.0) also hold the athlete's
own statements, and an agent saves them only after the athlete confirms (D370):

- `equipment` is an array of `{ name, detail?, place? }`, at least one item. `name`
  and `detail` are nonempty text, such as `dumbbells` and `pairs from 5 to 25 kg`.
  `place` is `home`, `gym`, `work`, or `outdoors`, so no address is stored. Each
  name and place together appears once.
- `training_schedule` has `days_per_week` (integer, 1 through 7),
  `session_duration_s` (seconds, more than 0), `preferred_days` (an array of
  `monday` through `sunday`, each once), and `note` (nonempty text). It needs at
  least one of them.
- `nutrition` has `diets`, `food_allergies`, `food_intolerances`, and
  `foods_avoided`. Each is an array of nonempty text, at least one item, each item
  once, such as `vegetarian`, `peanuts`, or `lactose`. `diets` is an open list. It
  needs at least one of them.

Food allergies and intolerances are shared as `clinical_records`, the other parts
of `nutrition` as `nutrition`, and the schedule's `note` as personal notes
(section 9.1, D372). A daily food target is its own record, `nutrition_target`
(section 6.30).

### 6.2 `source`

| Data field | Required | Type |
|---|---|---|
| `source_type` | yes | `wearable`, `export_file`, `connector`, or `manual` |
| `data_writer` | yes | nonempty string |
| `data_route` | yes | nonempty string |
| `vendor` | no | nonempty string |
| `sensor_type` | no | nonempty string |
| `detail` | no | nonempty string |

SQLite treats `data_writer`, `data_route`, and the optional `sensor_type` as the
source key. Two routes remain separate even when the writer is the same.

### 6.3 `source_device`

| Data field | Required | Type |
|---|---|---|
| `source_id` | yes | source UUIDv7 |
| `name`, `manufacturer`, `model`, `hardware`, `serial_number` | no | nonempty strings |
| `coverage_start_date`, `coverage_end_date` | no | calendar dates |
| `accepted_record_count` | no | nonnegative integer |

A source device is independently revisioned. Descriptive hardware does not split a
source when writer, route, and sensor type remain the same.

### 6.4 `point_measurement`

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `quantity` | yes | point quantity |
| `recorded_at` | no | normalized UTC timestamp |
| `input_timestamp` | yes | input timestamp receipt |
| `value` | yes | source value |
| `calculations` | no | point calculation array |

A point calculation has required `from_quantity`, `method`,
`calculation_version`, and `input_records`. Optional fields are `window_s`,
`usable_sample_count`, `dropped_sample_count`, and `signal_quality`.

| Quantity | Standard unit |
|---|---|
| `hrv_rmssd`, `hrv_sdnn` | `ms` |
| `resting_heart_rate`, `hr_recovery`, `walking_heart_rate` | `bpm` |
| `body_weight`, `lean_body_mass` | `kg` |
| `respiratory_rate` | `brpm` |
| `vo2_max` | `ml/kg/min` |
| `oxygen_saturation`, `body_fat_percentage` | `%` |
| `body_temperature`, `skin_temperature`, `wrist_temperature_sleeping`, `temperature_deviation` | `°C` |
| `height` | `cm` |
| `blood_pressure_systolic`, `blood_pressure_diastolic` | `mmHg` |

`temperature_deviation` may be zero or negative. Other point values must be
positive. RMSSD and SDNN are different quantities and never share a baseline.

### 6.5 `measurement_sample`

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `quantity` | yes | sample quantity |
| `recorded_at` | yes | normalized UTC timestamp |
| `input_timestamp` | yes | input timestamp receipt |
| `value` | yes | source value |
| `duration_ms` | no | nonnegative integer |
| `timestamp_base_text` | for reconstructed samples | nonempty string |
| `timestamp_reconstruction_method` | for reconstructed samples | nonempty string |

The reconstruction fields are both present only when
`input_timestamp.timestamp_basis` is `reconstructed_from_series_start`.

| Quantity | Standard unit |
|---|---|
| `heart_rate` | `bpm` |
| `hrv_beats`, `ecg_beats`, `hrv_sdnn` | `ms` |
| `respiratory_rate` | `brpm` |
| `oxygen_saturation` | `%` |
| `steps`, `flights_climbed` | `count` |
| `active_energy`, `basal_energy` | `kcal` |
| `distance_walking_running`, `distance_cycling`, `distance_swimming` | `m` |
| `running_speed`, `walking_speed` | `m/s` |
| `running_power` | `W` |
| `running_stride_length`, `walking_step_length` | `m` |
| `running_vertical_oscillation` | `cm` |
| `running_ground_contact_time` | `ms` |
| `physical_effort` | `MET` |
| `exercise_time`, `time_in_daylight` | `min` |
| `walking_asymmetry_percentage` | `%` |

Distances remain separate by activity. Samples from separate sources remain
separate.

### 6.6 `sleep_session`

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `start_at`, `end_at` | yes | normalized UTC timestamps |
| `input_start_timestamp`, `input_end_timestamp` | yes | input timestamp receipts |
| `source_reported_summaries` | yes | source summary array |

`end_at` cannot precede `start_at`.

### 6.7 `workout_session`

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `start_at`, `end_at` | yes | normalized UTC timestamps |
| `input_start_timestamp`, `input_end_timestamp` | yes | input timestamp receipts |
| `activity_type` | no | nonempty string |
| `name`, `description`, `text_result` | no | nonempty strings |
| `maximum_heart_rate_bpm` | retired | refused on new writes from 3.0.0 (D301) |
| `resting_heart_rate_bpm` | retired | refused on new writes from 3.0.0 (D301) |
| `heart_rate_samples` | no | array of `{ offset_ms, bpm }` from the start |
| `sets` | no | strength set array |
| `route` | no | route point array, kept for older data; moved into recordings (D350) |
| `source_reported_summaries` | yes | source summary array |
| `segments` | no | workout segment array |
| `sport`, `machine`, `machine_details` | no | section 5.8 (3.0.0) |
| `environment` | no | section 5.8 (3.0.0) |
| `original_file` | no | `{ sha256, format, byte_count, file_name?, entry?, scope }` (3.0.0) |

A route is held one way: as a `position` device recording linked to the workout
(section 6.29, D349). `route` stays in the format so every older file, package, and
database stays valid, but `ath` never leaves a current workout holding it. Migration
step 10 moves the `route` of each current, not deleted workout into recordings with
the same points, instants, and UTC offsets, and saves a new workout revision without
it. A package import does the same after the restore or merge, and a write that
carries `route` is saved as sent and then moved in the same write (D350). Earlier
revisions keep their points as history, and a deleted workout keeps its route.

The kilometre splits and elevation gain of a route (D38) are worked out from its
position and altitude readings, with 2.1.0's arithmetic (D351): one segment per
kilometre with its time interpolated at the boundary, labelled `km 1`, `km 2`, and
so on, a last `km N (partial)` segment of 100 m or more, and climbs under 1 m
between points ignored. Splits become the workout's segments only when it has no
laps, and the climb becomes an `elevation_gain` summary only when the source states
none.

`original_file` is the fingerprint of the smallest file that holds the workout
(D307). `format` is `fit`, `gpx`, `tcx`, `apple_health_export`, or `other`. `entry`
is the path inside a zip. `scope` is `workout` or `account_export`. The file itself
is not kept (D153).

Device totals use standard summary names on the workout and on each segment (D304):
`average_power` and `max_power` in W, `work` in kJ, `average_cadence` and
`max_cadence` in rpm for cycling, steps/min for running and walking, and
strokes/min for rowing, swimming, and cross-country skiing, and `average_speed` and
`max_speed` in m/s.

New writes refuse `maximum_heart_rate_bpm` and `resting_heart_rate_bpm` from
version 3.0.0 (D301). A workout saved earlier stays valid with them, and its
earlier revisions keep them. A correction drops both: `ath correct` lists them in
its preview as `dropped_fields` and offers the maximum as an intensity reference.
The athlete's maximum heart rate is an intensity reference. Resting heart rate
comes from measured readings. The workout's own peak stays the `max_heart_rate`
summary.

A segment requires `label` and `source_reported_summaries`. It may have
`start_offset_ms` and `end_offset_ms`.

A strength set requires positive `reps` and `weight` and a nonempty
`weight_unit`. Since 2.1.2 it may also have:

| Set field | Required | Type |
|---|---|---|
| `movement` | no | nonempty string, such as `back squat` |
| `load_basis` | no | `total` or `per_implement` |
| `implement_count` | with `per_implement` only | positive integer |

`weight` is the load of each implement when `load_basis` is `per_implement`, so two
22.5 kg dumbbells are `weight: 22.5`, `load_basis: per_implement`,
`implement_count: 2`. A set without `load_basis` states no basis; calculations
count it as written and say so.

### 6.8 `benchmark_result`

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `benchmark_definition_id` | yes | benchmark definition UUIDv7 |
| `recorded_at` | yes | normalized UTC timestamp |
| `input_timestamp` | yes | input timestamp receipt |
| `score` | yes | score object |
| `input_score_text` | no | nonempty source text |
| `scaling` | no | `rx` or `scaled` |
| `workout_session_id` | no | workout session UUIDv7 |
| `segments` | no | ordered result segments |

A result segment requires `label` and may contain a `score`. The optional workout
link is a stable UUID.

### 6.9 `provider_summary`

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `summary_type` | yes | nonempty provider summary name |
| `value` | yes | source value |
| `recorded_at` | no | normalized UTC timestamp |
| `input_timestamp` | yes | input timestamp receipt |

A provider summary needs either `recorded_at` or at least one provider reporting
period. It stores a source-reported total or duration such as Apple active energy.
It is not a raw sample or a composite score.

### 6.10 `provider_score`

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `metric` | yes | nonempty provider metric |
| `value` | yes | source value |
| `scale` | yes | nonempty provider scale |
| `recorded_at` | no | normalized UTC timestamp |
| `input_timestamp` | yes | input timestamp receipt |

A provider score needs either `recorded_at` or at least one provider reporting
period. It stores a source-reported composite such as recovery, strain, readiness,
or sleep score. It is not a sensor measurement.

### 6.11 `athlete_report`

| Data field | Required | Type |
|---|---|---|
| `report_type` | yes | `sleep_quality`, `soreness`, `stress`, `mood`, `energy`, `note`, `session_effort`, `injury`, or `illness` |
| `reported_at` | yes | normalized UTC timestamp |
| `input_reported_at` | yes | input timestamp receipt |
| `reported_via` | yes | `text`, `voice`, or `photo` |
| `rating` | no | number |
| `rating_scale` | with `rating` | nonempty string |
| `body_region` | no | nonempty string |
| `note` | no | nonempty string |
| `duration_seconds` | no | positive number of seconds |
| `attachment_ids` | no | attachment UUIDv7 array |
| `workout_session_id` | no | workout session UUIDv7 (2.1.2) |
| `side` | no, injury only | `left`, `right`, or `both` (3.0.0) |
| `onset` | no, injury or illness | `sudden` or `gradual` (3.0.0) |
| `onset_date` | no, injury or illness | calendar date (3.0.0) |
| `problem_status` | no, injury or illness | `new`, `ongoing`, or `resolved` (3.0.0) |
| `training_impact` | no, injury or illness | how much the athlete trained over the past 7 days with the problem: `full` (fully), `reduced` (less than planned), or `none` (not at all) (3.0.0; meaning stated in 3.1.0) |
| `first_report_id` | no, injury or illness | the first report of the same problem, an athlete report of the same type (3.0.0) |

This record has no source field. Unknown fields are rejected.

An `injury` or `illness` report holds what the athlete said about a problem that
changes training (D310). It comes only from the athlete's own answers, including a
device app's journal. It is not a diagnosis. Soreness after training stays a
`soreness` report.

A `session_effort` report is the athlete's rating of a whole training session, such
as a session RPE. It needs `rating` and `rating_scale`. Its `duration_seconds` is
the time the rating covers; the rating and the duration describe the same period.
`workout_session_id` names the workout the report describes. It links the report to
a measured workout without giving the report a source. SQLite enforces the link,
and erasing the workout erases the reports that name it.

### 6.12 `nutrition_entry`

| Data field | Required | Type |
|---|---|---|
| `reported_at` | yes | normalized UTC timestamp |
| `input_reported_at` | yes | input timestamp receipt |
| `reported_via` | yes | `text`, `voice`, or `photo` |
| `athlete_description` | yes | nonempty string |
| `reported_items` | yes | reported nutrition item array |
| `attachment_ids` | no | attachment UUIDv7 array |

Each item requires `food_description`. It may have `amount`, `amount_unit`, and a
nutrient array. Each nutrient requires `nutrient_name`, numeric `amount`, and
`unit`. This record has no source field.

Model-inferred nutrition belongs in a separate
`nutrition_model_interpretation` record.

### 6.13 `attachment`

| Data field | Required | Type |
|---|---|---|
| `file_name` | yes | nonempty original name |
| `media_type` | yes | nonempty media type |
| `byte_count` | yes | nonnegative integer |
| `sha256` | yes | lowercase 64-character SHA-256 |
| `description` | no | nonempty string |

Binary bytes are sibling files. They are not embedded in record JSON.

### 6.14 `benchmark_definition`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `benchmark_key` | yes | lowercase letters, digits, hyphens, and underscores |
| `benchmark_type` | yes | `named_wod`, `run`, `hyrox`, `lift`, or `custom` |
| `score_type` | yes | `time`, `reps`, `load`, `power`, `distance`, or `energy` |
| `definition` | yes | nonempty string |
| `tags` | no | nonempty string array |
| `score_duration_s` | for `power`, `distance`, and `energy` only | positive number of seconds: how long the test lasts (3.0.0) |

### 6.15 `prediction`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `benchmark_definition_id` | yes | benchmark definition UUIDv7 |
| `predicted_score` | yes | score |
| `predicted_range` | no | `{ "low": score, "high": score }` |
| `confidence` | yes | `low`, `moderate`, or `high` |
| `reasoning` | yes | nonempty string |

The prediction is a separate record from its result, link, grade, and later error
analysis.

### 6.16 `prediction_result_link`

| Data field | Required | Type |
|---|---|---|
| `prediction` | yes | exact evidence reference |
| `benchmark_result` | yes | exact evidence reference |
| `created_by` | yes | record actor |
| `linked_at` | yes | normalized UTC timestamp |
| `content_version` | yes | positive integer |
| `status` | yes | authored-record status |

The prediction and result must use the same benchmark definition.
A corrected result creates a new revision of this link. Existing grades keep their
earlier exact link revision.

### 6.17 `prediction_grade`

This is a tool-authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `prediction_result_link` | yes | exact link revision |
| `signed_error` | yes | number |
| `absolute_error_percentage` | yes | nonnegative number |
| `result_in_predicted_range` | yes | boolean |
| `predicted_score` | yes | copied exact predicted score |
| `actual_score` | yes | copied exact result score |

The stored scores and arithmetic must match the exact linked revisions and the
named calculation version.

### 6.18 `prediction_error_analysis`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `prediction_grade` | yes | exact grade revision |
| `error_direction` | yes | `faster`, `slower`, `higher`, or `lower` |
| `error_severity` | yes | `minor`, `significant`, or `severe` |
| `causes` | yes | ordered cause array |
| `unexplained` | yes | boolean |
| `lesson` | no | nonempty string |

Each cause has an exact `evidence` reference and nonempty `explanation`. An analysis
with no causes must set `unexplained: true`.

### 6.19 `training_plan`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `title` | yes | nonempty string |
| `objective` | no | nonempty string |
| `start_date`, `end_date` | no | calendar dates |
| `event_id` | no | the event the plan prepares for (3.0.0) |

Storing a plan does not authorize the CLI or an agent to prescribe training.

### 6.20 `planned_session`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `training_plan_id` | no | training plan UUIDv7 |
| `title` | yes | nonempty string |
| `scheduled_date` | conditionally | calendar date |
| `scheduled_start_at` | conditionally | normalized UTC timestamp |
| `activity_type` | no | nonempty string |
| `blocks` | yes | planned block array |
| `completion_status` | yes | `planned`, `completed`, `skipped`, or `cancelled` |
| `completed_workout_session_id` | no | workout session UUIDv7 |
| `sport`, `machine`, `machine_details` | no | section 5.8 (3.0.0) |

At least one of `scheduled_date` and `scheduled_start_at` is required.

A block requires `block_type` and `title`. It may contain `instructions`,
`planned_duration_s`, `planned_distance_m`, `planned_reps`, and
`planned_weight_kg`. From 3.0.0 it may also contain (D300):

| Block field | Type | Meaning |
|---|---|---|
| `blocks` | block array | Child blocks, at most two levels deep |
| `group_format` | `rounds`, `amrap`, `emom`, or `for_time` | How the group runs. Required with `blocks` |
| `round_count` | positive integer | Required for `rounds`; allowed for `emom` and `for_time` |
| `time_cap_s` | positive number | Required for `amrap`; allowed for `for_time` |
| `round_interval_s` | positive number | Required for `emom` |
| `block_role` | `warm_up`, `work`, `recovery`, `rest`, or `cool_down` | |
| `movement` | nonempty string | The same words as strength sets |
| `sport`, `machine`, `machine_details` | section 5.8 | |
| `reps_by_round` | positive integer array | One number for each round |
| `planned_energy_kcal` | positive number | A calorie amount, such as on a rowing machine |
| `ends_by` | `time`, `distance`, `reps`, `energy`, or `open` | What ends the block |
| `targets` | target array, at least one | |
| `after` | after (section 5.8) | The block starts after this |

A target is `{ quantity, low, high, unit, relative_to?, relative_to_record?, method? }`.
`quantity` is `power`, `heart_rate`, `speed`, `cadence`, `load`, `effort`, or
`work_capacity_used`. One value is the same number in `low` and `high`. `unit` is the
quantity's unit (W, bpm, m/s; rpm, steps/min, or strokes/min for cadence; kJ for
work capacity used; the name of a rating scale for effort) or `%`. A `%` target
names `relative_to`, an intensity-reference quantity that fits the target, and may
pin one record with `relative_to_record`. A `load` target is always a percent of
`one_rep_max`; a fixed load stays in `planned_weight_kg`. A `work_capacity_used`
target names its `method`.

A percent target uses the intensity reference in effect on the session date, as
known when the session started, unless it pins one record (section 6.25). The
resolved numbers are not stored. A block with a target relative to a threshold
needs a sport and machine on itself, a parent block, or the session.

The planned session owns the optional completion link. The measured workout does
not store a second link back.

### 6.21 `coaching_note`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `title` | no | nonempty string |
| `note` | yes | nonempty string |
| `applies_from`, `applies_to` | no | calendar dates |

### 6.22 `saved_training_review`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `period_start`, `period_end` | yes | calendar dates |
| `summary` | yes | nonempty string |
| `recommendations` | no | nonempty string array |

### 6.23 `goal`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `title` | yes | nonempty string |
| `description` | no | nonempty string |
| `target_date` | no | calendar date |
| `target_benchmark_definition_id` | no | benchmark definition UUIDv7 |
| `target_score` | no | score |
| `event_id` | no | the event this goal is for (3.0.0) |

A goal with `event_id` has no `target_date`; it takes its date from the event.
Several goals can share one event (D299).

### 6.24 `nutrition_model_interpretation`

This is an authored record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `nutrition_entry_id` | yes | nutrition entry UUIDv7 |
| `confidence` | yes | number from 0 through 1 |
| `interpreted_items` | yes | reported nutrition item array |
| `explanation` | no | nonempty string |

The athlete's original nutrition claim remains in the linked source-free
`nutrition_entry`.

### 6.25 `intensity_reference`

This is an authored record, new in 3.0.0 (D294, D318, D319). It holds one dated
value that training intensity is set against. A threshold is a judgment or an
estimate, so it is authored. The test it came from stays a measured record.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object. Evidence lists the tests, workouts, or device values it came from |
| `quantity` | yes | one of the quantities below |
| `value` | yes | positive number |
| `unit` | yes | the unit the quantity fixes |
| `sport`, `machine` | for every quantity except `maximum_heart_rate` and `one_rep_max` | section 5.8 |
| `machine_details` | no | section 5.8 |
| `movement` | for `one_rep_max` only | nonempty string, the same words as strength sets |
| `effective_date` | yes | calendar date |
| `basis` | yes | `test`, `model`, `device`, `set`, or `recorded` |
| `method` | yes | nonempty string from an open list, naming the test or model |
| `environment`, `after` | no | section 5.8: a value for given conditions |
| `note` | no | nonempty string |

| `quantity` | Unit |
|---|---|
| `threshold_power`, `peak_power`, `aerobic_threshold_power` | W |
| `threshold_heart_rate`, `maximum_heart_rate`, `aerobic_threshold_heart_rate` | bpm |
| `threshold_speed`, `aerobic_threshold_speed` | m/s |
| `one_rep_max` | kg |
| `work_capacity_above_threshold` | kJ |
| `distance_capacity_above_threshold` | m |
| `time_to_exhaustion` | s |

`basis: test` and `basis: recorded` need at least one evidence reference.
`recorded` means the value was taken from the athlete's own ordinary recordings,
such as the highest heart rate held for 5 seconds.

The value in effect on a date: among the values known at that time, with the same
quantity, sport, machine, and movement, with `authorship.status: active`, and with
no `environment` or `after`, the one with the latest `effective_date` on or before
the date. A tie is refused. `machine: unknown` never matches. A value with
`environment` or `after` is used only when a plan or an app names it.

### 6.26 `event`

This is an authored record, new in 3.0.0 (D299). It describes a race or
competition.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object |
| `title` | yes | nonempty string |
| `completion_status` | yes | `planned`, `completed`, `skipped`, `did_not_finish`, or `cancelled` |
| `start_date` | yes | calendar date |
| `end_date` | no | calendar date, not before `start_date` |
| `start_at` | no | normalized UTC timestamp |
| `priority` | no | `A`, `B`, or `C` |
| `event_type` | no | nonempty string |
| `segments` | yes | at least one `{ label, sport, machine, machine_details?, distance_m?, expected_duration_s? }` |
| `expected_environment` | no | environment (section 5.8) |
| `key_efforts` | no | array of `{ description, after?, expected_duration_s? }` |
| `description` | no | nonempty string |
| `result_record_ids` | no | workout session or benchmark result UUIDv7s, each once |

`completion_status` records what happened at the event. `authorship.status`
records whether the record is in effect. Segment labels match the result's segment
labels, so plan and result line up. A sport's own details go in its extension,
which may sit on the event.

### 6.27 `approval`

This is an authored record, new in 3.0.0 (D293). It lists the exact record versions
a coach or the athlete approved.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object. The author is a coach or the athlete. `status` is `active` or `cancelled` |
| `subjects` | yes | at least one `{ record_id, revision }`, each once. Each names an authored record other than an approval |
| `note` | no | nonempty string |

An approval covers only the versions it names. A new version of a subject is not
approved until approved again. Withdrawing an approval saves a new revision with
`status: cancelled`. Erasing a subject erases its approvals. An agent or a tool
cannot author an approval.

### 6.28 `calculation_result`

This is an authored record, new in 3.0.0 (D308). It saves one calculation result,
only when someone asks, after a preview.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object. Evidence lists every record and revision the calculation read, at least one |
| `calculation` | yes | nonempty string: the calculation's name |
| `method` | yes | nonempty string: the operation name (D230) |
| `method_file_sha256` | no | SHA-256 of the calculation file that ran |
| `parameters` | yes, may be empty | array of `{ name, value }`, every setting the method used, each name once |
| `period_start`, `period_end` | no | calendar dates, end not before start |
| `results` | yes | at least one `{ name, value, unit }` |
| `note` | no | nonempty string |

A saved result does not change when its inputs change. A stale result is visible
through its evidence, which names the exact revisions it read.

`ath apply <calculation> --save` previews the result a run would save, and `--save
--yes` saves it, with every number in the run's result as a `{ name, value, unit }`
and every record it read as evidence. A true or false label is saved as 1 or 0
with unit `boolean`.

### 6.29 `device_recording`

This is a measured record, new in 3.0.0 (D305). It is one device's recording of one
quantity, such as one power meter's power for one ride. A route is its own
recording, so it can be erased without touching power.

In addition to the measured fields:

| Data field | Required | Type |
|---|---|---|
| `quantity` | yes | `heart_rate`, `power`, `cadence`, `speed`, `distance`, `altitude`, `temperature`, or `position` |
| `unit` | yes | bpm, W, rpm or steps/min or strokes/min for cadence, m/s, m, m, °C, or deg for position |
| `reading_kind` | yes | `instant`, `interval_total`, `interval_held`, or `counter` (a running total since the start, such as distance) |
| `start_at` | yes | the instant offset 0 stands for |
| `end_at` | yes | the last instant a reading covers |
| `input_start_timestamp` | yes | input timestamp receipt |
| `window_ms` | yes | the length of every block window, 1 to 3,600,000 ms |
| `reading_count` | yes | the number of readings, the sum of the blocks' counts |
| `workout_session_id` | no | the workout it belongs to |
| `source_device_id` | no | the device that recorded it |
| `computed_by_source` | no | true when the source worked the values out instead of measuring them |
| `pauses` | no | array of `{ start_offset_ms, end_offset_ms }`: timer stops |
| `blocks` | yes | array of `{ window_index, part, version, reading_count, first_offset_ms, last_offset_ms, sha256 }`, in window and part order |

The readings are not in the record's data. They are stored in blocks (section
7.2), each covering a fixed window of `window_ms` counted from `start_at`. `ath`
chooses the window once for each recording so a normal window holds about 300
readings. A window with more than 2,000 readings or 256 KiB of readings splits into
parts; its neighbours do not change. An empty window has no block. `blocks` lists
the blocks of the revision: `version` is the revision that wrote each one, and
`sha256` is the SHA-256 of its stored readings. A correction writes new versions of
the changed blocks only, and every earlier revision keeps the blocks it used.

A reading has an offset in milliseconds from `start_at`, a value, and, for an
interval reading, a duration. A position value is `[latitude, longitude]` in
degrees. Readings with the same offset keep their order. A measured zero is a
reading with the value 0, a gap is the absence of readings, and a timer stop is a
pause; the three stay distinct.

A GPS route is a `position` recording linked to its workout, whatever imported it
(D349). When the route's points have altitude, speed, or distance, each becomes its
own recording: `altitude` in m, `speed` in m/s, and `distance` in m as a `counter`.
Each reading keeps its point's instant. The recording's `input_start_timestamp`
keeps the time text and UTC offset its first point's source wrote. Where the offset
changes inside one route, each offset gets recordings of its own, so every point
keeps its offset. An import key of a route recording is its workout's key with
`:recording:position` (or `:recording:altitude`, and so on) for a file-keyed route,
or `["device_recording", source, "position", workout start]` for Apple Health; a
later offset adds `:2`, `:3`, and so on to the name. Other values a source sends for
a point, such as course and accuracy, are not recording quantities; an import
counts them as left out.

Erasing a workout erases its recordings. Erasing a route recording erases the
results built from it and leaves the other recordings. When a workout that stays
holds a route inside any revision, from before 3.0.0 or from before its route moved
at migration step 10, the erasure preview names it under `also_holding_locations`.

Who may write the new types: a coach may author `intensity_reference`, `event`,
and `approval` records, as well as `coaching_note`, `training_plan`, and
`planned_session` records (D255, 3.0.0 spec section 4.12). A package that declares
a version before 3.0.0 cannot contain a record of a 3.0.0 type.

### 6.30 `nutrition_target`

This is an authored record, new in 3.3.0 (D371). It is one daily amount of one
nutrient that the athlete aims for, from a date.

| Data field | Required | Type |
|---|---|---|
| `authorship` | yes | authorship object; the author is the athlete or a coach |
| `nutrient_name` | yes | nonempty string, in the words nutrition entries use, such as `energy` or `protein` |
| `amount` | yes | number more than 0, the daily amount in `unit` |
| `unit` | yes | nonempty string, such as `kcal` or `g` |
| `effective_date` | yes | calendar date the target takes effect |
| `note` | no | nonempty string: the author's comment |

`nutrient_name`, `amount`, and `unit` use the words of a nutrition entry's nutrients
(section 6.12), so an app compares what was eaten with the target directly. An agent
or a tool cannot author a target. A coach may author one and change or withdraw it
(D347).

A new target from a later date is a new record with that `effective_date`; the earlier
target stays as it was. Correcting a target saves a new revision of the same record,
and every earlier revision is kept. The target in effect for a nutrient on a day is
the active one with the latest `effective_date` on or before that day. When the
athlete and a coach both have such a target for one nutrient and day, both stay, each
with its author. A package that
declares a version before 3.3.0 cannot contain a `nutrition_target`, an `equipment`,
a `training_schedule`, or a profile `nutrition`.

## 7. SQLite encoding

### 7.1 Database metadata

`database_metadata` is the sole format metadata table:

| Column | Meaning |
|---|---|
| `application_marker` | `ATH1` |
| `sql_schema_version` | Positive SQL migration version |
| `athleticstandard_version` | `3.3.0` |
| `database_id` | Stable UUIDv7 database ID |
| `created_at` | Database creation timestamp |

`database_state.current_revision` stores the database-wide revision.

A local file uses SQLite application ID `0x41544831` and mirrors the SQL schema
version into `PRAGMA user_version`. `database_metadata` remains authoritative for
adapters that cannot use local file header values.

Every local connection enables:

```sql
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```

Local files use WAL mode. Every athlete-data write uses one transaction.

### 7.2 Generic record tables

`records` stores `record_id`, `record_type`, `current_revision`, `created_at`, and
`is_deleted`. From SQL schema step 8, `record_type` refers to a row of
`record_types`, which lists every record type of the version (D292). The database
no longer refuses an unlisted type with a CHECK constraint, so `ath check` compares
the rows of `record_types` with the version's list.

`record_revisions` stores every complete revision as `record_json`, with its type,
number, prior revision, knowledge time, knowledge-time basis, and change actor.

`record_deletions`, `record_erasure_markers`, and `record_import_keys` encode the
lifecycle objects from section 4.

The current typed tables are:

| Record type | SQLite table |
|---|---|
| `athlete_profile` | `athlete_profile` |
| `source` | `sources` |
| `source_device` | `source_devices` |
| `point_measurement` | `point_measurements` |
| `measurement_sample` | `measurement_samples` |
| `sleep_session` | `sleep_sessions` |
| `workout_session` | `workout_sessions` |
| `benchmark_result` | `benchmark_results` |
| `provider_summary` | `provider_summaries` |
| `provider_score` | `provider_scores` |
| `athlete_report` | `athlete_reports` |
| `nutrition_entry` | `nutrition_entries` |
| `attachment` | `attachments` |
| `benchmark_definition` | `benchmark_definitions` |
| `prediction` | `predictions` |
| `prediction_result_link` | `prediction_result_links` |
| `prediction_grade` | `prediction_grades` |
| `prediction_error_analysis` | `prediction_error_analyses` |
| `training_plan` | `training_plans` |
| `planned_session` | `planned_sessions` |
| `coaching_note` | `coaching_notes` |
| `saved_training_review` | `saved_training_reviews` |
| `goal` | `goals` |
| `nutrition_model_interpretation` | `nutrition_model_interpretations` |
| `intensity_reference` | `intensity_references` |
| `event` | `events` |
| `approval` | `approvals` |
| `calculation_result` | `calculation_results` |

Each typed table stores indexed fields in named columns and the complete current
logical `data` object in `data_json`. The typed row and latest revision are updated
in the same transaction.

Ordered nested values use child tables:

- `point_measurement_calculations`
- `point_measurement_calculation_inputs`
- `workout_session_segments`
- `benchmark_result_segments`
- `provider_reporting_periods`
- `reported_nutrition_items`
- `record_attachment_links`
- `authored_record_evidence`
- `prediction_error_causes`
- `planned_session_blocks`
- `event_segments` (from SQL schema step 8)
- `calculation_result_values` (from SQL schema step 8)
- `record_links` (from SQL schema step 8)
- `device_recording_blocks` (from SQL schema step 8)

`device_recording_blocks` holds every version of every block of every recording:
`recording_id`, `window_index`, `part`, `valid_from_revision` (the revision that
wrote it), `valid_to_revision` (the revision that replaced or removed it, or null
for a current block), `quantity`, `first_ms` and `last_ms` (the instants of its
first and last reading, in milliseconds since 1970), `reading_count`, `sha256`, and
`readings_json` (`{ "offsets_ms": [...], "values": [...], "durations_ms": [...] }`).
A block version never changes after it is written, except that
`valid_to_revision` is set once. Unlike the other child tables, it keeps history.

A block spans at most one window, and a window is at most 3,600,000 ms long. So the
current blocks that hold a reading between `t0` and `t1` are:

```sql
SELECT recording_id, readings_json FROM device_recording_blocks
WHERE quantity = ? AND valid_to_revision IS NULL
  AND first_ms BETWEEN ?t0 - 3600000 AND ?t1 AND last_ms >= ?t0;
```

This seeks the index `device_recording_blocks_current_idx` and reads only those
blocks. The view `sql_v8_current_recording_readings` gives one row per current
reading, for a reader that filters by recording.

`record_links` holds the references a record makes to other records from inside its
data: the versions an approval names (`approval_subject`), an event's results
(`event_result`), a target pinned to one intensity reference (`target_reference`),
and the threshold an `after` value counts work from (`after_threshold`). Its columns
are `owner_record_id`, `link_order`, `link_role`, `linked_record_id`, and
`linked_revision`, which is null when the reference names a record and not one
revision. A write checks that each link names a record of the kind its role allows.
Erasure follows these links.

Step 8 also adds nullable columns where readers filter on a new field:
`goals.event_id`, `training_plans.event_id`, `athlete_reports.first_report_id`,
`sport` and `machine` on `workout_sessions` and `planned_sessions`, and
`workout_sessions.original_file_sha256`, the `original_file.sha256` an import uses
to find a renamed copy of a file it already read.

These child rows belong to their parent record state. They do not get independent
record IDs. Correcting one creates a revision of the parent.

Foreign keys cover sources, exact evidence revisions, benchmark definitions,
prediction-result links, grades, attachments, plans, nutrition interpretations,
and workout completion links. Measured rows require a source foreign key.
Athlete-report and nutrition tables have no source column.

### 7.3 Internal tables

Internal tables hold program state, not athlete records. A JSON package never
includes them, and direct SQL writers must not write them. `spec/sql/contract.json`
lists them under `internal_tables`, with a note for each.

| Table | Since | Holds |
|---|---|---|
| `internal_pending_file_operations` | step 5 | Attachment file work that a SQL transaction cannot include |
| `internal_change_log` | step 7 | One row for each record revision, deletion, and erasure, with the database revision that committed it |
| `internal_write_receipts` | step 7 | One row for each write request a host accepted, with a keyed digest of the request and its result |
| `internal_access_state` | step 7 | One row with the access epoch, which revoking a host grant raises |
| `internal_replication_log` | step 7 | In a database a host keeps on a remote server: the changeset of each committed write, so other working copies can catch up. Empty on a local file |

Triggers fill `internal_change_log` in the same transaction as the change, so a
direct SQL writer that follows the published recipes is included. A row names the
record ID, the record revision (0 for an erasure), and the kind of change. It holds
no health value and has no foreign key. An erasure removes the record's earlier rows
and leaves one erasure row, so the log keeps no more about an erased record than its
marker does (section 4.5). A restore into an empty database starts a new log. `internal_write_receipts` holds no request body.
A database that never connects to a host keeps an empty receipt table and an access
epoch of 0.

`internal_replication_log` holds earlier row values, so a trigger deletes every row
when any record is erased. A host that finds a gap in the log rebuilds its working
copy instead of catching up.

## 8. Portable JSON package

An export directory may contain:

```text
athlete.ath.json
series/
  <source-id>-<quantity>-000001.ath-series.json
attachments/
  <stored attachment files>
recordings/
  <recording-id>.ath-recording.json
export-manifest.json
```

The `series/`, `attachments/`, and `recordings/` directories are present only when
needed. One
source and quantity can occupy several numbered files. Import finds them through
`measurement_series_files`.

### 8.1 `athlete.ath.json`

The main document has:

| Field | Type |
|---|---|
| `athleticstandard_version` | literal `1.0.0` |
| `database_id` | UUIDv7 |
| `database_revision` | nonnegative integer |
| `records` | every current non-sample record envelope |
| `record_revisions` | every retained non-sample revision |
| `record_deletions` | deletion objects for non-sample records |
| `record_erasure_markers` | all value-free erasure markers |
| `record_import_keys` | import keys for non-sample records |
| `measurement_series_files` | generated series file references |

A generated series file reference has:

| Field | Type |
|---|---|
| `file` | safe relative package path |
| `sha256` | lowercase SHA-256 |
| `source_id` | source UUIDv7 |
| `quantity` | sample quantity |
| `start_at`, `end_at` | normalized UTC bounds |
| `sample_count` | nonnegative integer |
| `revision_count` | nonnegative integer |
| `deletion_count` | nonnegative integer |
| `import_key_count` | nonnegative integer |

### 8.2 Generated measurement-series files

Each series file holds samples for one current source and quantity. A large group
is split across numbered files named
`<source-id>-<quantity>-000001.ath-series.json` and so on. Readers find the files
through `measurement_series_files`. Each file has:

| Field | Type |
|---|---|
| `athleticstandard_version` | literal `1.0.0` |
| `source_id` | source UUIDv7 |
| `quantity` | sample quantity |
| `start_at`, `end_at` | normalized UTC bounds |
| `records` | current `measurement_sample` envelopes |
| `record_revisions` | all retained revisions for those samples |
| `record_deletions` | their deletion objects |
| `record_import_keys` | their provider import keys |

All revisions of a sample stay in the file chosen by its current source, quantity,
and time. Erasure markers stay in the main document because an erased sample no
longer has source, quantity, or time values.

### 8.2a Device recording files

From 3.0.0, each `device_recording` has one file,
`recordings/<recording-id>.ath-recording.json`, with exactly three fields:
`athleticstandard_version` (3.0.0 or later), `recording_id`, and `blocks`. Each
block has `window_index`, `part`, `valid_from_revision`, `valid_to_revision` (a
revision or null), `reading_count`, `sha256`, and `readings_json`, the stored text
of its readings. The file holds every version of every block. The manifest lists
each file with its hash.

An import refuses a recording file that is missing or not in the manifest, a block
whose readings do not match its `sha256` or count, a revision that names a block
the file does not hold at that revision, and a block that no revision uses. Nothing
is written before the whole package passes.

### 8.3 Attachments

Every current non-deleted attachment record must have matching bytes in the
package. Export fails when the byte count or SHA-256 does not match. Attachment
files are listed in the manifest.

### 8.4 `export-manifest.json`

The manifest has:

| Field | Type |
|---|---|
| `athleticstandard_version` | literal `1.0.0` |
| `source_database_id` | UUIDv7 |
| `database_revision` | nonnegative integer |
| `exported_at` | optional normalized UTC timestamp |
| `files` | file entries |
| `record_counts` | one count entry per record type |
| `erasure_marker_count` | nonnegative integer |
| `partial` | optional `true` |

Each file entry contains `file`, `sha256`, and `byte_count`.

Each record count contains `record_type`, `current_record_count`,
`revision_count`, `deletion_count`, and `import_key_count`.

The manifest is written last. Its `files` array lists every other exported package
file, not the manifest itself. `exported_at` is absent by default. The reference
writer uses UTF-8, two-space indentation, sorted object keys, stable array ordering,
and one final newline. Two exports of the same database revision with the same
explicit options are byte-identical.

`partial: true` marks a package that holds only some records of its database, each
with its complete history, as a sync sends them (D313). Its counts cover only those
records. It merges only into the database named by `source_database_id`. It never
restores an empty database.

### 8.5 Complete history rules

A complete package includes every revision from 1 through each current record's
`current_revision`. The latest revision data equals the current record data.

Validation refuses:

- missing or duplicate current records;
- missing, duplicate, or broken revision chains;
- a revision whose type differs from its current record;
- a deletion without its retained current record;
- disagreement between `is_deleted` and the deletion object;
- an import key without its current record;
- one import key resolving to two records;
- an erasure marker whose record still exists;
- duplicate or unsafe package paths;
- a coach author or actor on a record type a coach cannot write, or as `deleted_by`;
- a coach author or actor in a package that declares a version before 2.1.3.

The generated JSON Schemas give exhaustive object validation:

- [`schema/2.1.3/athleticstandard.schema.json`](schema/2.1.3/athleticstandard.schema.json)
- [`schema/2.1.3/measurement-series.schema.json`](schema/2.1.3/measurement-series.schema.json)
- [`schema/2.1.3/export-manifest.schema.json`](schema/2.1.3/export-manifest.schema.json)

The published 2.0.0, 2.1.0, 2.1.1, and 2.1.2 schemas stay in
[`schema/2.0.0/`](schema/2.0.0/), [`schema/2.1.0/`](schema/2.1.0/),
[`schema/2.1.1/`](schema/2.1.1/), and [`schema/2.1.2/`](schema/2.1.2/). A schema checks
structure only. It cannot show that a package's history or relationships are valid;
the import checks those.

## 9. Source separation and the two-tier wall

The two-tier wall is structural. Measured records require `source_id`.
`athlete_report` and `nutrition_entry` cannot contain it.

Authored records are a third class. They name an author and exact evidence. They are
not measurements and are not athlete reports.

A coach writes authored advice, like an agent. A coach can author or change only
coaching notes, training plans, planned sessions, intensity references, events,
approvals, and nutrition targets, so a coach is never the author or actor of a
measured record or an athlete report. The athlete profile's equipment, schedule, and
food needs are the athlete's own statements and have no source (D370).

Calculations remain separate by quantity and source unless the operation explicitly
compares sources. Device baselines exclude `manual` sources. RMSSD and SDNN never
share a calculation. Temperature quantities and activity-specific distances also
remain separate.

Provider scores and source-reported summaries are retained as facts reported by a
source. They do not replace the samples that support another question.

### 9.1 Data categories and sharing

From 3.2.0, every part of a record belongs to a data category (D339, D340). The
categories, their default sharing levels, and where each field, quantity, report
type, summary name, score name, and supplied-field key belongs are listed in
[the data categories pages](https://ath.fit/docs/reference/format/data-categories), which are generated
from `core/src/access/` into `docs/reference/format/data-categories/`. The owner always sees the whole record. A coach, an app, or a
service sees only what one filter in the core allows:

- A part is classified by its record type, its field, and, where a field holds names,
  by the name. Anything the table does not name is unclassified and never shared.
- Free text is `personal_notes` unless the table names the field as an exception. A
  record whose only content is free text is personal notes as a whole (D342).
- A derived record, such as a saved calculation, a prediction, a review, or an
  approval, needs every input's category (D341).
- A link to a record the recipient cannot see is left out. A filtered record can
  therefore lack a field the full record requires.
- `account_identity` (emails, provider account IDs, serial numbers, other people's
  names) is never shared.

The record itself stores no permission. Permissions are kept by whoever shares the
record: `ath-host` keeps them in its directory (see
[Share with coaches and apps](https://ath.fit/docs/developers/host/share-with-coaches-and-apps)), and `ath export --share` takes them
from an access file (D362).

## 9a. References to records

A reference from outside a record names three things: the database ID, the record
ID, and the revision (D311). Its text form is
`athleticstandard:<database_id>/<record_id>@<revision>`. Inside a record a reference
stays `{ record_id, revision }`. Nothing enforces a reference across databases, so
`ath lookup` answers one of:

| Answer | Meaning |
|---|---|
| `available` | The revision is the record's current one. |
| `changed_since` | A later revision exists; the referenced revision is kept. |
| `deleted` | The record was deleted; its revisions are kept. |
| `erased` | The record was erased; only a marker without values is left. |
| `not_found` | This database has no such record, or no such revision of it. |
| `wrong_database` | The reference names another database. |

## 10. Import, export, and restore behavior

Provider and package imports preview before writing. `--yes` applies a
conflict-free preview in one transaction. `--json` may return the preview, but it
never acts as confirmation.

A v1 package import:

- preserves record IDs, creation times, revisions, knowledge times, import keys,
  and erasure markers;
- refuses unknown fields and records it cannot represent;
- does not delete a local record merely because the package omits it;
- accepts a `2.0.0`, `2.1.0`, `2.1.1`, `2.1.2`, `2.1.3`, `3.0.0`, `3.1.0`, `3.2.0`, or `3.3.0` package;
- moves the `route` of each current workout into recordings after the restore or
  merge, in the same transaction (D350);
- refuses prerelease Athletic Standard versions below `1.0.0`.

A FIT activity file (3.0.0) becomes one workout per session. The workout gets
`sport` and `machine` from the session's sport and sub-sport, the device's totals
under the standard summary names, one segment per lap, the weather as
`environment`, and `original_file`. Each quantity the file's records hold becomes a
`device_recording` linked to the workout: heart rate, position, power, cadence,
speed, distance, altitude, and temperature. A reserved FIT value is a gap, a stored
zero stays a zero, and a timer stop is a pause. Running and walking cadence is
doubled to steps per minute. A developer field fills a standard field only when it
says which one it stands for. The device's zone settings become `intensity_reference`
records with `basis: device`, authored by `ath`, only when the device's own value
changed (D303); a session's zone record wins over the file's zone settings, which
win over the session's threshold power (D323). A device's maximum heart rate setting
is not saved over a maximum from a test, the recordings, or a person (D321). A file
whose fingerprint is already stored under another name is left out with the stored
record's ID.

Every provider import fills a workout's `sport` and `machine` from the source's
label, with `field_basis.machine: source`; an `unknown` machine then takes the
athlete's saved default for the sport, with `field_basis.machine:
preference_default` (D297). An Apple Health workout also gains `environment` from
its indoor flag and the weather, and its `WorkoutStatistics` totals; its cycling
power, cadence, and speed become device recordings, and Apple's cycling threshold
power estimate an `intensity_reference` with `basis: device`. A WHOOP journal "yes"
to feeling sick is an `illness` report, and a "yes" to an injury or pain question an
`injury` report (D310). A Strava row's original FIT upload is read as a FIT file
whose readings join the row's workout.

An empty destination at database revision zero adopts the package database ID and
exact database revision. A nonempty destination may merge only a package with the
same database ID. A different database ID is refused.

One stable read transaction captures an export database revision. The package
contains athlete-owned records and permitted attachments. It excludes gateway keys,
connector grants, model preferences, unsaved backtest reports, accounts, billing,
and service operations.

## 11. Delete and erase

`ath delete` is normal deletion. It writes a deletion object and keeps record values
and revisions.

`ath erase` is privacy erasure. It previews the named record, linked dependents, and
attachments. Non-interactive use requires `--yes` and
`--confirm-erasure <record-id>`.

Erasure removes current values, value-bearing revisions, samples, dependent derived
records, and attachment files. It may leave only value-free erasure markers.

Erasure cannot promise removal from an earlier export, backup, filesystem snapshot,
SQLite journal, or storage-device history.

## 12. Security and integrity

The SQLite database and attachments contain sensitive health and training data.
Athletic Standard does not provide application-level encryption. Use
operating-system disk encryption. Anyone who can read the files can read the
athlete record.

A conforming implementation must:

- create databases, attachments, temporary files, and exports with owner-only
  permissions where supported;
- refuse to write health data through symbolic links;
- warn about existing paths readable by other local users;
- refuse a database directory writable by other local users;
- treat packages, provider exports, archives, attachments, photos, and existing
  databases as untrusted input;
- reject archive traversal, absolute archive paths, links, mismatched file types,
  unsupported images, and size-limit violations;
- use parameterized SQL and transactions;
- check SQLite integrity, foreign keys, schema versions, record rules, the
  two-tier wall, exact evidence, and attachment hashes.

The reference CLI applies these input limits:

- 512 MiB and 128 nested object or array levels for one package JSON file;
- 10,000 generated series files and 100 million current-record, revision,
  deletion, and import-key objects in one package;
- 100,000 entries, 16 GiB for one expanded entry, and 64 GiB expanded in one
  provider archive;
- a 1,000:1 maximum archive expansion ratio;
- 64 MiB for a provider CSV, route, or ECG file read into memory;
- 25 MiB for one directly logged attachment.

Large Apple Health XML remains streamed. A limit refusal writes no athlete data.

Do not copy an open WAL database as a backup. Use `ath export` or SQLite's online
backup operation. A closed, checkpointed database may be copied.

## 13. Version behavior

The program, the record, and the database use one version, `3.3.0` (D152, D184,
D208, D290, D369). The portable document, generated series files, export manifest,
and live database metadata all carry that version. A patch release changes the
software version only, so after a patch the program's version can be higher than the
record's (D366).

The version number says what kind of change a release makes (D290):

- **Patch:** fixes only. The format does not change.
- **Minor:** additions only. All existing data stays valid. New optional fields,
  new record types, new values in a list, and new tables are minor changes.
- **Major:** something existing data or programs relied on changes or goes away,
  such as removing or refusing a field, renaming, or changing a unit or a meaning.

Versions 2.1.2 and 2.1.3 were released under the earlier rule, which named only
optional fields, and are recorded exceptions to it (D227, D254). Version 3.0.0 is
major because new writes refuse two workout fields (D301). Every 2.x record that
does not use them stays valid 3.0.0 data. Version 3.1.0 is minor: it adds the library
for iPhone and Android apps and changes no record field, so all 3.0.0 data stays valid
3.1.0 data (D334). Version 3.2.0 is minor too: it removes and refuses nothing, so all
3.1.0 data stays valid 3.2.0 data (D337). Version 3.2.1 is a patch: it fixes how the
Android library is packaged and keeps the record format at 3.2.0 (D366, D367). It has
no migration step, so a 3.2.0 database opens in 3.2.1 with no upgrade, and a database
3.2.1 creates opens in 3.2.0. Version 3.3.0 is minor: it adds optional profile fields
and one record type and removes nothing, so all 3.2.0 data stays valid 3.3.0 data
(D369).

`ath migrate` moves a `2.0.0`, `2.1.0`, `2.1.1`, `2.1.2`, `2.1.3`, `3.0.0`, `3.1.0`,
or `3.2.0` database to `3.3.0`. Step 10 moves the route of each current, not deleted
workout into recordings and saves a new workout revision without `route` (D350);
step 11 adds the `nutrition_target` record type and its table (D369); every other
record stays as it is. Software before 2.1.1 refuses a
database at SQL schema step 5, software before 2.1.2 refuses one at step 6, software
before 2.1.3 refuses one at step 7, software before 3.0.0 refuses one at step 8,
software before 3.1.0 refuses one at step 9, software before 3.2.0 refuses one at
step 10, and software before 3.3.0 refuses one at step 11.

Normative package and record data objects are strict. Unknown fields are rejected.
The v1 importer refuses Athletic Standard `0.x` documents without modifying them.
