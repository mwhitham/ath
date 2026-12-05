# Data categories

This page is generated from `core/src/access/` by `cargo test --test generated`. Do not
edit it by hand.

Every part of a record belongs to one data category. A coach, an app, or a service
sees a part only when its permission includes that category at the part's level
(D338, D339). The owner always sees the whole record. Anything this page does not
name is unclassified and is never shared.

Levels: `status` shows only whether data exists and when it last arrived;
`summary` shows one value per day or per session; `detail` shows every reading. Each
level includes the ones before it. A category whose records have no readings shows the
same records at summary and detail.

## Categories

Default levels for a coach are written summary / detail. "—" means the category has
no such level.

### Training

| Category | Covers | Summary | Detail | What it reveals |
|---|---|---|---|---|
| `completed_workouts` | Workouts without route or free text: laps, sets, sport, machine, device totals, and benchmark definitions and results. | Allowed | — |  |
| `workout_streams` | Every reading during a workout: its device recordings other than position, and its heart-rate samples. | — | Allowed |  |
| `planned_workouts` | Training plans, planned sessions, and approvals. | Allowed | Allowed |  |
| `goals_and_events` | Goals and events. | Allowed | Allowed |  |
| `training_performance` | Intensity references such as thresholds, maximum heart rate, and one-rep maxes; VO2max; best efforts; and predictions with their grades. | Allowed | Allowed |  |
| `training_load` | Load and strain scores, and saved training reviews. | Allowed | Allowed |  |
| `session_feedback` | Effort, soreness, energy, and sleep-quality ratings. | Allowed | — |  |

### Recovery and daily life

| Category | Covers | Summary | Detail | What it reveals |
|---|---|---|---|---|
| `daily_recovery` | Recovery, readiness, stress, and Body Battery scores; nightly SpO2 and breathing averages. | Allowed | Restricted | Readings through the day and night can show illness and how the athlete slept. |
| `daily_sleep` | Sleep sessions, their stages and totals, and sleep scores. | Allowed | — |  |
| `sleep_timeline` | Sleep stage by stage, minute by minute. | — | Restricted | The exact times the athlete was asleep and awake. |
| `daily_heart` | Resting heart rate, daily HRV with RMSSD and SDNN kept apart, heart-rate recovery, and walking heart rate. | Allowed | — |  |
| `continuous_heart` | All-day heart rate and beat intervals outside workouts. | — | Restricted | Heart rate through the whole day shows sleep, stress, and activity outside training. |
| `daily_activity` | Steps, active minutes, energy, floors, distance, and daylight. | Allowed | Restricted | Minute-by-minute activity shows the athlete's daily routine. |
| `temperature` | Skin, wrist, and body temperature and their deviations, and score parts that come only from temperature. | Restricted | Restricted | Temperature can reveal cycle phase, pregnancy, and illness. |

### Body and nutrition

| Category | Covers | Summary | Detail | What it reveals |
|---|---|---|---|---|
| `body_size` | Height and body weight. | Optional | — |  |
| `body_composition` | Body fat, lean mass, and similar. | Optional | — |  |
| `nutrition` | What the athlete ate or drank, and readings of it. | Optional | Optional |  |

### Health

| Category | Covers | Summary | Detail | What it reveals |
|---|---|---|---|---|
| `injury_illness` | Injury and illness reports. | Optional | Optional |  |
| `mood_and_stress_reports` | Mood and stress the athlete reported. | Optional | — |  |
| `blood_pressure` | Blood pressure. | Restricted | Restricted | Blood pressure is medical data. |
| `glucose_metabolic` | Blood glucose and similar. | Restricted | Restricted | Glucose readings can reveal diabetes and diet. |
| `cardiac_medical` | ECG, AFib, rhythm and blood-pressure alerts, and vascular age. | Private | Private | Heart conditions. |
| `respiratory_medical` | Lung function, sleep apnea index, and snoring. | Private | Private | Breathing conditions. |
| `symptoms` | Symptoms. | Private | Private | What the athlete felt when unwell. |
| `mental_health` | State of mind, PHQ-9, GAD-7, and mindfulness. | Private | Private | Mental health. |
| `medications` | Medications, immunizations, inhalers, and insulin. | Private | Private | What medicines the athlete takes. |
| `clinical_records` | Conditions, allergies, procedures, lab and urine tests, blood type, and vision and hearing tests. | Private | Private | Medical history. |
| `mobility_and_falls` | Walking steadiness, speed, step length and asymmetry, and falls. | Private | Private | Changes in how the athlete walks, and falls. |
| `hearing_exposure` | Sound exposure. | Private | Private | Where and how long the athlete was in loud places. |

