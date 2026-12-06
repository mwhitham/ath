---
name: critical-power
description: Estimates threshold power and the work capacity above it from the athlete's own best efforts: four published critical power fits, two fixed-fraction rules, the 3-minute all-out cycling and rowing tests, and best 1- and 5-second peak power. Use when someone asks what their threshold power or FTP is from their rides, or wants to set power zones from data. Results are shown first and saved only when a person asks.
license: MIT
compatibility: Requires the ath CLI 3.2.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply critical-power --set sport=<sport> --set machine=<machine>.
metadata:
  version: "3.2.0"
  kind: calculation
---

# Critical power

Threshold power (critical power) and the work capacity above it, from the athlete's own rides (D309, D322).

## Before the first ath command

This skill runs `ath`, the Athletic Standard program, version 3.2.0 or later.
Check it once with `ath --version`.

- If `ath` is not found, it is not installed. It comes from the npm package
  `athleticstandard`. The npm package named `ath` is a different program. Install it
  with `npm install -g athleticstandard`, which needs Node.js 22 or later. Other ways
  to install it are at https://www.npmjs.com/package/athleticstandard.
- If the version is older than 3.2.0, update it with `ath --update`.
- Install or update only after the person agrees. Then run `ath --version` again. If
  it is still older than 3.2.0, say so and stop.

If the answer needs the athlete's records or a calculation and `ath` cannot run, stop.
Tell the person what is missing and how to fix it. Do not read the database another
way or do the calculation yourself: the calculations and their checks run only in
`ath`. For any other message from `ath`, follow what it says, and ask before anything
that creates or changes a file.

## Run it

```sh
ath apply critical-power --set sport=cycling --set machine=none --json
ath apply critical-power --set operation=critical_power_hyperbolic --set sport=cycling --set machine=stationary_bike --json
ath apply critical-power --set operation=three_minute_all_out_cycling_test --record <test-workout-id> --set test_start=<UTC instant> --json
```

`--set operation=` chooses the method; the first listed below is the default.
`sport` and `machine` choose which workouts count; `machine: unknown` never does
(D295). `window_days` (default 90), `end_date` (default today), `durations_s` (a
comma list), `fraction`, and `efforts_confirmed_maximal` are the other parameters.
The 3-minute tests read one workout a person names, from `test_start` or a
`lap`.

## Saving a result

Nothing is saved until a person asks. `--save` previews the `calculation_result`
the run would save; `--save --yes` saves it. The result lists
`references_to_save`: the intensity references a person may save, each with its
value, unit, sport, machine, date, basis, and method. Save one only after the
person confirms everything in `confirm_before_saving`, with `ath log` and an
`intensity_reference` record whose evidence is the saved calculation result (or,
for a test or recorded value, the evidence the reference lists). A fit marked
`fit_acceptable: false` lists nothing to save. When efforts were not confirmed as
maximal, a saved reference keeps the note "efforts not confirmed as maximal".

## Method

Each operation is the arithmetic of `build-history/v3.0.0/appendix/thresholds-from-rides-study.md`
and `threshold-methods-supplement.md`, under its own name (D230):

| `operation` | What it does | Basis |
|---|---|---|
| `critical_power_linear_work_time` | Least squares of work against time, best efforts at 180 to 1200 s | `model` |
| `critical_power_linear_inverse_time` | Least squares of power against 1/time | `model` |
| `critical_power_hyperbolic` | Nonlinear fit of time against power | `model` |
| `critical_power_three_parameter` | Nonlinear fit with a time offset, efforts from 30 s | `model` |
| `fraction_of_best_20_minute_power` | A fraction, default 0.95, of the best 1200 s | `model` |
| `fraction_of_best_8_minute_power` | A fraction, default 0.90, of the best 480 s | `model` |
| `three_minute_all_out_cycling_test` | Mean power over the last 30 s of a 180 s all-out effort | `test` |
| `three_minute_all_out_rowing_test` | The same test on a rowing machine | `test` |
| `best_1_second_power`, `best_5_second_power` | The highest 1 s or 5 s mean power | `recorded` |

Best efforts come from the power recordings of every workout with the sport and
machine that starts in the window, under the best-efforts gap rule: a reading
holds until the next for at most `max_gap_s` seconds, and an effort counts only
when every second is held (D306).

## Reading the result

| Field | Meaning |
|---|---|
| `result` | The method's values with the names and units of its study, such as `threshold_power` in W and `work_capacity_above_threshold` in kJ, with standard errors and `fit_acceptable`. |
| `efforts` | Each best effort: duration, mean, start, end, recording, workout, and source. |
| `labels` | `rides_used`, `overlapping_efforts`, and `sources_used`. |
| `references_to_save` | What a person may save, and `confirm_before_saving`: what they must confirm. |
| `missing` | Why a method refused, such as "needs a best effort of 720 s or longer". |

