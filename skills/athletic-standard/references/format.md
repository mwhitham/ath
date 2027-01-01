# Athletic Standard v1 format

The live record is `athlete.ath.sqlite`. SQLite holds dense samples, current
records, complete revision history, normal deletions, value-free erasure markers,
and provider import keys.

JSON exists only as an explicit complete export or import package. It is not a live
copy and does not stay synchronized.

The full public field reference is `SPEC.md`. Exhaustive generated schemas are in
`schema/3.3.0/`.

## Common record fields

A current logical record is:

```json
{
  "record_id": "<lowercase UUIDv7>",
  "record_type": "<one of 30 types>",
  "created_at": "2026-10-13T04:00:00.000Z",
  "current_revision": 1,
  "is_deleted": false,
  "data": {}
}
```

A retained revision has `record_id`, `record_type`, `revision`,
`previous_revision`, `became_known_at`, `became_known_at_basis`, `changed_by`, and
the complete typed `data` object.

Evidence uses an exact record revision:

```json
{ "record_id": "<UUIDv7>", "revision": 1 }
```

Corrections keep the stable ID and add a revision. Links use stable IDs, not
timestamps.

## Record classes

Measured records require `source_id`:

- `point_measurement`
- `measurement_sample`
- `sleep_session`
- `workout_session`
- `benchmark_result`
- `provider_summary`
- `provider_score`

A `manual` source labels a hand-entered measurement or result. It does not count as
device evidence.

Athlete reports have no source field:

- `athlete_report`
- `nutrition_entry`

Authored records carry `authorship`, with author, time, ordered evidence,
`content_version`, and status:

- `benchmark_definition`
- `prediction`
- `prediction_grade`
- `prediction_error_analysis`
- `training_plan`
- `planned_session`
- `coaching_note`
- `saved_training_review`
- `goal`
- `nutrition_model_interpretation`
- `intensity_reference`, `event`, `approval`, and `calculation_result` (3.0.0)
- `nutrition_target` (3.3.0)

`prediction_result_link` carries its own creator, exact prediction and result
revisions, link time, content version, and status.

An author or a revision's `changed_by` is the athlete, an agent, a tool, or, since
2.1.3, a coach:

```json
{ "author_type": "coach", "coach": "<name when written>", "coach_id": "<lowercase UUID>" }
```

A host assigns `coach_id`. A coach can author and change only `coaching_note`,
`training_plan`, `planned_session`, `intensity_reference`, `event`, `approval`, and
`nutrition_target` records, and cannot delete a record. A package with a coach author
declares 2.1.3 or later.

The remaining records are `athlete_profile`, `source`, `source_device`, and
`attachment`.

## The 30 record types

| Type | Main `data` fields |
|---|---|
| `athlete_profile` | `name`, `birth_year`, `sex`, `display_units`, `default_time_zone`, `preferences` (3.0.0), and the athlete's `equipment`, `training_schedule`, and food needs in `nutrition` (3.3.0) |
| `source` | `source_type`, `data_writer`, `data_route`, optional vendor, sensor, detail |
| `source_device` | `source_id`, device description, coverage dates, accepted count |
| `point_measurement` | measured fields, `quantity`, optional `recorded_at`, input timestamp receipt, source value, optional calculations |
| `measurement_sample` | measured fields, `quantity`, `recorded_at`, input timestamp receipt, source value, optional duration and reconstruction receipt |
| `sleep_session` | measured fields, start/end and input receipts, source summaries |
| `workout_session` | measured fields, start/end and input receipts, activity, name, description, text result, heart-rate samples (the retired maximum and resting heart-rate fields are refused on new writes from 3.0.0), strength sets (with `movement` and `load_basis` since 2.1.2), source summaries, optional segments; an older `route` stays valid, and from 3.2.0 `ath` moves it into a position recording |
| `benchmark_result` | measured fields, benchmark ID, time receipt, score, scaling, optional workout ID and segments |
| `provider_summary` | measured fields, summary type, source value, instant or provider period |
| `provider_score` | measured fields, metric, source value, scale, instant or provider period |
| `athlete_report` | report type (`sleep_quality`, `soreness`, `stress`, `mood`, `energy`, `note`, `session_effort`), report time receipt, text/voice/photo route, optional rating with scale, region, note, duration, attachments, and `workout_session_id` (2.1.2) |
| `nutrition_entry` | report time receipt, route, athlete description, reported items, attachments |
| `attachment` | file name, media type, byte count, SHA-256, optional description |
| `benchmark_definition` | authorship, key, kind, score type, definition, optional tags |
| `prediction` | authorship, benchmark ID, predicted score and range, confidence, reasoning |
| `prediction_result_link` | exact prediction and result revisions, creator, link time, version, status |
| `prediction_grade` | authorship, exact link revision, error values, range result, copied scores |
| `prediction_error_analysis` | authorship, exact grade revision, direction, severity, evidence-backed causes, unexplained flag, lesson |
| `training_plan` | authorship, title, objective, dates |
| `planned_session` | authorship, optional plan ID, schedule, activity, blocks, completion, optional completed workout ID |
| `coaching_note` | authorship, title, note, applicable dates |
| `saved_training_review` | authorship, period, summary, optional recommendations |
| `goal` | authorship, title, description, date, optional benchmark target and score |
| `nutrition_model_interpretation` | authorship, nutrition entry ID, confidence, interpreted items, explanation |
| `intensity_reference` | authorship, quantity, value and its fixed unit, sport and machine (or movement for `one_rep_max`), effective date, basis (`test`, `model`, `device`, `set`, `recorded`), method, optional environment and after (3.0.0) |
| `event` | authorship, title, completion status, dates, priority, event type, segments with sport and machine, expected environment, key efforts, result IDs (3.0.0) |
| `approval` | authorship by a coach or the athlete, the exact `{record_id, revision}` subjects approved, note (3.0.0) |
| `calculation_result` | authorship with every record read as evidence, calculation, method, method file hash, parameters, period, results (3.0.0) |
| `device_recording` | measured fields, quantity, unit, reading kind, start and end, window length, reading count, optional workout and device IDs, pauses, and its list of blocks; the readings are in blocks, read with `ath recordings` (3.0.0). A GPS route is a `position` recording linked to its workout, with altitude and speed recordings when the points have them (3.2.0) |
| `nutrition_target` | authorship by the athlete or a coach, nutrient name, daily amount and unit, effective date, optional note (3.3.0) |

