---
name: plan-against-result
description: Compares each block of a planned session with the lap of the completed workout that carried it out: planned and actual duration and distance, and each power, heart-rate, speed, or cadence target against the lap's average, with percent targets worked out from the intensity reference in effect. Use when someone asks whether they hit the plan.
license: MIT
compatibility: Requires the ath CLI 3.1.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply plan-against-result --record <planned-session-id>.
metadata:
  version: "3.1.0"
  kind: calculation
---

# Plan against result

Each planned block against the lap that carried it out, in order.

## Before the first ath command

This skill runs `ath`, the Athletic Standard program, version 3.1.0 or later.
Check it once with `ath --version`.

- If `ath` is not found, it is not installed. It comes from the npm package
  `athleticstandard`. The npm package named `ath` is a different program. Install it
  with `npm install -g athleticstandard`, which needs Node.js 22 or later. Other ways
  to install it are at https://www.npmjs.com/package/athleticstandard.
- If the version is older than 3.1.0, update it with `ath --update`.
- Install or update only after the person agrees. Then run `ath --version` again. If
  it is still older than 3.1.0, say so and stop.

If the answer needs the athlete's records or a calculation and `ath` cannot run, stop.
Tell the person what is missing and how to fix it. Do not read the database another
way or do the calculation yourself: the calculations and their checks run only in
`ath`. For any other message from `ath`, follow what it says, and ask before anything
that creates or changes a file.

## Run it

```sh
ath records list --type planned_session --limit 10000 --json
ath apply plan-against-result --record <planned-session-id> --json
```

The planned session must name its `completed_workout_session_id`. A target
written as a percent is worked out from the intensity reference it pins, or else
from the one in effect when the workout started (D300).

## Method

Operation `planned_blocks_against_laps`.

1. The planned blocks are listed in the order they are done. A `rounds` group
   repeats its blocks `round_count` times; any other group is one step.
2. The first step pairs with the first lap of the workout, the second with the
   second, and so on.
3. Each target compares with the lap's average: `average_power`,
   `average_heart_rate`, `average_speed`, or `average_cadence`. A value from
   `low` to `high`, inclusive, is within the target.
4. A target with no measured lap value, or a percent target with no reference in
   effect, is listed as not measured.

## Reading the result

| Field | Meaning |
|---|---|
| `blocks` | One per planned step: its title, its lap, planned and actual duration and distance, and its targets. |
| `targets[].within` | True inside the target, false outside, null when not measured. |
| `targets_met`, `targets_missed`, `targets_not_measured` | Counts over every target. |
| `laps_without_block` | Laps after the last planned step. |

Say which blocks missed and by how much. A lap that started late shifts every
pairing after it; check the lap labels before drawing conclusions.

## Limits

- Pairing is by position. A lap pressed by mistake shifts the pairing.
- Lap averages hide how the effort was paced inside the lap.
- Effort and load targets have no measured value in a lap.

## Worked example

A plan of a 10-minute warm-up and two rounds of 5 minutes at 105 to 110 % of a
250 W threshold, so 262.5 to 275 W. The laps average 270 W and 280 W: the first
round is within its target and the second is above it.

```json ath-example
{
  "records": [
    {
      "id": "w",
      "record_type": "workout_session",
      "start": "2026-10-01T10:00:00.000Z",
      "end": "2026-10-01T10:20:00.000Z",
      "sport": "cycling",
      "machine": "none",
      "segments": [
        {
          "label": "lap 1",
          "start_offset_ms": 0,
          "end_offset_ms": 600000,
          "source_reported_summaries": []
        },
        {
          "label": "lap 2",
          "start_offset_ms": 600000,
          "end_offset_ms": 900000,
          "source_reported_summaries": [
            {
              "summary_type": "average_power",
              "standard_value": 270,
              "standard_unit": "W",
              "input_value": 270,
              "input_unit": "W"
            }
          ]
        },
        {
          "label": "lap 3",
          "start_offset_ms": 900000,
          "end_offset_ms": 1200000,
          "source_reported_summaries": [
            {
              "summary_type": "average_power",
              "standard_value": 280,
              "standard_unit": "W",
              "input_value": 280,
              "input_unit": "W"
            }
          ]
        }
      ]
    },
    {
      "id": "t",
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
      "id": "plan",
      "record_type": "planned_session",
      "title": "Threshold intervals",
      "scheduled_date": "2026-10-01",
      "completion_status": "completed",
      "sport": "cycling",
      "machine": "none",
      "completed_workout": "w",
      "blocks": [
        {
          "block_type": "warmup",
          "title": "Warm up",
          "planned_duration_s": 600
        },
        {
          "block_type": "group",
          "title": "Intervals",
          "group_format": "rounds",
          "round_count": 2,
          "blocks": [
            {
              "block_type": "work",
              "title": "Hard",
              "planned_duration_s": 300,
              "targets": [
                {
                  "quantity": "power",
                  "low": 105,
                  "high": 110,
                  "unit": "%",
                  "relative_to": "threshold_power"
                }
              ]
            }
          ]
        }
      ]
    }
  ],
  "apply": "plan",
  "result": {
    "workout_id": "w",
    "laps_without_block": 0,
    "targets_met": 1,
    "targets_missed": 1,
    "targets_not_measured": 0,
    "blocks": [
      {
        "block": "Warm up",
        "lap": "lap 1",
        "planned_duration_s": 600,
        "actual_duration_s": 600,
        "planned_distance_m": null,
        "actual_distance_m": null,
        "targets": []
      },
      {
        "block": "Hard",
        "lap": "lap 2",
        "planned_duration_s": 300,
        "actual_duration_s": 300,
        "planned_distance_m": null,
        "actual_distance_m": null,
        "targets": [
          {
            "quantity": "power",
            "low": 262.5,
            "high": 275,
            "unit": "W",
            "actual": 270,
            "within": true,
            "from_reference": {
              "record_id": "t",
              "revision": 1,
              "value": 250,
              "unit": "W",
              "basis": "set",
              "method": "athlete_statement",
              "effective_date": "2026-09-01",
              "sport": "cycling"
            }
          }
        ]
      },
      {
        "block": "Hard",
        "lap": "lap 3",
        "planned_duration_s": 300,
        "actual_duration_s": 300,
        "planned_distance_m": null,
        "actual_distance_m": null,
        "targets": [
          {
            "quantity": "power",
            "low": 262.5,
            "high": 275,
            "unit": "W",
            "actual": 280,
            "within": false,
            "from_reference": {
              "record_id": "t",
              "revision": 1,
              "value": 250,
              "unit": "W",
              "basis": "set",
              "method": "athlete_statement",
              "effective_date": "2026-09-01",
              "sport": "cycling"
            }
          }
        ]
      }
    ]
  }
}
```

## Related

`power-zones` and `heart-rate-zones` describe the whole session. `work-capacity-balance` shows how deep the intervals went.

```ath-calculation
name: plan-against-result
use: planned_blocks_against_laps
```