Say which method gave the value, and whether the efforts were confirmed as maximal.
A best effort from a group ride or a steady climb is not maximal.

## Limits

- Efforts that were not maximal give a threshold that is too low and a work
  capacity that is too high.
- Field estimates of work capacity have large errors, about 27 % in one study.
- The 3-minute tests are valid only when the athlete goes all out from the first
  second.

## Worked example

Four rides in the 90 days before 31 October: best efforts of 360 W for 180 s,
298 W for 420 s, 278 W for 720 s, and 266 W for 1200 s (main study 7.1). Work
against time gives a critical power of 249.3354 W and 20.2487 kJ above it, with
standard errors of 0.2234 % and 2.0247 %, so the fit is acceptable.

```json ath-example
{
  "records": [
    {
      "id": "r1",
      "record_type": "workout_session",
      "start": "2026-10-05T08:00:00.000Z",
      "end": "2026-10-05T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r1-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-05T08:10:00.000Z",
      "workout": "r1",
      "steady": [
        [
          180,
          360
        ]
      ]
    },
    {
      "id": "r2",
      "record_type": "workout_session",
      "start": "2026-10-12T08:00:00.000Z",
      "end": "2026-10-12T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r2-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-12T08:10:00.000Z",
      "workout": "r2",
      "steady": [
        [
          420,
          298
        ]
      ]
    },
    {
      "id": "r3",
      "record_type": "workout_session",
      "start": "2026-10-19T08:00:00.000Z",
      "end": "2026-10-19T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r3-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-19T08:10:00.000Z",
      "workout": "r3",
      "steady": [
        [
          720,
          278
        ]
      ]
    },
    {
      "id": "r4",
      "record_type": "workout_session",
      "start": "2026-10-26T08:00:00.000Z",
      "end": "2026-10-26T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r4-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-26T08:10:00.000Z",
      "workout": "r4",
      "steady": [
        [
          1200,
          266
        ]
      ]
    }
  ],
  "set": {
    "sport": "cycling",
    "machine": "none",
    "end_date": "2026-10-31"
  },
  "result_includes": {
    "operation": "critical_power_linear_work_time",
    "period_start": "2026-08-03",
    "period_end": "2026-10-31",
    "result": {
      "threshold_power": 249.3354,
      "work_capacity_above_threshold": 20.2487,
      "threshold_power_standard_error_pct": 0.2234,
      "work_capacity_above_threshold_standard_error_pct": 2.0247,
      "fit_acceptable": true
    },
    "labels": {
      "rides_used": 4,
      "overlapping_efforts": 0,
      "sources_used": 1
    }
  }
}
```

The same rides with the fraction rule: 0.95 of the best 1200 s, 266 W, is
252.7 W (main study 7.4).

```json ath-example
{
  "records": [
    {
      "id": "r1",
      "record_type": "workout_session",
      "start": "2026-10-05T08:00:00.000Z",
      "end": "2026-10-05T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r1-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-05T08:10:00.000Z",
      "workout": "r1",
      "steady": [
        [
          180,
          360
        ]
      ]
    },
    {
      "id": "r2",
      "record_type": "workout_session",
      "start": "2026-10-12T08:00:00.000Z",
      "end": "2026-10-12T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r2-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-12T08:10:00.000Z",
      "workout": "r2",
      "steady": [
        [
          420,
          298
        ]
      ]
    },
    {
      "id": "r3",
      "record_type": "workout_session",
      "start": "2026-10-19T08:00:00.000Z",
      "end": "2026-10-19T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r3-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-19T08:10:00.000Z",
      "workout": "r3",
      "steady": [
        [
          720,
          278
        ]
      ]
    },
    {
      "id": "r4",
      "record_type": "workout_session",
      "start": "2026-10-26T08:00:00.000Z",
      "end": "2026-10-26T09:00:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "r4-power",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-26T08:10:00.000Z",
      "workout": "r4",
      "steady": [
        [
          1200,
          266
        ]
      ]
    }
  ],
  "set": {
    "operation": "fraction_of_best_20_minute_power",
    "sport": "cycling",
    "machine": "none",
    "end_date": "2026-10-31"
  },
  "result_includes": {
    "operation": "fraction_of_best_20_minute_power",
    "result": {
      "threshold_power": 252.7
    }
  }
}
```

## Related

`critical-speed` does the same for running and swimming speed. `power-zones` and `work-capacity-balance` use the saved values. `best-efforts` lists one workout's best efforts.

```ath-calculation
name: critical-power
use: threshold_methods
operation: critical_power_linear_work_time
operation: critical_power_linear_inverse_time
operation: critical_power_hyperbolic
operation: critical_power_three_parameter
operation: fraction_of_best_20_minute_power
operation: fraction_of_best_8_minute_power
operation: three_minute_all_out_cycling_test
operation: three_minute_all_out_rowing_test
operation: best_1_second_power
operation: best_5_second_power
max_gap_s: 5
```
