# Device settings, per-second readings, and totals by source

Study written on 2026-11-27 for issue #52. It informs D295, D297, D301, D303, D304,
and D305, and spec sections 4.1, 4.3, 4.6, 4.7, and 7. No real export was opened. FIT
field numbers, scales, offsets, and enumerations come from the FIT profile version
21.222.0, as published in Garmin's FIT Python SDK. Other facts come from the vendor
documents linked in each section. Items marked **uncertain** were not confirmed in a
vendor document and must be checked against a synthetic file before an importer relies
on them.

This study does not repeat [docs/connections.md](../../../docs/connections.md). That
document covers recovery data and connection paths. This one covers training settings,
dense readings, workout totals, and labels.

## What to map in 3.0.0

**Most of what 3.0.0 needs is in FIT files.** A FIT activity file carries the zone
settings the device used, every per-second reading, the device's own workout and lap
totals, the sport and sub-sport, and the timer stops. Garmin, Coros, Suunto, Wahoo,
Hammerhead, Zwift, Polar, and Concept2 can all write FIT files. Strava keeps uploaded
FIT files in its bulk export. One complete FIT reader therefore covers most sources.

Map these from FIT in 3.0.0:

1. `zones_target` (message 7): `functional_threshold_power`, `threshold_heart_rate`,
   and `max_heart_rate` become intensity references with `basis: device` (D303).
2. `time_in_zone` (message 216) and `session.threshold_power` (message 18, field 45):
   the same settings as the device applied them to this session. Use them when
   `zones_target` is absent.
3. `record` (message 20): heart rate, position, power, cadence, speed, distance,
   altitude, and temperature become device recordings (D305).
4. `session` (18) and `lap` (19): the device totals named in D304, plus distance,
   time, ascent, and temperature.
5. `sport` and `sub_sport` on the session become `sport` and `machine` (D295).
6. `event` (message 21) timer start and stop events mark timer stops, so a stop is not
   read as a gap.

Map these from the Apple Health export in 3.0.0:

1. `HKQuantityTypeIdentifierCyclingFunctionalThresholdPower` becomes a cycling
   threshold power reference with `basis: device`. Apple documents it as an estimate
   the watch records during cycling workouts.
2. `CyclingPower`, `CyclingCadence`, and `CyclingSpeed` records inside a workout's time
   become device recordings. `RunningPower` and `RunningSpeed` are already read as
   series and should move to recordings too.
3. Workout metadata `HKIndoorWorkout`, `HKWeatherTemperature`, and `HKWeatherHumidity`
   become `environment.indoor`, `environment.temperature_c`, and
   `environment.humidity_pct`.
4. `WorkoutStatistics` children give the workout totals. The importer reads only the
   older `totalDistance` and `totalEnergyBurned` attributes today.

**The main gaps.** No file export from any source gives threshold pace or threshold
speed in a documented field. No source says in its file whether a setting was typed,
estimated, or set by a test. Apple, WHOOP, Oura, and Strava do not export heart-rate
zone settings or a maximum heart rate setting. The current FIT reader also misreads
two common kinds of file (section 1.1).

## How to read the tables

Each table has the same columns.

- **Source name**: the field, column, or key exactly as the source writes it.
- **Meaning**: what the value is.
- **Unit**: the unit after the source's scale and offset are applied.
- **Kind**: `measured` (a sensor reading), `source total` (the source computed it from
  its readings), `device estimate`, `typed` (a person entered it), `test` (a test
  produced it), or `setting` (one of the last three, and the file does not say which).
- **Place in the record**: the 3.0.0 field, or the `intensity_reference` quantity with
  its `basis`, `sport`, and `machine`. "Recording" means a device recording (spec 4.7).
  The recording quantity names are fixed during the build; this study uses plain names.
  "Supplied" means the value stays under its own name in `supplied_fields`.

`basis: device` is used for every setting read from a file. D303 asks for this. The
file cannot tell `typed` from `device estimate`, so `set` and `model` cannot be claimed
from it.

## 1. FIT files

FIT is Garmin's binary format. Every message has a global number, and every field has a
number, a base type, a scale, and an offset. A stored value is turned into the real
value as `value / scale - offset`. The profile is the same for every manufacturer.
Manufacturers may add developer fields (section 1.9) and undocumented messages.