## Measured value receipts

Every measured record has:

- `source_id`
- optional `provider_record_id`
- optional `provider_reporting_periods`
- `received_at`
- `received_at_basis`
- optional `supplied_fields`
- optional `field_basis`

`field_basis` says on what basis the values were stored. The software writes it.
It is not a field the source sent. A record written before 2.1.0 has none.

| `field_basis.value` | Meaning |
|---|---|
| `provider` | The writer computed or recorded the value and gives it as its own |
| `provider_or_aggregator` | The provider or a service that passed the data on, such as Open Wearables or Junction, computed it; the record does not say which |
| `hrv_mean_rmssd` | The source documents the field as the mean RMSSD, as Junction does for `average_hrv` |
| `provider_documented_rmssd` | The column says HRV; WHOOP or Oura documents it as RMSSD |
| `calculated_on_import` | This software calculated it from the source's own samples |
| `entered_by_hand` | A person entered it, or an agent entered it through `ath log` |

`field_basis.activity_type` is `provider_label` when the writer named the activity,
or `aggregator_normalized` when a service that passed the data on, such as Open
Wearables, chose the word.
`field_basis.route_summaries` is `calculated_on_import` when this software
calculated a workout's elevation gain or kilometre splits from its route: an Apple
route file, or, from 3.2.0, a route's position and altitude readings.

A source value has `standard_value` and `standard_unit`. It also has either
`input_value` or `input_value_missing_reason`, and either `input_unit` or
`input_unit_missing_reason`.

An input timestamp receipt preserves source timestamp and offset text. It also says
what the route documents those values to mean. Normalized instants always use fixed
UTC millisecond text: `YYYY-MM-DDTHH:mm:ss.SSSZ`.

Provider periods remain distinct:

- `whoop_physiological_cycle`
- `oura_activity_day`
- `oura_sleep_day`
- `oura_calendar_day`
- `oura_day_unspecified`
- `apple_activity_summary_day`

A date-only source row stays date-only.

## Measurement units

Point quantities:

| Quantity | Unit |
|---|---|
| `hrv_rmssd`, `hrv_sdnn` | `ms` |
| `resting_heart_rate`, `walking_heart_rate`, `hr_recovery` | `bpm` |
| `respiratory_rate` | `brpm` |
| `oxygen_saturation`, `body_fat_percentage` | `%` |
| `body_weight`, `lean_body_mass` | `kg` |
| `height` | `cm` |
| `vo2_max` | `ml/kg/min` |
| `body_temperature`, `skin_temperature`, `wrist_temperature_sleeping`, `temperature_deviation` | `°C` |
| `blood_pressure_systolic`, `blood_pressure_diastolic` | `mmHg` |

Sample quantities:

| Quantity | Unit |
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

RMSSD and SDNN are different statistics. Never combine them. Temperature quantities,
distance activities, and sources also remain separate.

## Delete and erase

Normal deletion writes `record_id`, `record_revision`, `deleted_at`, and
`deleted_by`. The values and revisions remain.

Privacy erasure removes value-bearing state and stored dependents. It may leave only
`record_id`, `erased_at`, and a fixed `reason_code`. It does not leave health values,
text, source detail, revisions, or attachment hashes.

## Complete package

```text
athlete.ath.json
series/<source-id>-<quantity>-000001.ath-series.json
attachments/<stored files>
export-manifest.json
```

`athlete.ath.json` contains:

- `athleticstandard_version`
- `database_id`
- `database_revision`
- current non-sample `records`
- non-sample `record_revisions`
- non-sample `record_deletions`
- all `record_erasure_markers`
- non-sample `record_import_keys`
- `measurement_series_files` with paths, hashes, bounds, and counts

Each generated series file contains samples for one source and quantity, plus
those samples' complete revisions, normal deletions, and import keys. A large
source-and-quantity group is split across numbered files. Readers find the files
through `measurement_series_files`.

The manifest names the source database and revision. It lists each other package
file's hash and byte count, counts by record type, and the erasure-marker count.
`exported_at` is optional and absent by default.

Exports are deterministic for the same database revision and options. Every
referenced attachment must be present and match its record.

## Security

The database contains sensitive health data. `ath` does not encrypt it. Recommend
operating-system disk encryption. Anyone who can read the database or a package can
read the athlete record.