### Reproductive and sexual health, and substances

| Category | Covers | Summary | Detail | What it reveals |
|---|---|---|---|---|
| `menstrual_cycle` | Menstrual cycle. | Private | Private | Cycle days and symptoms. |
| `pregnancy_and_menopause` | Pregnancy and menopause. | Private | Private | Pregnancy and menopause. |
| `sexual_activity` | Sexual activity. | Private | Private | Sexual activity. |
| `substance_use` | Alcohol, tobacco, and other substances. | Private | Private | Alcohol and other substances. |

### Location, personal, and system

| Category | Covers | Summary | Detail | What it reveals |
|---|---|---|---|---|
| `location` | Routes, position recordings, and time zone names. | Restricted | Restricted | Where the athlete lives, trains, and travels. |
| `environment_exposure` | Altitude and temperature readings that belong to no workout. | Optional | Restricted | Readings through a session can hint at where it took place. |
| `profile_basics` | Name, birth year, sex, units, and sport preferences. | Optional | — |  |
| `personal_notes` | All free text: workout names and descriptions, notes, tags, comments, and journal answers. | Private | Private | Anything the athlete wrote, which can be about anything. |
| `attachments_and_files` | Attachments and original file fingerprints. | Restricted | Restricted | Photos and files can show places and people. |
| `devices_and_connections` | Sources and devices. | Optional | — |  |
| `data_freshness` | When each category last arrived and whether a connection needs attention, with no device names. | Allowed (status) | — |  |
| `account_identity` | Emails, provider account IDs, serial numbers, and other people's names. | Never shared | — |  |
| `raw_sensor_data` | Raw sensor readings beyond the recorded quantities. | — | Private | Raw sensor signals. |
| `coaching_notes` | Coaching notes. A coach always sees their own; other coaches' notes need this category. | Optional | — |  |

## Records

Each record type's main category, and where each of its fields goes. A derived
record also needs every input's category (D340).

### `athlete_profile`

Main category: `profile_basics` summary.

| Field | Where it goes |
|---|---|
| `name` | with the record |
| `birth_year` | with the record |
| `sex` | with the record |
| `display_units` | with the record |
| `default_time_zone` | `location` summary |
| `preferences` | with the record; `communication` is free text |

### `source`

Main category: `devices_and_connections` summary.

| Field | Where it goes |
|---|---|
| `source_type` | with the record |
| `data_writer` | with the record |
| `data_route` | with the record |
| `vendor` | with the record |
| `sensor_type` | with the record |
| `detail` | with the record |
| `supplied_fields` | by key (below) |

### `source_device`

Main category: `devices_and_connections` summary.

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `name` | free text: `personal_notes` |
| `manufacturer` | with the record |
| `model` | with the record |
| `hardware` | with the record |
| `serial_number` | never shared |
| `coverage_start_date` | with the record |
| `coverage_end_date` | with the record |
| `accepted_record_count` | with the record |

### `point_measurement`

Main category: by `quantity` (below).

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `quantity` | with the record |
| `recorded_at` | with the record |
| `input_timestamp` | with the record |
| `value` | with the record |
| `calculations` | with the record |

### `measurement_sample`

Main category: by `quantity` (below).

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `quantity` | with the record |
| `recorded_at` | with the record |
| `input_timestamp` | with the record |
| `value` | with the record |
| `duration_ms` | with the record |
| `timestamp_base_text` | with the record |
| `timestamp_reconstruction_method` | with the record |

