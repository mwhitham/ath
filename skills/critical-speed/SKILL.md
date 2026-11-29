---
name: critical-speed
description: Estimates threshold speed and the distance that can be covered above it from the athlete's own best efforts: four published critical speed fits, the 3-minute all-out running test, critical swim speed from 400 m and 200 m, and the 30-minute running time trial, which also gives threshold heart rate. Use when someone asks for their threshold pace or speed from their runs or swims. Results are shown first and saved only when a person asks.
license: MIT
compatibility: Requires the ath CLI 3.0.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply critical-speed --set sport=<sport> --set machine=<machine>.
metadata:
  version: "3.0.0"
  kind: calculation
---

# Critical speed

Threshold speed (critical speed) and the distance above it, from the athlete's own runs and swims (D309, D319, D322).

## Before the first ath command

This skill runs `ath`, the Athletic Standard program, version 3.0.0 or later.
Check it once with `ath --version`.

- If `ath` is not found, it is not installed. It comes from the npm package
  `athleticstandard`. The npm package named `ath` is a different program. Install it
  with `npm install -g athleticstandard`, which needs Node.js 22 or later. Other ways
  to install it are at https://www.npmjs.com/package/athleticstandard.
- If the version is older than 3.0.0, update it with `ath --update`.
- Install or update only after the person agrees. Then run `ath --version` again. If
  it is still older than 3.0.0, say so and stop.

If the answer needs the athlete's records or a calculation and `ath` cannot run, stop.
Tell the person what is missing and how to fix it. Do not read the database another
way or do the calculation yourself: the calculations and their checks run only in
`ath`. For any other message from `ath`, follow what it says, and ask before anything
that creates or changes a file.

## Run it

```sh
ath apply critical-speed --set sport=running --set machine=none --json
ath apply critical-speed --set operation=thirty_minute_running_time_trial --record <test-workout-id> --set test_start=<UTC instant> --json
ath apply critical-speed --set operation=critical_swim_speed_400_and_200_m --record <workout-id> --set lap_400="lap 2" --set lap_200="lap 4" --json
```

`--set operation=` chooses the method; the first listed below is the default. The
other parameters are those of `critical-power`. The swim test reads two laps of
one workout, or the 200 m lap of a second workout named with `workout_200`.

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

| `operation` | What it does | Basis |
|---|---|---|
| `critical_speed_linear_distance_time` | Least squares of distance against time | `model` |
| `critical_speed_linear_inverse_time` | Least squares of speed against 1/time | `model` |
| `critical_speed_hyperbolic` | Nonlinear fit of time against speed | `model` |
| `critical_speed_three_parameter` | Nonlinear fit with a time offset | `model` |
| `three_minute_all_out_running_test` | Speed over the last 30 s of a 180 s all-out run | `test` |
| `critical_swim_speed_400_and_200_m` | `(400 − 200) / (T400 − T200)` | `test` |
| `thirty_minute_running_time_trial` | Mean speed and heart rate over 30 minutes | `test` |

The fits read the speed recordings of every workout with the sport and machine in
the window, under the best-efforts gap rule (D306). The distance above threshold
is saved as `distance_capacity_above_threshold` (D319).

## Reading the result

| Field | Meaning |
|---|---|
| `result` | `threshold_speed` in m/s, `distance_above_threshold` in m, standard errors, and `fit_acceptable`. |
| `efforts`, `labels` | As for `critical-power`. |
| `references_to_save` | What a person may save, and `confirm_before_saving`. |

Give speed as pace when the person thinks in pace: 4.05 m/s is 4:07 per km.

## Limits

- Hills, wind, and surface change speed at the same effort. Efforts on a track or
  flat road compare best.
- A treadmill's speed is the belt's setting, not a measurement of the runner.
- The distance above threshold is less reliable than the speed.

## Worked example

Four runs before 31 October: best speeds of 5.0 m/s for 180 s, 4.5 for 420 s, 4.3
for 720 s, and 4.2 for 1200 s (main study 7.5). Distance against time gives a
critical speed of 4.0537 m/s and 177.6522 m above it.

```json ath-example
{
  "records": [
    {
      "id": "run1",
      "record_type": "workout_session",
      "start": "2026-10-05T08:00:00.000Z",
      "end": "2026-10-05T09:00:00.000Z",
      "sport": "running",
      "machine": "none"
    },
    {
      "id": "run1-speed",
      "record_type": "device_recording",
      "quantity": "speed",
      "start": "2026-10-05T08:10:00.000Z",
      "workout": "run1",
      "steady": [
        [
          180,
          5.0
        ]
      ]
    },
    {
      "id": "run2",
      "record_type": "workout_session",
      "start": "2026-10-12T08:00:00.000Z",
      "end": "2026-10-12T09:00:00.000Z",
      "sport": "running",
      "machine": "none"
    },
    {
      "id": "run2-speed",
      "record_type": "device_recording",
      "quantity": "speed",
      "start": "2026-10-12T08:10:00.000Z",
      "workout": "run2",
      "steady": [
        [
          420,
          4.5
        ]
      ]
    },
    {
      "id": "run3",
      "record_type": "workout_session",
      "start": "2026-10-19T08:00:00.000Z",
      "end": "2026-10-19T09:00:00.000Z",
      "sport": "running",
      "machine": "none"
    },
    {
      "id": "run3-speed",
      "record_type": "device_recording",
      "quantity": "speed",
      "start": "2026-10-19T08:10:00.000Z",
      "workout": "run3",
      "steady": [
        [
          720,
          4.3
        ]
      ]
    },
    {
      "id": "run4",
      "record_type": "workout_session",
      "start": "2026-10-26T08:00:00.000Z",
      "end": "2026-10-26T09:00:00.000Z",
      "sport": "running",
      "machine": "none"
    },
    {
      "id": "run4-speed",
      "record_type": "device_recording",
      "quantity": "speed",
      "start": "2026-10-26T08:10:00.000Z",
      "workout": "run4",
      "steady": [
        [
          1200,
          4.2
        ]
      ]
    }
  ],
  "set": {
    "sport": "running",
    "machine": "none",
    "end_date": "2026-10-31"
  },
  "result_includes": {
    "operation": "critical_speed_linear_distance_time",
    "result": {
      "threshold_speed": 4.0537,
      "distance_above_threshold": 177.6522,
      "fit_acceptable": true
    }
  }
}
```

## Related

`critical-power` does the same for power.

```ath-calculation
name: critical-speed
use: threshold_methods
operation: critical_speed_linear_distance_time
operation: critical_speed_linear_inverse_time
operation: critical_speed_hyperbolic
operation: critical_speed_three_parameter
operation: three_minute_all_out_running_test
operation: critical_swim_speed_400_and_200_m
operation: thirty_minute_running_time_trial
max_gap_s: 5
```
