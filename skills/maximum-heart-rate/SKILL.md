---
name: maximum-heart-rate
description: Estimates the athlete's maximum heart rate two labelled ways: the highest heart rate held for 5 seconds in their own recordings of the past year, which is a lower bound, or the age formula 208 minus 0.7 times age, which may be about 10 bpm off and runs only when the athlete asks. Use when no maximum heart rate is in effect and zones or loads need one. Never saved without the athlete's yes.
license: MIT
compatibility: Requires the ath CLI 3.0.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply maximum-heart-rate --set end_date=<date>.
metadata:
  version: "3.0.0"
  kind: calculation
---

# Maximum heart rate

A labelled estimate of maximum heart rate, for when none is in effect (D318, D320).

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
ath apply maximum-heart-rate --json
ath apply maximum-heart-rate --set sport=running --json
ath apply maximum-heart-rate --set operation=age_formula_208_minus_0_7_age --json
```

The default reads every heart-rate recording of the 365 days ending on `end_date`
(default today). `sport` limits it to one sport. The age formula reads the birth
year in the athlete profile; run it only when the athlete asks for it or agrees to
it (D320).

## Saving a result

Nothing is saved until a person asks. `--save` previews the `calculation_result`
the run would save; `--save --yes` saves it. The result lists
`references_to_save`: the intensity references a person may save, each with its
value, unit, sport, machine, date, basis, and method. Save one only after the
person confirms everything in `confirm_before_saving`, with `ath log` and an
`intensity_reference` record whose evidence is the saved calculation result (or,
for a test or recorded value, the evidence the reference lists). Neither estimate is saved without the athlete's yes, even when
the athlete chose not to be asked other questions (D298, D320).

## Method

Operation `highest_heart_rate_held_5_s` (maximum heart-rate study 8.2):

1. Readings from 30 to 250 bpm are sorted by time.
2. A run starts at a reading and ends at the first reading at least 5 s later,
   with no gap over 5 s. Its held value is the lowest reading in it.
3. In a running workout with a step-rate recording, a run whose every reading is
   within 2 of the step rate is left out: the watch was probably counting steps.
4. The answer is the highest held value of any workout, saved with `basis:
   recorded`. It is a lower bound: an ordinary session rarely reaches the true
   maximum.

Operation `age_formula_208_minus_0_7_age` (study 8.1): `208 − 0.7 × age`, worked in
tenths of a bpm and rounded half up, for ages 18 to 80. Age is the year minus the
birth year, so it can be one year high. Saved with `basis: model`.

## Reading the result

| Field | Meaning |
|---|---|
| `result.maximum_heart_rate_bpm` | The estimate. |
| `result.lower_bound`, `result.found_in` | For the held value: that it is a lower bound, and the workout, recording, and time it came from. |
| `result.excluded` | Runs left out because they matched the step rate. |
| `result.typical_error_bpm` | For the age formula: about 10 bpm. |

Always say which it is: "the highest you held for 5 seconds this year, so your true
maximum is at least this", or "an age estimate that may be about 10 bpm off".

## Limits

- A chest strap reads heart rate better than a wrist sensor in hard efforts.
- Maximum heart rate differs between sports; a running maximum is usually higher
  than a cycling one.
- Not medical advice. A maximal test is hard exercise; check with a doctor first
  when unsure.

## Worked example

A run with 60 s at 150 bpm, 8 s at 186 bpm, and 60 s at 160 bpm, and a step rate
of 170, 186, and 172 steps a minute over the same stretches. Every run inside the
186 bpm stretch matches the step rate, so it is left out. The highest held value
left is 160 bpm.

```json ath-example
{
  "records": [
    {
      "id": "run",
      "record_type": "workout_session",
      "start": "2026-10-10T07:00:00.000Z",
      "end": "2026-10-10T07:30:00.000Z",
      "sport": "running",
      "machine": "none"
    },
    {
      "id": "hr",
      "record_type": "device_recording",
      "quantity": "heart_rate",
      "start": "2026-10-10T07:00:00.000Z",
      "workout": "run",
      "steady": [
        [
          60,
          150
        ],
        [
          8,
          186
        ],
        [
          60,
          160
        ]
      ]
    },
    {
      "id": "steps",
      "record_type": "device_recording",
      "quantity": "cadence",
      "unit": "steps/min",
      "start": "2026-10-10T07:00:00.000Z",
      "workout": "run",
      "steady": [
        [
          60,
          170
        ],
        [
          8,
          186
        ],
        [
          60,
          172
        ]
      ]
    }
  ],
  "set": {
    "end_date": "2026-10-31"
  },
  "result_includes": {
    "operation": "highest_heart_rate_held_5_s",
    "result": {
      "maximum_heart_rate_bpm": 160,
      "lower_bound": true
    }
  }
}
```

With no step-rate recording, the 186 bpm stretch counts: 186 bpm.

```json ath-example
{
  "records": [
    {
      "id": "run",
      "record_type": "workout_session",
      "start": "2026-10-10T07:00:00.000Z",
      "end": "2026-10-10T07:30:00.000Z",
      "sport": "running",
      "machine": "none"
    },
    {
      "id": "hr",
      "record_type": "device_recording",
      "quantity": "heart_rate",
      "start": "2026-10-10T07:00:00.000Z",
      "workout": "run",
      "steady": [
        [
          60,
          150
        ],
        [
          8,
          186
        ],
        [
          60,
          160
        ]
      ]
    }
  ],
  "set": {
    "end_date": "2026-10-31"
  },
  "result_includes": {
    "result": {
      "maximum_heart_rate_bpm": 186
    }
  }
}
```

The age formula for an athlete born in 1986, on 31 October 2026: age 40, so
2080 − 7 × 40 = 1800 tenths, 180 bpm (study 8.1).

```json ath-example
{
  "records": [
    {
      "id": "me",
      "record_type": "athlete_profile",
      "birth_year": 1986
    }
  ],
  "set": {
    "operation": "age_formula_208_minus_0_7_age",
    "end_date": "2026-10-31"
  },
  "result_includes": {
    "result": {
      "maximum_heart_rate_bpm": 180,
      "age_years": 40,
      "typical_error_bpm": 10
    },
    "references_to_save": [
      {
        "quantity": "maximum_heart_rate",
        "value": 180,
        "unit": "bpm",
        "effective_date": "2026-10-31",
        "basis": "model",
        "method": "age_formula_208_minus_0_7_age",
        "evidence": [],
        "note": "An age estimate; it may be about 10 bpm off."
      }
    ]
  }
}
```

## Related

`heart-rate-zones` and `training-load-heart-rate` use the saved maximum.

```ath-calculation
name: maximum-heart-rate
use: threshold_methods
operation: highest_heart_rate_held_5_s
operation: age_formula_208_minus_0_7_age
max_gap_s: 5
```