### `sleep_session`

Main category: `daily_sleep` summary.

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `start_at` | with the record |
| `end_at` | with the record |
| `input_start_timestamp` | with the record |
| `input_end_timestamp` | with the record |
| `source_reported_summaries` | by name (below) |
| `asleep_seconds` | with the record |
| `in_bed_seconds` | with the record |
| `interruptions` | with the record |
| `stage_minutes` | with the record |

### `workout_session`

Main category: `completed_workouts` summary.

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `start_at` | with the record |
| `end_at` | with the record |
| `input_start_timestamp` | with the record |
| `input_end_timestamp` | with the record |
| `activity_type` | with the record |
| `name` | free text: `personal_notes` |
| `description` | free text: `personal_notes` |
| `text_result` | free text: `personal_notes` |
| `maximum_heart_rate_bpm` | `training_performance` summary |
| `resting_heart_rate_bpm` | `daily_heart` summary |
| `heart_rate_samples` | `workout_streams` detail |
| `sets` | with the record |
| `route` | `location` detail |
| `source_reported_summaries` | by name (below) |
| `segments` | with the record; summaries by name |
| `sport` | with the record |
| `machine` | with the record |
| `machine_details` | with the record |
| `environment` | with the record |
| `original_file` | with the record |

### `benchmark_result`

Main category: `completed_workouts` summary.

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `benchmark_definition_id` | a link: kept when the linked record is visible |
| `recorded_at` | with the record |
| `input_timestamp` | with the record |
| `score` | with the record |
| `input_score_text` | with the record |
| `scaling` | with the record |
| `workout_session_id` | a link: kept when the linked record is visible |
| `segments` | with the record |

### `provider_summary`

Main category: by `summary_type` (below).

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `summary_type` | with the record |
| `value` | with the record |
| `recorded_at` | with the record |
| `input_timestamp` | with the record |

### `provider_score`

Main category: by `metric` (below).

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `metric` | with the record |
| `value` | with the record |
| `scale` | with the record |
| `recorded_at` | with the record |
| `input_timestamp` | with the record |

### `athlete_report`

Main category: by `report_type` (below); only a note: `personal_notes`.

| Field | Where it goes |
|---|---|
| `report_type` | with the record |
| `reported_at` | with the record |
| `input_reported_at` | with the record |
| `reported_via` | with the record |
| `rating` | with the record |
| `rating_scale` | with the record |
| `body_region` | with the record |
| `note` | free text: `personal_notes` |
| `duration_seconds` | with the record |
| `attachment_ids` | links: each kept when the linked record is visible |
| `workout_session_id` | a link: kept when the linked record is visible |
| `side` | with the record |
| `onset` | with the record |
| `onset_date` | with the record |
| `problem_status` | with the record |
| `training_impact` | with the record |
| `first_report_id` | a link: kept when the linked record is visible |

### `nutrition_entry`

Main category: `nutrition` summary; no reported items: `personal_notes`.

| Field | Where it goes |
|---|---|
| `reported_at` | with the record |
| `input_reported_at` | with the record |
| `reported_via` | with the record |
| `athlete_description` | free text: `personal_notes` |
| `reported_items` | with the record |
| `attachment_ids` | links: each kept when the linked record is visible |

### `attachment`

Main category: `attachments_and_files` summary.

| Field | Where it goes |
|---|---|
| `file_name` | free text: `personal_notes` |
| `media_type` | with the record |
| `byte_count` | with the record |
| `sha256` | with the record |
| `description` | free text: `personal_notes` |

### `benchmark_definition`

Main category: `completed_workouts` summary.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `benchmark_key` | with the record |
| `benchmark_type` | with the record |
| `score_type` | with the record |
| `definition` | with the record |
| `tags` | with the record |
| `score_duration_s` | with the record |

### `prediction`

Main category: `training_performance` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `benchmark_definition_id` | a link: kept when the linked record is visible |
| `predicted_score` | with the record |
| `predicted_range` | with the record |
| `confidence` | with the record |
| `reasoning` | with the record |

