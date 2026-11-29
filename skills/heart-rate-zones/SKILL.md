---
name: heart-rate-zones
description: Splits one workout's heart rate into five zones by percentage of the athlete's maximum heart rate in effect that day, crediting only time the readings cover. Use when someone asks how long a run, ride, row, or conditioning session spent in each zone, or how hard a session was by heart rate. Needs a maximum_heart_rate intensity reference; never estimates it from age. Not for training load (use training-load-heart-rate).
license: MIT
compatibility: Requires the ath CLI 3.0.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply heart-rate-zones --record <workout-session-id>.
metadata:
  version: "3.0.0"
  kind: calculation
---

# Heart-rate zones

Time in five zones, split at 60, 70, 80, and 90 % of the athlete's maximum heart rate.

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
ath records list --type workout_session --limit 10000 --json
ath apply heart-rate-zones --record <workout-session-id> --json
```

The maximum is the `maximum_heart_rate` intensity reference in effect on the
workout's day: the one for its sport and machine, else the one with no sport.
The result names which (D320). If none is in effect, the result says so. Do not
fill it in from an age formula without the athlete's yes: those formulas miss an
individual's maximum by about 10 bpm or more, which moves every zone. A workout
saved before 3.0.0 may hold `maximum_heart_rate_bpm`; this calculation does not
read it (D301).

## Method

Operation `time_in_zones_from_maximum_reference` (D240's rule with the maximum
from an intensity reference, D301).

1. Heart rate comes from the workout's heart-rate recording, else from the
   `heart_rate_samples` a workout saved before 3.0.0 holds.
2. Readings are sorted by time. Each lasts until the next, and the last one until
   the workout end, but never longer than 60 s (`max_gap_ms`). A longer gap is
   reported as `uncovered_seconds`, not credited to a zone. Time before the first
   reading is uncovered too.
3. A reading at `bpm / maximum` below 0.60 is zone 1; 0.60–0.70 zone 2;
   0.70–0.80 zone 3; 0.80–0.90 zone 4; 0.90 and above zone 5. A boundary value
   belongs to the higher zone.

## Reading the result

| Field | Meaning |
|---|---|
| `seconds` | Seconds in zones 1 to 5, in order. |
| `uncovered_seconds` | Time with no reading close enough. |
| `boundaries_bpm` | The four boundaries in bpm. |
| `maximum` | The intensity reference used: record, revision, value, basis, method, date, and sport when it has one. |
| `heart_rate_from` | `heart_rate recording` or `workout heart_rate_samples`. |

How to describe it:

- Give minutes, and the share of covered time. "11 of 30 minutes above 80 %."
- Name the maximum and its basis: a recorded peak is a lower bound, and an age
  formula may be about 10 bpm off.
- Zones from a percentage of maximum are a convention. Lactate or ventilatory
  thresholds sit at different percentages for different people.
- For short, intermittent work, such as a CrossFit triplet or HYROX stations,
  heart rate lags the effort. Zones describe the cardiovascular response, not
  the power produced.

## Limits

- Wrist sensors drop out and lag during grip-heavy or high-impact work such as
  sled pulls, farmers carries, and burpees.
- Zone boundaries move if the maximum in effect is wrong.
- Changing `zone:` lines changes the boundaries. An edited file keeps its edits.

## Worked example

A 10-minute run with a maximum of 190 bpm set for every sport, one reading a
minute: 110, 125, 135, 145, 150, 160, 165, 172, 178, 182 bpm. There is no running
maximum, so the all-sports one is used. The boundaries are 114, 133, 152, and 171
bpm. Each reading covers 60 s, so: zone 1 has 60 s, zone 2 60 s, zone 3 180 s,
zone 4 120 s, and zone 5 180 s.

```json ath-example
{
  "records": [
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
    "seconds": [
      60,
      60,
      180,
      120,
      180
    ],
    "uncovered_seconds": 0,
    "boundaries_bpm": [
      114,
      133,
      152,
      171
    ],
    "maximum": {
      "record_id": "max",
      "revision": 1,
      "value": 190,
      "unit": "bpm",
      "basis": "set",
      "method": "athlete_statement",
      "effective_date": "2026-09-01"
    },
    "heart_rate_from": "heart_rate recording"
  }
}
```

## Related

`training-load-heart-rate` weights the same readings into one load number. `heart-rate-recovery` reads the drop after the effort. `power-zones` splits a ride by power.

```ath-calculation
name: heart-rate-zones
use: time_in_zones_from_maximum_reference
max_gap_ms: 60000
zone: 0.60
zone: 0.70
zone: 0.80
zone: 0.90
```
