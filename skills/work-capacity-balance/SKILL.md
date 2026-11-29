---
name: work-capacity-balance
description: Tracks how much of the athlete's work capacity above threshold power is left through one workout, with the published exponential model, from the power recording and the threshold power and work capacity in effect. Use when someone asks how deep an interval session went, when they ran out, or for work_capacity_used targets. Needs both intensity references.
license: MIT
compatibility: Requires the ath CLI 3.0.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply work-capacity-balance --record <workout-session-id>.
metadata:
  version: "3.0.0"
  kind: calculation
---

# Work-capacity balance

How much of the work capacity above threshold power (W′) is left at each moment of a session, with the exponential model of Skiba et al. (2012).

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
ath apply work-capacity-balance --record <workout-session-id> --json
```

The threshold power and the work capacity are the `threshold_power` and
`work_capacity_above_threshold` intensity references in effect for the workout's
sport and machine on its day. Both are needed. `critical-power` estimates them
from rides.

## Method

Operation `work_capacity_balance_exponential` (Skiba et al., 2012).

1. The power recording is placed on a one-second grid. A reading holds its value until the next reading, for at most `max_gap_s`
seconds (default 5). A timer stop ends the hold. A second no reading holds is
uncovered. A stored zero is a value, not a gap.
2. Each second above threshold power `CP` spends `P − CP` joules.
3. Spent work recovers with time constant `τ = 546 · e^(−0.01 · D) + 316`
   seconds, where `D` is the mean of `CP − P` over the seconds below `CP`.
4. The balance at second `t` is `W′ − Σ spent(u) · e^(−(t − u) / τ)`. An
   uncovered second spends nothing, and recovery goes on through it.

## Reading the result

| Field | Meaning |
|---|---|
| `minimum_balance_kj`, `minimum_at` | The lowest balance and when it came. |
| `final_balance_kj` | The balance at the end. |
| `seconds_below_zero` | Seconds with a negative balance: more than the model's capacity was spent. |
| `time_constant_s`, `mean_shortfall_below_threshold_w` | `τ` and `D`. |
| `threshold`, `capacity` | The two intensity references used. |

A balance below zero means the threshold or the capacity in effect is too low
for this athlete, not that the athlete did the impossible. Say so.

## Limits

- The model was fitted on cycling. Its recovery constant is less certain for
  other sports.
- Field estimates of W′ carry large errors, about 27 % in one study. Treat the
  balance as a guide.

## Worked example

Threshold 250 W and capacity 20 kJ. One minute at 350 W, then one minute at
150 W, one reading every 5 seconds. The minute above threshold spends 100 J a
second. Below threshold the shortfall is 100 W, so `τ = 546 · e^(−1) + 316 =
516.8622` s. The balance falls to 14.3297 kJ at 60 s and recovers to 14.9119 kJ
by the last reading.

```json ath-example
{
  "records": [
    {
      "id": "w",
      "record_type": "workout_session",
      "start": "2026-10-01T10:00:00.000Z",
      "end": "2026-10-01T10:02:00.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "cp",
      "record_type": "intensity_reference",
      "quantity": "threshold_power",
      "value": 250,
      "unit": "W",
      "sport": "cycling",
      "machine": "none",
      "effective_date": "2026-09-01",
      "basis": "set",
      "method": "athlete_statement"
    },
    {
      "id": "wp",
      "record_type": "intensity_reference",
      "quantity": "work_capacity_above_threshold",
      "value": 20,
      "unit": "kJ",
      "sport": "cycling",
      "machine": "none",
      "effective_date": "2026-09-01",
      "basis": "set",
      "method": "athlete_statement"
    },
    {
      "id": "p",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-01T10:00:00.000Z",
      "workout": "w",
      "every_s": 5,
      "values": [
        350,
        350,
        350,
        350,
        350,
        350,
        350,
        350,
        350,
        350,
        350,
        350,
        150,
        150,
        150,
        150,
        150,
        150,
        150,
        150,
        150,
        150,
        150,
        150
      ]
    }
  ],
  "apply": "w",
  "result": {
    "threshold": {
      "record_id": "cp",
      "revision": 1,
      "value": 250,
      "unit": "W",
      "basis": "set",
      "method": "athlete_statement",
      "effective_date": "2026-09-01",
      "sport": "cycling"
    },
    "capacity": {
      "record_id": "wp",
      "revision": 1,
      "value": 20,
      "unit": "kJ",
      "basis": "set",
      "method": "athlete_statement",
      "effective_date": "2026-09-01",
      "sport": "cycling"
    },
    "minimum_balance_kj": 14.3297,
    "minimum_at": "2026-10-01T10:01:00.000Z",
    "final_balance_kj": 14.9119,
    "seconds_below_zero": 0,
    "time_constant_s": 516.8622,
    "mean_shortfall_below_threshold_w": 100,
    "uncovered_seconds": 0,
    "max_gap_s": 5
  }
}
```

## Related

`power-zones` reads the same threshold. `critical-power` estimates the threshold and the capacity. `plan-against-result` compares planned work-capacity targets with laps.

```ath-calculation
name: work-capacity-balance
use: work_capacity_balance_exponential
max_gap_s: 5
```