### `prediction_result_link`

Main category: `training_performance` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `prediction` | with the record |
| `benchmark_result` | with the record |
| `created_by` | another person's name is never shared |
| `linked_at` | with the record |
| `content_version` | with the record |
| `status` | with the record |

### `prediction_grade`

Main category: `training_performance` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `prediction_result_link` | with the record |
| `signed_error` | with the record |
| `absolute_error_percentage` | with the record |
| `result_in_predicted_range` | with the record |
| `predicted_score` | with the record |
| `actual_score` | with the record |

### `prediction_error_analysis`

Main category: `training_performance` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `prediction_grade` | with the record |
| `error_direction` | with the record |
| `error_severity` | with the record |
| `causes` | with the record |
| `unexplained` | with the record |
| `lesson` | with the record |

### `training_plan`

Main category: `planned_workouts` summary.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `title` | with the record |
| `objective` | with the record |
| `start_date` | with the record |
| `end_date` | with the record |
| `event_id` | a link: kept when the linked record is visible |

### `planned_session`

Main category: `planned_workouts` summary.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `training_plan_id` | a link: kept when the linked record is visible |
| `title` | with the record |
| `scheduled_date` | with the record |
| `scheduled_start_at` | with the record |
| `activity_type` | with the record |
| `blocks` | with the record |
| `completion_status` | with the record |
| `completed_workout_session_id` | a link: kept when the linked record is visible |
| `sport` | with the record |
| `machine` | with the record |
| `machine_details` | with the record |

### `coaching_note`

Main category: `coaching_notes` summary.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `title` | with the record |
| `note` | with the record |
| `applies_from` | with the record |
| `applies_to` | with the record |

### `saved_training_review`

Main category: `training_load` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `period_start` | with the record |
| `period_end` | with the record |
| `summary` | with the record |
| `recommendations` | with the record |

### `goal`

Main category: `goals_and_events` summary.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `title` | with the record |
| `description` | with the record |
| `target_date` | with the record |
| `target_benchmark_definition_id` | a link: kept when the linked record is visible |
| `target_score` | with the record |
| `event_id` | a link: kept when the linked record is visible |

### `nutrition_model_interpretation`

Main category: `nutrition` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `nutrition_entry_id` | a link: kept when the linked record is visible |
| `confidence` | with the record |
| `interpreted_items` | with the record |
| `explanation` | with the record |

### `intensity_reference`

Main category: `training_performance` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `quantity` | with the record |
| `value` | with the record |
| `unit` | with the record |
| `sport` | with the record |
| `machine` | with the record |
| `machine_details` | with the record |
| `movement` | with the record |
| `effective_date` | with the record |
| `basis` | with the record |
| `method` | with the record |
| `environment` | with the record |
| `after` | with the record |
| `note` | with the record |

### `event`

Main category: `goals_and_events` summary.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `title` | with the record |
| `completion_status` | with the record |
| `start_date` | with the record |
| `end_date` | with the record |
| `start_at` | with the record |
| `priority` | with the record |
| `event_type` | with the record |
| `segments` | with the record |
| `expected_environment` | with the record |
| `key_efforts` | with the record |
| `description` | with the record |
| `result_record_ids` | links: each kept when the linked record is visible |

### `approval`

Main category: `planned_workouts` summary. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `subjects` | with the record |
| `note` | with the record |

### `calculation_result`

Main category: its inputs' categories only. Derived: it also needs every input's category.

| Field | Where it goes |
|---|---|
| `authorship` | with the record; another person's name is never shared |
| `calculation` | with the record |
| `method` | with the record |
| `method_file_sha256` | with the record |
| `parameters` | with the record |
| `period_start` | with the record |
| `period_end` | with the record |
| `results` | with the record |
| `note` | with the record |

### `device_recording`

Main category: by `quantity` and workout link (below).

