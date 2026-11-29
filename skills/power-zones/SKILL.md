---
name: power-zones
description: Splits one workout's power recording into seven zones by percentage of the athlete's threshold power in effect on that day for the workout's sport and machine. Use when someone asks how long a ride or row spent in each power zone, or how hard a session was by power. Needs a threshold_power intensity reference; never estimates one.
license: MIT
compatibility: Requires the ath CLI 3.0.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply power-zones --record <workout-session-id>.
metadata:
  version: "3.0.0"
  kind: calculation
---

# Power zones

Time in seven zones, split at 55, 75, 90, 105, 120, and 150 % of the threshold power in effect.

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
ath apply power-zones --record <workout-session-id> --json
```

The threshold is the `threshold_power` intensity reference in effect for the
workout's sport and machine on the workout's day (D294). If none is in effect,
the result says so. Do not guess one: set it from a test, a device, or the
`critical-power` skill.

## Method

Operation `time_in_power_zones`.

1. The workout's power recording is placed on a one-second grid. A reading holds its value until the next reading, for at most `max_gap_s`
seconds (default 5). A timer stop ends the hold. A second no reading holds is
uncovered. A stored zero is a value, not a gap.
2. Each held second at `power / threshold` below 0.55 is zone 1; 0.55–0.75 zone
   2; 0.75–0.90 zone 3; 0.90–1.05 zone 4; 1.05–1.20 zone 5; 1.20–1.50 zone 6;
   1.50 and above zone 7. A boundary value belongs to the higher zone.
3. A workout whose machine is `unknown` matches no threshold (D295).

## Reading the result

| Field | Meaning |
|---|---|
| `seconds` | Seconds in zones 1 to 7, in order. |
| `uncovered_seconds` | Seconds no reading holds. |
| `boundaries_w` | The six boundaries in watts. |
| `threshold` | The intensity reference used: record, revision, value, basis, method, and date. |

Give minutes per zone and name the threshold and where it came from: "with a
250 W threshold you set on 1 September".

## Limits

- Zones from a fixed percentage of threshold are a convention. Two athletes with
  the same threshold can respond differently to the same zone.
- The zones move when the threshold changes. A result for an old workout uses
  the threshold in effect on that day.
- Changing `zone:` lines changes the boundaries. An edited file keeps its edits.

## Worked example

A 10-second ride at 100, 150, 200, 230, 250, 270, 310, 380, 400, and 120 W with
a threshold of 250 W. The fractions are 0.40, 0.60, 0.80, 0.92, 1.00, 1.08, 1.24,
1.52, 1.60, and 0.48, so the zones hold 2, 1, 1, 2, 1, 1, and 2 seconds.

```json ath-example
{
  "records": [
    {
      "id": "w",
      "record_type": "workout_session",
      "start": "2026-10-01T10:00:00.000Z",
      "end": "2026-10-01T10:00:10.000Z",
      "sport": "cycling",
      "machine": "none"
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
      "id": "p",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-01T10:00:00.000Z",
      "workout": "w",
      "values": [
        100,
        150,
        200,
        230,
        250,
        270,
        310,
        380,
        400,
        120
      ]
    }
  ],
  "apply": "w",
  "result": {
    "seconds": [
      2,
      1,
      1,
      2,
      1,
      1,
      2
    ],
    "uncovered_seconds": 0,
    "boundaries_w": [
      137.5,
      187.5,
      225,
      262.5,
      300,
      375
    ],
    "threshold": {
      "record_id": "t",
      "revision": 1,
      "value": 250,
      "unit": "W",
      "basis": "set",
      "method": "athlete_statement",
      "effective_date": "2026-09-01",
      "sport": "cycling"
    },
    "max_gap_s": 5
  }
}
```

## Related

`heart-rate-zones` splits the same workout by heart rate. `work-capacity-balance` reads the same threshold. `critical-power` estimates a threshold from rides.

```ath-calculation
name: power-zones
use: time_in_power_zones
zone: 0.55
zone: 0.75
zone: 0.90
zone: 1.05
zone: 1.20
zone: 1.50
max_gap_s: 5
```
