---
name: best-efforts
description: Finds one workout's best mean power and best mean speed over 5 seconds, 1, 5, 20, and 60 minutes from its device recordings, counting only fully covered efforts. Use when someone asks for a ride's or run's best efforts, peak power, or best 20 minutes. Not a threshold: critical-power and critical-speed fit thresholds from many workouts.
license: MIT
compatibility: Requires the ath CLI 3.1.0 or later (npm package athleticstandard) and an Athletic Standard database. Runs with ath apply best-efforts --record <workout-session-id>.
metadata:
  version: "3.1.0"
  kind: calculation
---

# Best efforts

The best mean power and speed a workout held over fixed durations, read from its device recordings (D306).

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
ath records list --type workout_session --limit 10000 --json
ath apply best-efforts --record <workout-session-id> --json
```

Best efforts are worked out from the readings each time. They are not stored on
the workout, so they never go stale.

## Method

Operation `best_mean_efforts` (D306).

1. Each power and speed recording of the workout is placed on a one-second grid
   from the recording's start. A reading holds its value until the next reading, for at most `max_gap_s`
seconds (default 5). A timer stop ends the hold. A second no reading holds is
uncovered. A stored zero is a value, not a gap.
2. For each duration (`duration_s` lines), the best effort is the highest mean
   over that many consecutive held seconds. An effort with any uncovered second
   does not count.
3. When a workout has two recordings of one quantity, such as two power meters,
   the higher best effort is reported with the recording it came from.

## Reading the result

| Field | Meaning |
|---|---|
| `efforts` | One per quantity and duration found: `mean`, `unit`, `start_at`, `end_at`, and `recording_id`. |
| `not_found` | Durations with no fully covered effort, such as `power 3600 s`. |
| `max_gap_s` | The longest hold of one reading. |

How to describe it:

- Give the duration and the mean: "best 5 minutes, 312 W".
- A best effort in an ordinary session is not a test. It is a floor for what
  the athlete can do over that duration.

## Limits

- Power from a rowing machine or ski erg is worked out by the monitor from
  flywheel speed. The recording says so with `computed_by_source`.
- Speed from a virtual-riding app is the app's own number.
- A dropped sensor leaves gaps. A long effort across a gap does not count.

## Worked example

A 12-second power recording at 200, 210, 250, 300, 320, 310, 280, 240, 0, 0,
150, and 160 W. The best 5 seconds start at 2 s: 250 + 300 + 320 + 310 + 280 =
1,460 W over 5 s, a mean of 292 W. No longer duration fits in 12 seconds.

```json ath-example
{
  "records": [
    {
      "id": "w",
      "record_type": "workout_session",
      "start": "2026-10-01T10:00:00.000Z",
      "end": "2026-10-01T10:00:12.000Z",
      "sport": "cycling",
      "machine": "none"
    },
    {
      "id": "p",
      "record_type": "device_recording",
      "quantity": "power",
      "start": "2026-10-01T10:00:00.000Z",
      "workout": "w",
      "values": [
        200,
        210,
        250,
        300,
        320,
        310,
        280,
        240,
        0,
        0,
        150,
        160
      ]
    }
  ],
  "apply": "w",
  "result": {
    "max_gap_s": 5,
    "efforts": [
      {
        "quantity": "power",
        "duration_s": 5,
        "mean": 292,
        "unit": "W",
        "start_at": "2026-10-01T10:00:02.000Z",
        "end_at": "2026-10-01T10:00:07.000Z",
        "recording_id": "p"
      }
    ],
    "not_found": [
      "power 60 s",
      "power 300 s",
      "power 1200 s",
      "power 3600 s"
    ]
  }
}
```

## Related

`critical-power` and `critical-speed` fit thresholds to best efforts from many workouts. `power-zones` reads the same power recording.

```ath-calculation
name: best-efforts
use: best_mean_efforts
duration_s: 5
duration_s: 60
duration_s: 300
duration_s: 1200
duration_s: 3600
max_gap_s: 5
```