| Field | Where it goes |
|---|---|
| `source_id` | always kept |
| `provider_record_id` | with the record |
| `provider_reporting_periods` | with the record |
| `received_at` | with the record |
| `received_at_basis` | with the record |
| `supplied_fields` | by key (below) |
| `field_basis` | with the record |
| `quantity` | with the record |
| `unit` | with the record |
| `reading_kind` | with the record |
| `start_at` | with the record |
| `end_at` | with the record |
| `input_start_timestamp` | with the record |
| `window_ms` | with the record |
| `reading_count` | with the record |
| `workout_session_id` | a link: kept when the linked record is visible |
| `source_device_id` | a link: kept when the linked record is visible |
| `computed_by_source` | with the record |
| `pauses` | with the record |
| `blocks` | with the record |

A named time zone (`source_time_zone`) anywhere in a record is `location` summary.
A reference to a record the recipient cannot see is left out.

## Quantities

| Record type | Quantity | Category |
|---|---|---|
| `point_measurement` | `hrv_rmssd` | `daily_heart` summary |
| `point_measurement` | `hrv_sdnn` | `daily_heart` summary |
| `point_measurement` | `resting_heart_rate` | `daily_heart` summary |
| `point_measurement` | `body_weight` | `body_size` summary |
| `point_measurement` | `respiratory_rate` | `daily_recovery` summary |
| `point_measurement` | `vo2_max` | `training_performance` summary |
| `point_measurement` | `hr_recovery` | `daily_heart` summary |
| `point_measurement` | `walking_heart_rate` | `daily_heart` summary |
| `point_measurement` | `oxygen_saturation` | `daily_recovery` summary |
| `point_measurement` | `body_temperature` | `temperature` summary |
| `point_measurement` | `skin_temperature` | `temperature` summary |
| `point_measurement` | `wrist_temperature_sleeping` | `temperature` summary |
| `point_measurement` | `temperature_deviation` | `temperature` summary |
| `point_measurement` | `height` | `body_size` summary |
| `point_measurement` | `lean_body_mass` | `body_composition` summary |
| `point_measurement` | `body_fat_percentage` | `body_composition` summary |
| `point_measurement` | `blood_pressure_systolic` | `blood_pressure` summary |
| `point_measurement` | `blood_pressure_diastolic` | `blood_pressure` summary |
| `measurement_sample` | `heart_rate` | `continuous_heart` detail |
| `measurement_sample` | `hrv_beats` | `continuous_heart` detail |
| `measurement_sample` | `ecg_beats` | `cardiac_medical` detail |
| `measurement_sample` | `hrv_sdnn` | `continuous_heart` detail |
| `measurement_sample` | `respiratory_rate` | `daily_recovery` detail |
| `measurement_sample` | `oxygen_saturation` | `daily_recovery` detail |
| `measurement_sample` | `steps` | `daily_activity` detail |
| `measurement_sample` | `active_energy` | `daily_activity` detail |
| `measurement_sample` | `distance_walking_running` | `daily_activity` detail |
| `measurement_sample` | `distance_cycling` | `daily_activity` detail |
| `measurement_sample` | `distance_swimming` | `daily_activity` detail |
| `measurement_sample` | `running_speed` | `workout_streams` detail |
| `measurement_sample` | `running_power` | `workout_streams` detail |
| `measurement_sample` | `running_stride_length` | `workout_streams` detail |
| `measurement_sample` | `running_vertical_oscillation` | `workout_streams` detail |
| `measurement_sample` | `running_ground_contact_time` | `workout_streams` detail |
| `measurement_sample` | `physical_effort` | `daily_activity` detail |
| `measurement_sample` | `basal_energy` | `daily_activity` detail |
| `measurement_sample` | `exercise_time` | `daily_activity` detail |
| `measurement_sample` | `flights_climbed` | `daily_activity` detail |
| `measurement_sample` | `walking_speed` | `mobility_and_falls` detail |
| `measurement_sample` | `walking_step_length` | `mobility_and_falls` detail |
| `measurement_sample` | `walking_asymmetry_percentage` | `mobility_and_falls` detail |
| `measurement_sample` | `time_in_daylight` | `daily_activity` detail |
| `device_recording` | `heart_rate` | in a workout: `workout_streams` detail; outside a workout: `continuous_heart` detail |
| `device_recording` | `power` | in a workout: `workout_streams` detail; outside a workout: `daily_activity` detail |
| `device_recording` | `cadence` | in a workout: `workout_streams` detail; outside a workout: `daily_activity` detail |
| `device_recording` | `speed` | in a workout: `workout_streams` detail; outside a workout: `daily_activity` detail |
| `device_recording` | `distance` | in a workout: `workout_streams` detail; outside a workout: `daily_activity` detail |
| `device_recording` | `altitude` | in a workout: `workout_streams` detail; outside a workout: `environment_exposure` detail |
| `device_recording` | `temperature` | in a workout: `workout_streams` detail; outside a workout: `environment_exposure` detail |
| `device_recording` | `position` | in a workout: `location` detail; outside a workout: `location` detail |