Sources: [FIT protocol](https://developer.garmin.com/fit/protocol/),
[activity file type](https://developer.garmin.com/fit/file-types/activity/),
[decoding activity files](https://developer.garmin.com/fit/cookbook/decoding-activity-files/),
[FIT Python SDK, `profile.py` and `fit.py`](https://github.com/garmin/fit-python-sdk).

### 1.1 What the reader does today, and what it gets wrong

`src/import/fit.rs` reads only record messages (20), and from them only `timestamp`
(253), `position_lat` (0), `position_long` (1), and `heart_rate` (3). It refuses files
with compressed timestamp headers. It fails or misreads three other cases. Each needs a
fix before the new fields are read.

| Problem | What happens now | Fix |
|---|---|---|
| Developer data flag (`0x20` in a definition header) | The reader does not read the developer field definitions that follow, or the developer bytes in each data message. Every later message is read at the wrong position. Files with Stryd power, CORE temperature, or Connect IQ fields are affected. | Read the developer field count and definitions, and skip or read the developer bytes. |
| `float32` base type (`0x88`, base number 8) | Read as an unsigned 32-bit integer. | Decode as a float. The invalid value is `0xFFFFFFFF`. |
| Fields longer than one value (arrays) and 64-bit types | Returned as absent. | Read arrays for `time_in_zone` boundaries and `hrv` beat times. Read `sint64`, `uint64`, and `uint64z`. |

The invalid value for each base type, from the SDK's `fit.py`:

| Base type | Number | Invalid value |
|---|---|---|
| `enum`, `uint8`, `byte` | 0x00, 0x02, 0x0D | `0xFF` |
| `sint8` | 0x01 | `0x7F` |
| `sint16` / `uint16` | 0x83 / 0x84 | `0x7FFF` / `0xFFFF` |
| `sint32` / `uint32` | 0x85 / 0x86 | `0x7FFFFFFF` / `0xFFFFFFFF` |
| `string` | 0x07 | `0x00` |
| `float32` / `float64` | 0x88 / 0x89 | all bits set |
| `uint8z`, `uint16z`, `uint32z`, `uint64z` | 0x0A, 0x8B, 0x8C, 0x90 | `0` |
| `sint64` / `uint64` | 0x8E / 0x8F | `0x7FFF…` / `0xFFFF…` |

### 1.2 Settings and thresholds

FIT has no threshold pace or threshold speed field in the public profile. Garmin's
lactate threshold speed is not in a documented message (**uncertain** whether an
undocumented message carries it).

| Message (number) | Source name (field) | Meaning | Unit | Kind | Place in the record |
|---|---|---|---|---|---|
| `zones_target` (7) | `functional_threshold_power` (3, uint16) | Threshold power used for power zones | W | setting | `intensity_reference` `threshold_power`, `basis: device`, sport and machine from the session |
| `zones_target` (7) | `threshold_heart_rate` (2, uint8) | Lactate threshold heart rate used for zones | bpm | setting | `threshold_heart_rate`, `basis: device`, sport and machine from the session |
| `zones_target` (7) | `max_heart_rate` (1, uint8) | Maximum heart rate setting the device uses for zones | bpm | setting | `maximum_heart_rate`, `basis: device`, sport from the session (D301) |
| `zones_target` (7) | `hr_calc_type` (5, `hr_zone_calc`) | How heart-rate zones are built: `custom` 0, `percent_max_hr` 1, `percent_hrr` 2, `percent_lthr` 3 | — | setting | `note` of the references above. Not a value. |
| `zones_target` (7) | `pwr_calc_type` (7, `pwr_zone_calc`) | How power zones are built: `custom` 0, `percent_ftp` 1 | — | setting | `note` of the power reference |
| `user_profile` (3) | `default_max_heart_rate` (11) | Maximum heart rate setting, all sports | bpm | setting | `maximum_heart_rate`, `basis: device`, no sport |
| `user_profile` (3) | `default_max_running_heart_rate` (9) | Same, for running | bpm | setting | `maximum_heart_rate`, sport `running` |
| `user_profile` (3) | `default_max_biking_heart_rate` (10) | Same, for cycling | bpm | setting | `maximum_heart_rate`, sport `cycling` |
| `user_profile` (3) | `resting_heart_rate` (8) | Resting heart rate setting | bpm | setting | Not written. D301: resting heart rate comes from measured readings. See question 4. |
| `user_profile` (3) | `weight` (4, scale 10), `height` (3, scale 100) | Body settings | kg, m | typed | Not written. A typed setting is not a measurement. |
| `time_in_zone` (216) | `functional_threshold_power` (15), `threshold_heart_rate` (13), `max_heart_rate` (11), `resting_heart_rate` (12), `hr_calc_type` (10), `pwr_calc_type` (14) | The settings applied to the session or lap named by `reference_mesg` (0) and `reference_index` (1) | W, bpm | setting | Same as `zones_target` when that message is absent |
| `time_in_zone` (216) | `hr_zone_high_boundary` (6), `power_zone_high_boundary` (9), `speed_zone_high_boundary` (7, scale 1000), `cadence_zone_high_bondary` (8) | Upper edge of each zone (arrays) | bpm, W, m/s, rpm | setting | Supplied. Zone edges are not intensity references. |
| `time_in_zone` (216) | `time_in_hr_zone` (2), `time_in_power_zone` (5), `time_in_speed_zone` (3), `time_in_cadence_zone` (4) | Time in each zone (arrays, scale 1000) | s | source total | Source-reported summaries on the workout or lap |
| `session` (18) | `threshold_power` (45) | Threshold power the device used for this session's scores | W | setting | Same as `functional_threshold_power` when no other setting message is present |
| `hr_zone` (8), `power_zone` (9), `speed_zone` (53) | `high_bpm` (1), `high_value` (1; speed scale 1000) | Zone edges in settings files | bpm, W, m/s | setting | Supplied |
| `bike_profile` (6) | `name` (0), `sport` (1), `sub_sport` (2), `crank_length` (19, scale 2, offset −110), `bike_weight` (10) | The bike profile the ride used | mm, kg | typed | `name` can fill `machine_details.model` only for a stationary bike. Otherwise supplied. |
| `max_met_data` (229) | `vo2_max` (2, scale 10), `sport` (5), `sub_sport` (6) | VO2 max estimate | mL/kg/min | device estimate | Not an intensity reference. A measured VO2 max point, as Apple's VO2 max is today. |

`zones_target` carries no sport of its own. Garmin writes the settings of the sport
profile that recorded the activity (**uncertain** for other manufacturers). The sport
and machine therefore come from the session in the same file. See question 2.

### 1.3 Sport and sub-sport to `sport` and `machine`

The session's `sport` (field 5) and `sub_sport` (field 6) decide the labels. A lap has
its own `sport` (25) and `sub_sport` (39) and a multisport file has several sessions.
FIT has no ski erg, air bike, or elliptical-only sport, so those labels need the
manufacturer (`file_id.manufacturer`, field 1) or the athlete.

| `sport` (number) | `sub_sport` (number) | `sport` | `machine` | Notes |
|---|---|---|---|---|
| `running` (1) | `generic` (0), `street` (2), `trail` (3), `track` (4) | `running` | `none` | |
| `running` (1) | `treadmill` (1) | `running` | `treadmill` | |
| `running` (1) | `indoor_running` (45) | `running` | `unknown` | An indoor track or a treadmill. **Uncertain** which Garmin profile writes it. |
| `running` (1) | `virtual_activity` (58) | `running` | `treadmill` | Zwift running. **Uncertain**. |
| `fitness_equipment` (4) | `treadmill` (1) | `running` | `treadmill` | Older devices |
| `cycling` (2) | `road` (7), `mountain` (8), `gravel_cycling` (46), `cyclocross` (11), `track_cycling` (13), `commuting` (48), `mixed_surface` (49) | `cycling` | `none` | |
| `cycling` (2) | `indoor_cycling` (6), `spin` (5), `virtual_activity` (58) | `cycling` | `stationary_bike` | A smart trainer with the athlete's own bike also lands here. See question 3. |
| `fitness_equipment` (4) | `indoor_cycling` (6) | `cycling` | `stationary_bike` | |
| `rowing` (15) | `generic` (0) | `rowing` | `none` | On water |
| `rowing` (15) or `fitness_equipment` (4) | `indoor_rowing` (14) | `rowing` | `rowing_machine` | |
| `cross_country_skiing` (12) | `generic` (0), `skate_skiing` (42) | `cross_country_skiing` | `none` | |
| `cross_country_skiing` (12) or `fitness_equipment` (4) | `indoor_skiing` (25) | `cross_country_skiing` | `ski_erg` when the manufacturer is `concept2` (40); otherwise `unknown` | Other ski machines exist. **Uncertain** which sport Concept2 writes. |
| `swimming` (5) | `lap_swimming` (17), `open_water` (18) | `swimming` | `none` | |
| `walking` (11) | `generic`, `casual_walking` (30), `speed_walking` (31) | `walking` | `none` | |
| `walking` (11) | `indoor_walking` (27) | `walking` | `unknown` | |
| `training` (10) | `strength_training` (20) | `strength` | `none` | |
| `hiit` (62) or `training` (10) | `hiit` (70), `amrap` (73), `emom` (74), `tabata` (75) | `functional_fitness` | `none` | See question 5 |
| `fitness_equipment` (4) | `elliptical` (15), `stair_climbing` (16) | `other` | `other` | |
| anything else | | `other` | `unknown` | The label stays in `activity_type` |

`session.sport_profile_name` (110) is the athlete's name for the profile, such as a
custom "Ski erg" profile. It can be shown in the follow-up question but is not a label.

### 1.4 Record message (20) readings

A record message is one moment. Its fields are the readings taken at that moment.

| Source name (field, type) | Scale, offset | Meaning | Unit | Kind | Place in the record |
|---|---|---|---|---|---|
| `timestamp` (253, uint32) | — | Seconds since 1989-12-31T00:00:00Z | s | — | Reading time |
| `position_lat` (0), `position_long` (1), sint32 | degrees = value × 180 / 2³¹ | Position | semicircles | measured | Route recording |
| `heart_rate` (3, uint8) | 1, 0 | Heart rate | bpm | measured | Heart-rate recording |
| `power` (7, uint16) | 1, 0 | Power | W | measured | Power recording |
| `accumulated_power` (29, uint32) | 1, 0 | Running total of power, rolls over | W (sum) | measured | Not stored. Can rebuild power across a dropped reading. |
| `cadence` (4, uint8) | 1, 0 | Cadence; running: strides per minute (one foot) | rpm | measured | Cadence recording (section 1.5) |
| `fractional_cadence` (53, uint8) | 128, 0 | Fraction to add to `cadence` | rpm | measured | Added to `cadence` |
| `cadence256` (52, uint16) | 256, 0 | Cadence with more precision | rpm | measured | Cadence recording when `cadence` is absent |
| `speed` (6, uint16) | 1000, 0 | Speed; expands into `enhanced_speed` | m/s | measured | Speed recording |
| `enhanced_speed` (73, uint32) | 1000, 0 | Speed, larger range | m/s | measured | Speed recording; preferred over `speed` |
| `distance` (5, uint32) | 100, 0 | Distance since the start | m | measured | Distance recording |
| `altitude` (2, uint16) | 5, 500 | Altitude; expands into `enhanced_altitude` | m | measured | Altitude recording |
| `enhanced_altitude` (78, uint32) | 5, 500 | Altitude, larger range | m | measured | Altitude recording; preferred |
| `temperature` (13, sint8) | 1, 0 | Temperature at the device | °C | measured | Temperature recording. A wrist device reads warm from the body. Not `environment`. |
| `grade` (9), `vertical_speed` (32), `resistance` (10) | 100; 1000; 1 | Slope, climb rate, trainer resistance | %, m/s, — | measured | Supplied, not recordings in 3.0.0 |
| `vertical_oscillation` (39), stance time, step length, left-right balance, pedal smoothness | various | Running and pedalling form | various | measured | Not stored in 3.0.0. Listed as left out. |

A file may write `speed` or `enhanced_speed`, and `altitude` or `enhanced_altitude`.
Some write both. The SDK expands the short field into the enhanced one, so the reader
should keep one value per reading and prefer the enhanced field.

The `hrv` message (78) holds beat-to-beat times (`time`, array, scale 1000, s). It is
not part of 3.0.0 but should be listed as left out, not dropped silently.

### 1.5 Cadence

FIT names every cadence unit `rpm`. What it counts depends on the sport.

| Sport | Record `cadence` counts | Standard unit (D304) | Conversion |
|---|---|---|---|
| Running, walking | Strides per minute (one foot) | steps/min | (`cadence` + `fractional_cadence`) × 2 |
| Cycling | Crank revolutions per minute | rpm | `cadence` + `fractional_cadence` |
| Rowing, ski erg | Strokes per minute | strokes/min | `cadence` |
| Swimming | Strokes per minute (session and lap `avg_swimming_cadence`) | strokes/min | none |

The session and lap fields `avg_cadence` (18 / 17) and `max_cadence` (19 / 18) follow
the same rule. For running they are read as `avg_running_cadence` and
`max_running_cadence` in strides per minute and must be doubled too. Spec section 7
already says this. A FIT `cadence` for running is never steps per minute as written.

### 1.6 Timing, gaps, zeros, and timer stops

- **Time resolution.** A record timestamp is whole seconds. Sub-second times appear
  only in `hrv` and some sensor messages.
- **Intervals.** "Every second" recording writes one record per second. Garmin's
  "smart" recording writes a record when something changes, so intervals vary by
  several seconds (**uncertain** maximum). A long interval is not a gap by itself.
- **A gap.** A reading is absent when its field is missing from the record or holds
  the invalid value. Both mean "no reading". The recording keeps the gap.
- **A zero.** A stored `0` is a measured zero. Power is 0 when coasting. Speed is 0
  when standing still with auto-pause off. Some head units write 0 when a sensor
  drops out (**uncertain**, by manufacturer). The reader keeps the zero as written.
- **Timer stops.** `event` (21) with `event` = `timer` (0) and `event_type` =
  `start` (0), `stop` (1), or `stop_all` (4) marks the timer. `data` (3) holds the
  `timer_trigger`: `manual` 0, `auto` 1 (auto-pause), `fitness_equipment` 2. Records
  usually stop while the timer is stopped. The recording should store the stop and
  restart so a stop is not read as a gap (spec 4.7).
- **Elapsed and timer time.** `total_elapsed_time` (7) includes stops.
  `total_timer_time` (8) excludes them. Both are scale 1000, seconds.

### 1.7 Session (18) and lap (19) totals

The device computes these. A lap message has the same meaning with the field number in
the lap column.

| Source name | Session / lap field | Scale | Meaning | Unit | Place in the record |
|---|---|---|---|---|---|
| `avg_power` / `max_power` | 20, 21 / 19, 20 | 1 | Average and maximum power | W | `average_power`, `max_power` |
| `total_work` | 48 / 41 | 1 | Work | J | `work` in kJ (÷ 1000) |
| `avg_cadence` / `max_cadence` (+ `avg_fractional_cadence` 92 / 80, `max_fractional_cadence` 93 / 81) | 18, 19 / 17, 18 | 1 (fraction 128) | Cadence | rpm, strides/min, strokes/min | `average_cadence`, `max_cadence` (section 1.5) |
| `enhanced_avg_speed` / `enhanced_max_speed` (or `avg_speed` 14 / 13, `max_speed` 15 / 14) | 124, 125 / 110, 111 | 1000 | Speed | m/s | `average_speed`, `max_speed` |
| `total_distance` | 9 / 9 | 100 | Distance | m | Existing distance summary |
| `total_elapsed_time`, `total_timer_time`, `total_moving_time` | 7, 8, 59 / 7, 8, 52 | 1000 | Times | s | Workout and lap times; moving time supplied |
| `avg_heart_rate` / `max_heart_rate` / `min_heart_rate` | 16, 17, 64 / 15, 16, 63 | 1 | Heart rate over the session | bpm | Existing heart-rate summaries. `max_heart_rate` here is the session peak, not the setting. |
| `total_ascent` / `total_descent` | 22, 23 / 21, 22 | 1 | Climb and descent | m | Summaries under those names |
| `enhanced_avg_altitude`, `enhanced_min_altitude`, `enhanced_max_altitude` | 126–128 / 112–114 | 5, offset 500 | Altitude | m | Summaries; see question 7 for `environment.altitude_m` |
| `avg_temperature`, `max_temperature`, `min_temperature` | 57, 58, 150 / 50, 51, 124 | 1 | Device temperature | °C | Summaries, not `environment` (question 6) |
| `total_calories` | 11 / 11 | 1 | Energy | kcal | Existing energy summary |
| `normalized_power`, `training_stress_score`, `intensity_factor` | 34, 35 (scale 10), 36 (scale 1000) | | Scores that depend on threshold power | W, —, — | Source-reported summaries under their own names. Not D304 names. |
| `total_training_effect`, `total_anaerobic_training_effect`, `training_load_peak` | 24, 137, 168 | | Garmin scores | — | Provider scores |
| `workout_rpe` (193), `workout_feel` (192) | session only | | Effort and feel the athlete entered on the watch | — | Athlete report (session effort, D238). Never measured. |
| `lap_trigger` | — / 24 | | Why the lap ended: `manual` 0, `time` 1, `distance` 2, … `session_end` 7 | — | Lap label |
| `intensity` | — / 23 | | `active` 0, `rest` 1, `warmup` 2, `cooldown` 3, `recovery` 4, `interval` 5 | — | Lap label |
| `pool_length` (44), `avg_swolf`, `total_strokes` | | 100 for length | Pool and stroke totals | m | Summaries; `length` messages (101) per pool length are supplied |

### 1.8 Weather and indoor or outdoor

| Message | Source name (field) | Meaning | Unit | Kind | Place in the record |
|---|---|---|---|---|---|
| `weather_conditions` (128) | `temperature` (1, sint8) | Temperature from a weather service, read through the phone | °C | source report | `environment.temperature_c` |
| `weather_conditions` (128) | `relative_humidity` (7, uint8) | Relative humidity | % | source report | `environment.humidity_pct` |
| `weather_conditions` (128) | `condition` (2), `wind_speed` (4, scale 1000), `wind_direction` (3), `temperature_feels_like` (6), `observed_at_time` (9) | Other weather | m/s, degrees, °C | source report | Supplied |
| (none) | — | Indoor flag | — | — | FIT has none. See question 8. |

Which manufacturers write `weather_conditions` into activity files is **uncertain**.
Garmin writes it when the phone is connected.

### 1.9 Device identity and developer fields

| Message | Source name (field) | Meaning | Place in the record |
|---|---|---|---|
| `file_id` (0) | `manufacturer` (1), `product` (2), `serial_number` (3), `time_created` (4) | The recording device | Source device. Manufacturer numbers: `garmin` 1, `suunto` 23, `wahoo_fitness` 32, `concept2` 40, `polar_electro` 123, `zwift` 260, `strava` 265, `hammerhead` 289, `coros` 294. |
| `device_info` (23) | `device_index` (0), `device_type` (1), `manufacturer` (2), `product` (4), `serial_number` (3), `software_version` (5, scale 100) | Each connected sensor, such as a power meter or trainer | Each recording's device. A trainer or erg in this list can fill `machine_details`. |
| `developer_data_id` (207) | `developer_id`, `application_id`, `manufacturer_id`, `developer_data_index` | The app that added developer fields | Recording source detail |
| `field_description` (206) | `field_name` (3), `units` (8), `scale` (6), `offset` (7), `fit_base_type_id` (2), `native_mesg_num` (14), `native_field_num` (15) | Describes one developer field | See below |

Developer fields carry values that some devices add, such as running power from a
Stryd foot pod or core body temperature from a CORE sensor. When `native_mesg_num` is
20 and `native_field_num` names a standard field (for example 7 for power), the value
means the same as that field. Otherwise the field has only a name and a unit. Core body
temperature is a body measurement, not the air temperature. See question 9.

### 1.10 Which files reach an export

- Garmin Connect: "Export Original" gives the FIT file per activity. The account data
  export includes uploaded files (**uncertain** folder name).
- Coros: single activity export as FIT, TCX, GPX, or KML; bulk export from Training
  Hub as FIT or TCX by email
  ([Coros bulk export](https://support.coros.com/hc/en-us/articles/33125636125204-Bulk-Export-Historical-Activity-Data)).
- Polar Flow: per session export as FIT on some pages, plus TCX, GPX, CSV
  ([Polar export](https://support.polar.com/en/export-training-sessions-flow)).
- Zwift: FIT files in `Documents/Zwift/Activities` and on the web
  ([Zwift forum](https://forums.zwift.com/t/where-to-find-zwift-fit-files/669853)).
- Strava: the original upload, often `.fit.gz`, in the bulk export's `activities/`
  folder (section 6).
- Wahoo, Hammerhead, Suunto: per ride FIT through the app or linked cloud storage
  (**uncertain** per brand).

Whether a brand writes `zones_target` or `time_in_zone` is **uncertain** for every
brand but Garmin. Hammerhead states that Karoo does not write zone data in a form other
platforms can read
([Hammerhead community](https://support.hammerhead.io/hc/en-us/community/posts/45393463013275/comments/46964124087323)).

## 2. Apple Health export

`export.zip` holds `export.xml`, route files in `workout-routes/`, and ECG files. A
`Record` element is one sample with `type`, `unit`, `value`, `sourceName`, `device`,
`startDate`, and `endDate`. Dates are whole seconds with an offset. A `Workout` holds
`MetadataEntry`, `WorkoutEvent`, `WorkoutStatistics` (iOS 16 and later), and
`WorkoutRoute` children.

Sources: [cyclingFunctionalThresholdPower](https://developer.apple.com/documentation/healthkit/hkquantitytypeidentifier/cyclingfunctionalthresholdpower),
[HKMetadataKeyWeatherHumidity](https://developer.apple.com/documentation/healthkit/hkmetadatakeyweatherhumidity),
[HKMetadataKeyIndoorWorkout](https://developer.apple.com/documentation/healthkit/hkmetadatakeyindoorworkout),
[HKMetadataKeyWeatherTemperature](https://developer.apple.com/documentation/healthkit/hkmetadatakeyweathertemperature),
[HKMetadataKeyElevationAscended](https://developer.apple.com/documentation/healthkit/hkmetadatakeyelevationascended),
[HKWorkoutActivityType](https://developer.apple.com/documentation/healthkit/hkworkoutactivitytype).

### 2.1 Thresholds and heart-rate settings

| Source name | Meaning | Unit | Kind | Place in the record |
|---|---|---|---|---|
| `HKQuantityTypeIdentifierCyclingFunctionalThresholdPower` | Estimated power the athlete can hold for 60 minutes on a bike. iOS 17 and watchOS 10 or later. | W | device estimate when `sourceName` is the watch; another app may write it | `threshold_power`, `basis: device`, sport `cycling`, machine `unknown` (question 3), `method` names the type |
| `HKQuantityTypeIdentifierVO2Max` | Cardio fitness estimate | mL/kg/min | device estimate | Measured point, as today. Not an intensity reference. |
| `HKQuantityTypeIdentifierRestingHeartRate` | Daily resting heart rate | bpm | measured | As today |
| Heart-rate zone settings, maximum heart rate | Set on the watch | — | — | **Not in the export.** Live HealthKit access does not expose them either (**uncertain**). |

### 2.2 Readings during a workout

These are `Record` elements whose time falls inside the workout. Each covers a
`startDate` to `endDate` range, not one instant. Apple does not write a gap marker or a
timer stop in the samples. Pauses are `WorkoutEvent` elements.

| Source name (`HKQuantityTypeIdentifier…`) | Meaning | Unit in export | Kind | Read today | Place in the record |
|---|---|---|---|---|---|
| `HeartRate` | Heart rate | count/min | measured | series | Heart-rate recording |
| `CyclingPower` | Cycling power from a paired meter | W | measured | no | Power recording |
| `CyclingCadence` | Crank cadence | count/min | measured | no | Cadence recording, rpm |
| `CyclingSpeed` | Cycling speed | m/s (**uncertain** unit text) | measured | no | Speed recording |
| `RunningPower` | Running power, watch estimate | W | device estimate | series | Power recording; the recording says the watch computed it |
| `RunningSpeed` | Running speed | m/s or km/hr (**uncertain**) | measured | series | Speed recording |
| `DistanceWalkingRunning`, `DistanceCycling`, `DistanceSwimming` | Distance in each sample's range | m, km, mi | measured | series | Distance recording (cumulative from the sum) |
| `DistanceRowing`, `RowingSpeed`, `DistanceCrossCountrySkiing`, `CrossCountrySkiingSpeed`, `DistancePaddleSports`, `PaddleSportsSpeed` | iOS 18 types (**uncertain** names in export) | m, m/s | measured | no | Distance and speed recordings |
| `StepCount` | Steps in each range | count | measured | series | Running cadence can be derived; not a recording |
| `PhysicalEffort` | Effort estimate | kcal/hr·kg | device estimate | series | As today |
| Route `.gpx` and inline `Location` | Position, `ele`, `speed`, `course`, `hAcc`, `vAcc` | degrees, m, m/s | measured | route only | Route recording; `ele` becomes an altitude recording |

Apple writes no running cadence in steps per minute and no temperature series during a
workout.

### 2.3 Workout totals and metadata

| Source name | Meaning | Unit in export | Kind | Read today | Place in the record |
|---|---|---|---|---|---|
| `WorkoutStatistics` `type=…ActiveEnergyBurned`, `…DistanceWalkingRunning`, `…CyclingPower`, `…CyclingCadence`, `…HeartRate`, `…RunningPower`, `…RunningSpeed` with `sum`, `average`, `minimum`, `maximum` | Totals Apple computed for the workout | as `unit` | source total | no | `average_power`, `max_power`, `average_cadence`, `max_cadence`, `average_speed`, `max_speed`, distance, energy |
| `totalDistance`, `totalEnergyBurned` attributes | Older totals | `totalDistanceUnit` | source total | yes | As today |
| `HKAverageHeartRate`, `HKMaximumHeartRate` (metadata) | Heart rate summaries | bpm | source total | yes | As today |
| `HKIndoorWorkout` | 1 indoors, 0 outdoors | — | source label | no | `environment.indoor`; also used for `machine` (section 2.4) |
| `HKWeatherTemperature` | Air temperature from weather service | degF (observed) | source report | no | `environment.temperature_c`, converted |
| `HKWeatherHumidity` | Relative humidity | % (some exports write 100 times the percent, **uncertain**) | source report | no | `environment.humidity_pct`; refuse values over 100 unless divided by 100 under a tested rule |
| `HKElevationAscended`, `HKElevationDescended` | Climb and descent | cm (observed) | source total | no | Ascent and descent summaries, metres |
| `HKAverageSpeed`, `HKMaximumSpeed` | Speed summaries | m/s | source total | no | `average_speed`, `max_speed` |
| `HKAverageMETs` | Average effort | kcal/hr·kg | source total | no | Supplied |
| `HKSwimmingLocationType`, `HKLapLength`, `HKSwimmingStrokeStyle` | Pool or open water, pool length, stroke | —, m | source label | no | `environment.indoor` is not set from pool type; pool length is a summary |
| `HKTimeZone` | Time zone | — | — | yes | As today |
| `WorkoutEvent` `HKWorkoutEventTypePause`, `…Resume`, `…MotionPaused`, `…MotionResumed` | Timer stops | — | source event | no | Timer stops on each recording |
| `WorkoutEvent` `HKWorkoutEventTypeLap`, `…Segment` | Laps and segments | duration in min | source event | lap duration only | Laps; lap totals are not written by Apple |

### 2.4 Activity type to `sport` and `machine`

| `HKWorkoutActivityType…` | `HKIndoorWorkout` | `sport` | `machine` |
|---|---|---|---|
| `Running` | 0 | `running` | `none` |
| `Running` | 1 | `running` | `unknown` (treadmill or indoor track) |
| `Walking`, `Hiking` | 0 / 1 | `walking` | `none` / `unknown` |
| `Cycling` | 0 | `cycling` | `none` |
| `Cycling` | 1 | `cycling` | `stationary_bike` |
| `Rowing` | 0 | `rowing` | `none` |
| `Rowing` | 1 | `rowing` | `rowing_machine` |
| `CrossCountrySkiing` | 0 / 1 | `cross_country_skiing` | `none` / `unknown` |
| `Swimming` | any | `swimming` | `none` |
| `TraditionalStrengthTraining`, `FunctionalStrengthTraining` | any | `strength` | `none` |
| `CrossTraining`, `HighIntensityIntervalTraining` | any | `functional_fitness` | `none` |
| `Elliptical`, `StairClimbing`, `MixedCardio`, `Other` | any | `other` | `unknown` |

## 3. Garmin Connect account export (JSON)

The importer reads `summarizedActivities` JSON. FIT files remain the better source for
readings and settings. Unit scaling in the JSON is **uncertain** for every row below;
some exports write distance in centimetres and time in milliseconds.

| Source name | Meaning | Unit | Kind | Place in the record |
|---|---|---|---|---|
| `activityType.typeKey` (for example `treadmill_running`, `indoor_cycling`, `virtual_ride`, `indoor_rowing`, `strength_training`, `hiit`) | Activity label | — | source label | `sport` and `machine` with the same rules as section 1.3 |
| `avgPower`, `maxPower`, `normPower` | Power totals | W | source total | `average_power`, `max_power`; `normPower` supplied |
| `avgBikeCadence`, `maxBikeCadence`, `avgRunCadence`, `maxRunCadence` | Cadence totals | rpm; running in steps/min (**uncertain**) | source total | `average_cadence`, `max_cadence` |
| `avgSpeed`, `maxSpeed` | Speed totals | **uncertain** | source total | `average_speed`, `max_speed` after a tested conversion |
| `elevationGain`, `elevationLoss`, `minTemperature`, `maxTemperature` | Climb, device temperature | **uncertain** | source total | Summaries |
| Lactate threshold heart rate and speed, threshold power, heart-rate zones | Garmin Connect settings | bpm, m/s, W | setting | Not confirmed in the account export. Available through the live connection only (**uncertain**). |

## 4. WHOOP

WHOOP exports four CSV files. The importer reads them today.

| Source name | Meaning | Unit | Kind | Export or live | Place in the record |
|---|---|---|---|---|---|
| `workouts.csv` `Activity name` | Activity label, such as running, cycling, spin, rowing, functional fitness, weightlifting | — | typed or detected | export | `sport`; `machine` only where the name says it (`Spin` → `stationary_bike`), otherwise `unknown` |
| `Average HR (bpm)`, `Max HR (bpm)` | Workout heart rate | bpm | source total | export | As today |
| `HR Zone 1 %` … `HR Zone 5 %` | Share of time in each zone | % | source total | export | Source-reported summaries |
| `Distance (meters)`, `Altitude gain (meters)`, `Altitude change (meters)`, `GPS enabled` | Distance and climb | m | source total | export | Summaries (**uncertain** column names) |
| `max_heart_rate` (body measurement endpoint) | Maximum heart rate WHOOP uses for zones | bpm | device estimate or typed | live only ([WHOOP API](https://developer.whoop.com/api)) | `maximum_heart_rate`, `basis: device` when a live connection is built |
| Per-second heart rate | — | — | — | not available in export or API | — |

No power, cadence, speed, temperature, indoor flag, or threshold is available.

## 5. Oura

Oura's exports give daily scores and workouts with an activity label, calories,
distance, and intensity. They give no threshold, no heart-rate zone setting, no
per-second workout reading, and no machine label. The live API workout has no heart
rate ([Oura API](https://cloud.ouraring.com/v2/docs)). Nothing in this study's scope maps
from Oura beyond `sport` from the activity label.

## 6. Strava

The bulk export holds `activities.csv` and an `activities/` folder of original uploads.
The importer reads only uncompressed `.gpx` files from that folder. Most devices upload
FIT, and Strava stores them as `.fit.gz`. TCX arrives as `.tcx.gz`.

| Source name | Meaning | Unit | Kind | Export or live | Place in the record |
|---|---|---|---|---|---|
| `activities/*.fit.gz` | The original FIT file | — | measured | export | Decompress and read with the FIT reader (section 1); `original_file.entry` names the path |
| `activities/*.gpx.gz`, `*.tcx.gz` | Original GPX or TCX | — | measured | export | Decompress; TCX has `Watts`, cadence, speed extensions (**uncertain** coverage) |
| `Activity Type` | Label such as `Ride`, `Virtual Ride`, `Run`, `Virtual Run`, `Rowing`, `Weight Training`, `Crossfit`, `Elliptical` | — | typed or source | export | `sport`; `Virtual Ride` → `stationary_bike`; `Rowing` → machine `unknown` (it covers water and machine) |
| `Average Watts`, `Max Watts`, `Weighted Average Power`, `Total Work` | Power totals | W, J | source total; Strava may estimate power on rides without a meter | export | Only when the file holds measured power. Otherwise left out. See question 10. |
| `Average Cadence`, `Max Cadence`, `Average Speed`, `Max Speed`, `Elevation Gain`, `Average Temperature`, `Max Temperature` | Totals | **uncertain** units | source total | export | D304 names after a tested conversion |
| `Weather Temperature`, `Humidity`, `Wind Speed`, and other weather columns | Weather Strava added | **uncertain** units; humidity may be 0–1 | source report | export (**uncertain** presence) | `environment.temperature_c`, `environment.humidity_pct` |
| `Distance`, `Elapsed Time`, `Relative Effort` | Some columns appear twice with different units (**uncertain**) | — | — | export | The importer's `row_map` keeps the last copy only; read by position instead |
| `ftp` on the athlete; `/athlete/zones` heart-rate and power zones; `trainer` and `device_watts` on activities | Threshold power, zones, indoor trainer flag, whether power was measured | W, bpm | typed | live only ([Strava API](https://developers.strava.com/docs/reference/)) | `threshold_power` `basis: set` or `device` when a live pull is built; `trainer` → `machine` |

## 7. Polar

Polar Flow lets the athlete type or test these values. The AccessLink API names them
([Polar AccessLink](https://www.polar.com/accesslink-api/)).

| Source name | Meaning | Unit | Kind | Export or live | Place in the record |
|---|---|---|---|---|---|
| `maximum_heart_rate` | Maximum heart rate setting | bpm | typed or test | live; account export **uncertain** | `maximum_heart_rate`, `basis: device` |
| `anaerobic_threshold` | Anaerobic threshold heart rate | bpm | typed or test | live | `threshold_heart_rate` (question 11) |
| `aerobic_threshold` | Aerobic threshold heart rate | bpm | typed or test | live | No quantity in 3.0.0. Supplied (question 11). |
| `resting_heart_rate`, `vo2_max` | Settings | bpm, mL/kg/min | typed or device estimate | live | Not intensity references |
| Functional threshold power (Flow setting) | Cycling threshold power | W | typed or test | **uncertain** in API | `threshold_power` |
| Exercise `samples` with `recording-rate` and `sample-type` | Heart rate, speed, cadence, altitude, power, distance, temperature | per type | measured | live | Recordings; codes **uncertain** |
| Per-session FIT, TCX, GPX, CSV from Flow web | Same readings | — | measured | export | FIT reader; CSV includes athlete settings in its header (**uncertain** names) |
| `sport`, `detailed_sport_info` | Labels such as `INDOOR_CYCLING`, `TREADMILL_RUNNING`, `INDOOR_ROWING` (**uncertain** values) | — | source label | live | `sport` and `machine` |

## 8. Coros

Coros sets threshold heart rate and threshold pace from a Running Fitness Test or from
workout data, and lets the athlete edit maximum heart rate, resting heart rate, and
threshold heart rate. Cycling threshold power is unlocked from power rides,
reassessed after every three moderate rides, and can be edited
([Coros heart-rate zones](https://coros.com/stories/coros-metrics/c/coros-heart-rate-zones-the-ultimate-guide),
[Coros cycling power zones](https://support.coros.com/hc/en-us/articles/27061078711828-Cycling-Power-Zones)).

| Source name | Meaning | Unit | Kind | Export or live | Place in the record |
|---|---|---|---|---|---|
| Lactate threshold heart rate | Running threshold heart rate | bpm | test, device estimate, or typed | FIT `zones_target` **uncertain** | `threshold_heart_rate`, sport `running` |
| Threshold pace | Running threshold pace | min/km | test or device estimate | not in a documented FIT field | `threshold_speed` in m/s when a source gives it |
| FTP | Cycling threshold power | W | device estimate or typed | FIT **uncertain** | `threshold_power`, sport `cycling` |
| Maximum heart rate | Zone setting | bpm | typed or device estimate | FIT **uncertain** | `maximum_heart_rate` |
| Readings, totals, labels | Standard FIT | — | — | export (FIT, TCX) | Section 1 |

## 9. Suunto

Suunto watches build heart-rate zones from maximum heart rate, heart-rate reserve, or
lactate threshold heart rate, and set pace and power zones per sport
([Suunto intensity zones](https://www.suunto.com/Support/Product-support/suunto_race/suunto_race/recording-an-exercise/intensity-zones/)).
Whether these settings reach a FIT file is **uncertain**. Readings and totals follow
section 1 when the app exports FIT (**uncertain** export path).

## 10. Wahoo

Wahoo SYSTM's 4DP profile has four values from the Full Frontal test: threshold power
(FTP), maximal aerobic power (MAP, about 5 minutes), anaerobic capacity (AC, about 1
minute), and neuromuscular power (NM, about 5 seconds). The test also sets threshold
heart rate
([Wahoo 4DP](https://support.wahoofitness.com/hc/en-us/articles/360021387420)).

| Source name | Meaning | Unit | Kind | Export or live | Place in the record |
|---|---|---|---|---|---|
| FTP | Threshold power | W | test (Full Frontal) or typed | live (Wahoo account); FIT `zones_target` from ELEMNT **uncertain** | `threshold_power`, sport `cycling`; basis in question 12 |
| LTHR | Threshold heart rate | bpm | test | live | `threshold_heart_rate`, sport `cycling` |
| MAP, AC, NM | Best power over about 5 min, 1 min, 5 s | W | test | live | Benchmark scores with a power result and a test length (D304), not intensity references |
| KICKR trainer in `device_info` | The trainer that measured power | — | — | export (FIT) | `machine_details` for `stationary_bike` |
| ELEMNT readings and totals | Standard FIT | — | — | export | Section 1 |

## 11. Hammerhead

Karoo writes standard FIT files with heart rate and power. Hammerhead says Karoo does
not write zone data in a form other platforms can read (section 1.10). The FTP and
maximum heart rate set on the Karoo therefore do not reach the file (**uncertain** for
current firmware). Readings and totals follow section 1. Developer fields from Karoo
extensions are common, so the developer data fix in section 1.1 matters here.

## 12. Zwift

Zwift writes FIT files with `file_id.manufacturer` = `zwift` (260). Users report rides
as `cycling` with `virtual_activity` (58) (**uncertain**; from user posts on the
[Zwift forum](https://forums.zwift.com/t/device-type-in-fit-file/9190), not a Zwift
document).

| Source name | Meaning | Unit | Kind | Place in the record |
|---|---|---|---|---|
| Record `power`, `cadence`, `heart_rate` | From the trainer and sensors | W, rpm, bpm | measured | Recordings; the trainer in `device_info` is the power device |
| Record `speed`, `distance`, `altitude` | Speed and distance in the game, computed from power, weight, and the virtual course | m/s, m, m | source estimate | Recordings marked as computed by Zwift, or left out (question 13) |
| Record `position_lat`, `position_long` | Position in the game world, placed on real map coordinates | degrees | source estimate | Not a route recording (question 13) |
| Zwift FTP | Set by the athlete, by a ramp or FTP test, or estimated by Zwift | W | typed, test, or device estimate | Not in the FIT file (**uncertain**); live only |
| `sport` + `sub_sport` | `cycling` + `virtual_activity` | — | source label | `cycling`, `stationary_bike` |

## 13. Concept2

Concept2 machines (RowErg, SkiErg, BikeErg) record through the PM5 monitor and the
ErgData app into the Logbook. The Logbook API documents the result and stroke format
([Concept2 Logbook API](https://log.concept2.com/developers/documentation/)). The
Logbook web site exports CSV per season and per workout, and FIT and TCX per workout
(**uncertain** column names).

| Source name | Meaning | Unit | Kind | Export or live | Place in the record |
|---|---|---|---|---|---|
| `type`: `rower`, `skierg`, `bike`, `dynamic`, `slides`, `water`, `snow`, `rollerski`, `paddle`, `multierg` | Machine or setting | — | source label | live; CSV `Type` column in export | `rower`, `dynamic`, `slides` → `rowing` + `rowing_machine`; `skierg` → `cross_country_skiing` + `ski_erg`; `bike` → `cycling` + `stationary_bike`; `water` → `rowing` + `none`; `snow`, `rollerski` → `cross_country_skiing` + `none` |
| Stroke `t` | Time since the start of the interval | tenths of a second | measured | live; per-workout CSV | Reading time (÷ 10); resets each interval |
| Stroke `d` | Distance since the start of the interval | decimetres | measured | live; per-workout CSV | Distance recording (÷ 10) |
| Stroke `p` | Pace per 500 m (rower, SkiErg) or per 1000 m (BikeErg) | tenths of a second | measured | live; per-workout CSV | Speed recording: 500 ÷ (`p` ÷ 10) m/s, or 1000 ÷ (`p` ÷ 10) for the BikeErg |
| Stroke `spm` | Stroke rate; for the BikeErg, crank rate | strokes/min; rpm | measured | live; CSV | Cadence recording |
| Stroke `hr` | Heart rate | bpm | measured | live; CSV | Heart-rate recording |
| Watts | Power the monitor shows, computed from pace | W | source estimate | per-workout CSV and FIT (**uncertain**); not in API strokes | Power recording marked as computed by the monitor (question 14) |
| `stroke_rate`, `heart_rate.average` / `max` / `min`, `calories_total`, `wattminutes_total`, `time` (tenths of a second), `distance` (m) | Workout totals | as named | source total | live; season CSV | `average_cadence`, heart-rate summaries, energy, work (watt-minutes × 0.06 = kJ) |
| `drag_factor` | Fan damper setting as measured | — | measured | live; CSV | Supplied; it describes the machine setting |
| `workout_type` | `JustRow`, `FixedDistanceSplits`, `FixedTimeInterval`, … | — | source label | live | Supplied; useful for benchmark matching |

Concept2 records no threshold. Its 2,000 m, 5,000 m, and other ranked pieces are
benchmark results, not intensity references.

## 14. Gaps

1. **Threshold pace and speed.** No file format examined has a documented field for
   it. Garmin, Coros, and Wahoo keep it in the account. `threshold_speed` can only
   come from the athlete, a test, or a live connection in 3.0.0.
2. **Typed, estimated, or tested.** No file says which. `basis: device` hides the
   difference. A Coros threshold from a fitness test and one the athlete typed look
   the same in the file.
3. **Settings outside FIT.** Apple, WHOOP, Oura, Strava, Polar, and Zwift keep heart-rate
   zones and maximum heart rate out of their export files.
4. **The current FIT reader.** It misreads files with developer fields and `float32`
   fields. This must be fixed first; otherwise new fields will be read from the wrong
   bytes.
5. **Strava originals.** `.fit.gz`, `.gpx.gz`, and `.tcx.gz` files are ignored today.
6. **Apple totals.** `WorkoutStatistics` is ignored, so newer exports may lose distance
   and energy totals.
7. **Estimated readings.** Apple running power, Zwift speed and position, Concept2
   watts, and Strava estimated power are computed by the source, not measured. The
   recording needs to say so.
8. **Machine labels.** No source labels an air bike. Ski erg needs the manufacturer.
   "Indoor run" does not say treadmill.

## Questions for the maintainer

1. **Which FIT setting message wins when several are present.** Options: (a)
   `zones_target`, then `time_in_zone` for the session, then `session.threshold_power`;
   (b) `time_in_zone` first, because it is what the device applied to this workout; (c)
   write each one that differs. I would pick (b). It is the value the session's scores
   used, and the others are usually the same number.
2. **Which sport and machine a FIT `zones_target` value gets.** Options: (a) the sport
   and machine of the session in the same file; (b) no sport, so it applies everywhere;
   (c) ask the athlete. I would pick (a). Garmin writes the settings of the profile that
   recorded the activity, and the spec requires a sport for threshold power and
   threshold heart rate.
3. **Whether a smart trainer with the athlete's own bike is `stationary_bike`.**
   Options: (a) yes; (b) add a `trainer` machine; (c) `unknown`. I would pick (a) for
   3.0.0. FIT and Apple cannot tell a trainer from a stationary bike, and a new machine
   value would need a decision.
4. **What to do with a device's resting heart rate setting** (`user_profile`
   field 8, `time_in_zone` field 12). Options: (a) leave it out and list it; (b) keep it
   as a supplied field on the workout; (c) write a measured point. I would pick (b).
   D301 says resting heart rate comes from measured readings, but percent-of-reserve
   zones need the setting to be checked.
5. **FIT `hiit` and Apple `CrossTraining` or `HighIntensityIntervalTraining` to
   `functional_fitness`.** Options: (a) map them; (b) `other` and ask. I would pick (a).
   AMRAP, EMOM, and Tabata are functional fitness formats.
6. **Where device temperature goes.** Options: (a) a temperature recording and session
   summaries only; (b) also `environment.temperature_c`. I would pick (a). A wrist
   sensor reads warm, and `environment` describes the surroundings. Weather service
   values from FIT, Apple, and Strava fill `environment`.
7. **Whether a session's average altitude fills `environment.altitude_m`.** Options:
   (a) yes, from `enhanced_avg_altitude`; (b) no, keep it a summary. I would pick (b).
   `environment` on an intensity reference means a value for given conditions, and a
   summary on every ride would blur that meaning.
8. **Whether `environment.indoor` is set from a machine label.** Options: (a) only from
   an explicit flag (Apple `HKIndoorWorkout`, Strava `trainer`); (b) also from FIT
   sub-sports such as `treadmill`. I would pick (a). A treadmill can be outdoors, and
   the spec says indoors does not mean a machine.
9. **How developer fields are read.** Options: (a) read those with a
   `native_mesg_num` and `native_field_num` as the standard field, and list the rest as
   left out; (b) also store named fields such as core temperature; (c) leave all out. I
   would pick (a). It covers Stryd power without guessing at unnamed fields.
10. **Strava power totals without measured power.** Options: (a) write them only when
    the original file has power readings; (b) write them as source estimates; (c) leave
    them out. I would pick (a). Strava's CSV does not say whether its power is
    estimated.
11. **Polar anaerobic threshold to `threshold_heart_rate`, and aerobic threshold.**
    Options: (a) anaerobic threshold becomes `threshold_heart_rate`, aerobic threshold is
    supplied; (b) add an `aerobic_threshold_heart_rate` quantity in a later version; (c)
    both kept as supplied. I would pick (a) now and (b) later. Polar's anaerobic
    threshold is the heart rate zones are anchored to, and there is no aerobic quantity
    in 3.0.0. Polar is a live source, so this can wait until a connection is built.
12. **Basis for a vendor test result such as Wahoo Full Frontal or the Coros Running
    Fitness Test.** Options: (a) `device`; (b) `test`, with the test workout as
    evidence. I would pick (b) when the test workout is in the record, and (a)
    otherwise. Spec 4.3 says `test` needs evidence.
13. **Zwift speed, distance, and position.** Options: (a) write speed and distance as
    recordings marked as computed by Zwift, and leave out position; (b) leave out all
    three; (c) store all three as readings. I would pick (a). Distance matters for
    workouts, but a position in a game world is not where the athlete was.
14. **Concept2 watts computed from pace.** Options: (a) store as a power recording
    marked as computed by the monitor; (b) leave out, because a calculation can rebuild
    it from pace. I would pick (a). Every erg user reads that number, and it is what the
    monitor showed.
15. **Ski erg sport.** Options: (a) `cross_country_skiing` with machine `ski_erg`; (b)
    `other` with machine `ski_erg`. I would pick (a). D295 keeps the body's activity in
    `sport` and the machine in `machine`.
