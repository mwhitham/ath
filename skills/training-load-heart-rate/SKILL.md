---
name: training-load-heart-rate
description: Computes Banister's heart-rate training load (TRIMP) for one workout from its heart rate, the maximum heart rate in effect that day, the latest measured resting heart rate on or before it, and the athlete's sex-specific weighting. Use when someone asks how much load a session put on them by heart rate, or wants to compare the internal load of two sessions or weeks. Not for load from the athlete's own effort rating (use training-load-effort) or time in zones (use heart-rate-zones).
license: MIT
compatibility: Requires the ath CLI 3.0.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply training-load-heart-rate --record <workout-session-id>.
metadata:
  version: "3.0.0"
  kind: calculation
---

# Training load from heart rate

Banister's training impulse: minutes weighted by how far heart rate sits between resting and maximum.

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
ath apply training-load-heart-rate --record <workout-session-id> --json
```

The maximum is the `maximum_heart_rate` intensity reference in effect on the
workout's day, as for `heart-rate-zones`. The resting heart rate is the latest
measured `resting_heart_rate` on or before that day. Neither is estimated. The
weighting needs the athlete's sex in the profile; it is not guessed.

## Method

Operation `banister_trimp_from_references` (D240's arithmetic with its inputs
read from the record, D301, D302).

1. Heart rate comes from the workout's heart-rate recording, else from its
   `heart_rate_samples`. Each reading lasts until the next, at most 60 s.
2. For each covered stretch, `reserve = (bpm − resting) / (maximum − resting)`,
   held between 0 and 1.
3. Load adds `minutes × reserve × coefficient × e^(exponent × reserve)`, with
   coefficient 0.64 and exponent 1.92 for men, 0.86 and 1.67 for women.

## Reading the result

| Field | Meaning |
|---|---|
| `load` | The training impulse, to one decimal. |
| `weighting`, `coefficient`, `exponent` | The weighting used. |
| `covered_minutes`, `uncovered_minutes` | Time the readings cover, and time they do not. |
| `maximum`, `resting` | The intensity reference and the measurement used. |

Compare loads of the same athlete only. The number has no meaning across
athletes.

## Limits

- A wrong maximum or resting value moves every load.
- Heart rate lags short efforts, so loads for intermittent work run low.

## Worked example

A 10-minute effort, one reading a minute at 110, 125, 135, 145, 150, 160, 165,
172, 178, and 182 bpm, with a measured resting heart rate of 50 that morning and a
maximum of 190 bpm. For a female athlete the weighted minutes add up to 23.2.

```json ath-example
{
  "records": [
    {
      "id": "me",
      "record_type": "athlete_profile",
      "sex": "female"
    },
    {
      "id": "w",
      "record_type": "workout_session",
      "start": "2026-10-01T10:00:00.000Z",
      "end": "2026-10-01T10:10:00.000Z",
      "sport": "running",
      "machine": "none"
    },
    {
      "id": "max",
      "record_type": "intensity_reference",
      "quantity": "maximum_heart_rate",
      "value": 190,
      "unit": "bpm",
      "effective_date": "2026-09-01",
      "basis": "set",
      "method": "athlete_statement"
    },
    {
      "id": "rest",
      "record_type": "point_measurement",
      "quantity": "resting_heart_rate",
      "at": "2026-10-01T06:00:00.000Z",
      "value": 50
    },
    {
      "id": "hr",
      "record_type": "device_recording",
      "quantity": "heart_rate",
      "start": "2026-10-01T10:00:00.000Z",
      "workout": "w",
      "every_s": 60,
      "values": [
        110,
        125,
        135,
        145,
        150,
        160,
        165,
        172,
        178,
        182
      ]
    }
  ],
  "apply": "w",
  "result": {
    "load": 23.2,
    "weighting": "female",
    "coefficient": 0.86,
    "exponent": 1.67,
    "covered_minutes": 10,
    "uncovered_minutes": 0,
    "maximum": {
      "record_id": "max",
      "revision": 1,
      "value": 190,
      "unit": "bpm",
      "basis": "set",
      "method": "athlete_statement",
      "effective_date": "2026-09-01"
    },
    "resting": {
      "record_id": "rest",
      "revision": 1,
      "bpm": 50,
      "recorded_at": "2026-10-01T06:00:00.000Z"
    },
    "heart_rate_from": "heart_rate recording"
  }
}
```

## Related

`heart-rate-zones` splits the same readings into zones. `training-load-effort` uses the athlete's rating instead.

```ath-calculation
name: training-load-heart-rate
use: banister_trimp_from_references
max_gap_ms: 60000
male_coefficient: 0.64
male_exponent: 1.92
female_coefficient: 0.86
female_exponent: 1.67
```