## Athlete reports

| `report_type` | Category |
|---|---|
| `sleep_quality` | `session_feedback` summary |
| `soreness` | `session_feedback` summary |
| `stress` | `mood_and_stress_reports` summary |
| `mood` | `mood_and_stress_reports` summary |
| `energy` | `session_feedback` summary |
| `note` | `personal_notes` summary |
| `session_effort` | `session_feedback` summary |
| `injury` | `injury_illness` summary |
| `illness` | `injury_illness` summary |

A report with nothing but a note is `personal_notes`, except an injury or illness
report (D341).

## Provider summaries

| `summary_type` | Category |
|---|---|
| `active_energy_burned` | `daily_activity` summary |
| `active_calories` | `daily_activity` summary |
| `active_minutes` | `daily_activity` summary |
| `active_seconds` | `daily_activity` summary |
| `apple_exercise_time` | `daily_activity` summary |
| `apple_move_time` | `daily_activity` summary |
| `apple_stand_hours` | `daily_activity` summary |
| `apple_stand_time` | `daily_activity` summary |
| `active_energy_goal` | `daily_activity` summary |
| `exercise_time` | `daily_activity` summary |
| `exercise_time_goal` | `daily_activity` summary |
| `stand_hours` | `daily_activity` summary |
| `stand_hours_goal` | `daily_activity` summary |
| `basal_energy_burned` | `daily_activity` summary |
| `distance` | `daily_activity` summary |
| `distance_m` | `daily_activity` summary |
| `energy_kcal` | `daily_activity` summary |
| `equivalent_walking_distance` | `daily_activity` summary |
| `floors_climbed` | `daily_activity` summary |
| `high_activity_met_minutes` | `daily_activity` summary |
| `low_activity_met_minutes` | `daily_activity` summary |
| `medium_activity_met_minutes` | `daily_activity` summary |
| `average_met_minutes` | `daily_activity` summary |
| `sedentary_met_minutes` | `daily_activity` summary |
| `met_minutes` | `daily_activity` summary |
| `moderate_intensity_seconds` | `daily_activity` summary |
| `vigorous_intensity_seconds` | `daily_activity` summary |
| `steps` | `daily_activity` summary |
| `target_calories` | `daily_activity` summary |
| `total_calories` | `daily_activity` summary |
| `total_distance` | `daily_activity` summary |
| `time_in_daylight` | `daily_activity` summary |
| `distance_from_steps` | `daily_activity` summary |
| `average_heart_rate` | `daily_heart` summary |
| `max_heart_rate` | `daily_heart` summary |
| `min_heart_rate` | `daily_heart` summary |
| `resting_heart_rate` | `daily_heart` summary |
| `last_night_hrv_average` | `daily_heart` summary |
| `hrv_weekly_average` | `daily_heart` summary |
| `lowest_heart_rate` | `daily_heart` summary |
| `hrv_last_night_5_minute_high` | `daily_heart` summary |
| `sleep_average_heart_rate` | `daily_heart` summary |
| `beat_to_beat_average` | `daily_heart` summary |
| `average_stress_level` | `daily_recovery` summary |
| `max_stress_level` | `daily_recovery` summary |
| `body_battery_highest` | `daily_recovery` summary |
| `body_battery_lowest` | `daily_recovery` summary |
| `body_battery_charged` | `daily_recovery` summary |
| `body_battery_drained` | `daily_recovery` summary |
| `average_spo2` | `daily_recovery` summary |
| `average_respiration` | `daily_recovery` summary |
| `vo2_max` | `training_performance` summary |
| `training_load` | `training_load` summary |
| `cardio_load` | `training_load` summary |
| `muscle_load` | `training_load` summary |
| `cardio_load_strain` | `training_load` summary |
| `cardio_load_tolerance` | `training_load` summary |
| `cardio_load_ratio` | `training_load` summary |
| `sleep_duration_seconds` | `daily_sleep` summary |
| `time_in_bed_seconds` | `daily_sleep` summary |

## Provider scores

| `metric` | Category |
|---|---|
| `recovery` | `daily_recovery` summary |
| `recovery_score` | `daily_recovery` summary |
| `readiness` | `daily_recovery` summary |
| `readiness_score` | `daily_recovery` summary |
| `recovery_readiness_score` | `daily_recovery` summary |
| `strain` | `training_load` summary |
| `day_strain` | `training_load` summary |
| `activity_strain` | `training_load` summary |
| `training_stress_score` | `training_load` summary |
| `sleep_score` | `daily_sleep` summary |
| `sleep.score` | `daily_sleep` summary |
| `sleep_performance` | `daily_sleep` summary |
| `sleep_consistency` | `daily_sleep` summary |
| `sleep_efficiency` | `daily_sleep` summary |
| `activity_score` | `daily_activity` summary |
| `nightly_recharge_status` | `daily_recovery` summary |
| `ans_charge` | `daily_recovery` summary |
| `sleep_charge` | `daily_sleep` summary |
| `movement_index` | `daily_activity` summary |
| `metabolic_score` | `glucose_metabolic` summary |
| `garmin_stress_level` | `daily_recovery` summary |
| `garmin_body_battery` | `daily_recovery` summary |
| `stress_level` | `daily_recovery` summary |
| `body_battery` | `daily_recovery` summary |
| `readiness_contributor_activity_balance` | `daily_recovery` summary |
| `readiness_contributor_body_temperature` | `temperature` summary |
| `readiness_contributor_hrv_balance` | `daily_recovery` summary |
| `readiness_contributor_previous_day_activity` | `daily_recovery` summary |
| `readiness_contributor_previous_night` | `daily_recovery` summary |
| `readiness_contributor_recovery_index` | `daily_recovery` summary |
| `readiness_contributor_resting_heart_rate` | `daily_recovery` summary |
| `readiness_contributor_sleep_balance` | `daily_recovery` summary |
| `readiness_contributor_sleep_regularity` | `daily_recovery` summary |
| `sleep_contributor_deep_sleep` | `daily_sleep` summary |
| `sleep_contributor_efficiency` | `daily_sleep` summary |
| `sleep_contributor_latency` | `daily_sleep` summary |
| `sleep_contributor_rem_sleep` | `daily_sleep` summary |
| `sleep_contributor_restfulness` | `daily_sleep` summary |
| `sleep_contributor_timing` | `daily_sleep` summary |
| `sleep_contributor_total_sleep` | `daily_sleep` summary |
| `activity_balance` | `daily_recovery` summary |
| `body_temperature` | `temperature` summary |
| `hrv_balance` | `daily_recovery` summary |
| `previous_day_activity` | `daily_recovery` summary |
| `previous_night` | `daily_recovery` summary |
| `recovery_index` | `daily_recovery` summary |
| `sleep_balance` | `daily_recovery` summary |

## Source-reported summaries

| Record type | `summary_type` | Category |
|---|---|---|
| `workout_session` | `distance` | with its record |
| `workout_session` | `distance_m` | with its record |
| `workout_session` | `energy` | with its record |
| `workout_session` | `energy_kcal` | with its record |
| `workout_session` | `active_energy_burned` | with its record |
| `workout_session` | `basal_energy_burned` | with its record |
| `workout_session` | `total_calories` | with its record |
| `workout_session` | `active_calories` | with its record |
| `workout_session` | `duration` | with its record |
| `workout_session` | `duration_s` | with its record |
| `workout_session` | `moving_time` | with its record |
| `workout_session` | `elapsed_time` | with its record |
| `workout_session` | `steps` | with its record |
| `workout_session` | `elevation_gain` | with its record |
| `workout_session` | `elevation_gain_m` | with its record |
| `workout_session` | `elevation_loss_m` | with its record |
| `workout_session` | `average_heart_rate` | with its record |
| `workout_session` | `avg_hr_bpm` | with its record |
| `workout_session` | `max_heart_rate` | with its record |
| `workout_session` | `max_hr_bpm` | with its record |
| `workout_session` | `min_heart_rate` | with its record |
| `workout_session` | `average_power` | with its record |
| `workout_session` | `max_power` | with its record |
| `workout_session` | `normalized_power` | with its record |
| `workout_session` | `work` | with its record |
| `workout_session` | `average_cadence` | with its record |
| `workout_session` | `max_cadence` | with its record |
| `workout_session` | `average_speed` | with its record |
| `workout_session` | `max_speed` | with its record |
| `workout_session` | `strain` | with its record |
| `workout_session` | `training_load` | with its record |
| `workout_session` | `training_stress_score` | with its record |
| `workout_session` | `kilojoule` | with its record |
| `workout_session` | `sleep_duration` | with its record |
| `workout_session` | `time_in_bed` | with its record |
| `workout_session` | `elevation_loss` | with its record |
| `workout_session` | `timer_time` | with its record |
| `sleep_session` | `asleep_seconds` | with its record |
| `sleep_session` | `sleep_duration` | with its record |
| `sleep_session` | `time_in_bed` | with its record |
| `sleep_session` | `deep_sleep` | with its record |
| `sleep_session` | `rem_sleep` | with its record |
| `sleep_session` | `light_sleep` | with its record |
| `sleep_session` | `awake` | with its record |
| `sleep_session` | `sleep_interruptions` | with its record |
| `sleep_session` | `energy` | with its record |
| `sleep_session` | `distance` | with its record |
| `sleep_session` | `max_heart_rate` | `daily_heart` summary |
| `sleep_session` | `in_bed_seconds` | with its record |
| `sleep_session` | `sleep_efficiency` | with its record |
| `sleep_session` | `efficiency_pct` | with its record |
| `sleep_session` | `latency_seconds` | with its record |
| `sleep_session` | `awake_seconds` | with its record |
| `sleep_session` | `light_seconds` | with its record |
| `sleep_session` | `deep_seconds` | with its record |
| `sleep_session` | `rem_seconds` | with its record |
| `sleep_session` | `sleep_need_seconds` | with its record |
| `sleep_session` | `sleep_debt_seconds` | with its record |
| `sleep_session` | `sleep_performance` | with its record |
| `sleep_session` | `sleep_consistency` | with its record |
| `sleep_session` | `disturbances` | with its record |
| `sleep_session` | `cycles` | with its record |
| `sleep_session` | `respiratory_rate` | `daily_recovery` summary |
| `sleep_session` | `average_heart_rate` | `daily_heart` summary |
| `sleep_session` | `lowest_heart_rate` | `daily_heart` summary |
| `sleep_session` | `average_hrv` | `daily_heart` summary |

## Supplied fields

| Record type | Key | Category |
|---|---|---|
| `workout_session` | `resting_heart_rate_setting_bpm` | `training_performance` summary |
| `workout_session` | `WorkoutRoute` | `location` detail |

## Extensions

These extension keys are part of their record. Any other key is unclassified.

- `org.athleticstandard/crossfit-score`
- `org.athleticstandard/hyrox-race`
