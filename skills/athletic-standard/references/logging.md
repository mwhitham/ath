# Logging v1 records

`ath log` is the general record-creation command. It is the only command that enters
a benchmark result.

It accepts either:

- one plain-text entry for a common manual record; or
- one v1 `{ "record_type": "...", "data": { ... } }` object; or
- an array of those v1 objects, written in one transaction.

## Preview before writing

For an agent, preview with `--json`:

```sh
ath log RMSSD 61 ms --json
```

`--json` never acts as confirmation. Show the returned interpretation and records.
After approval, repeat the command without `--json` and pass `--yes`:

```sh
ath log RMSSD 61 ms --yes
```

Without `--yes`, an interactive terminal asks before writing.

## Plain text

The plain-text parser is intentionally narrow. It supports:

- a known point quantity, number, and exact standard unit;
- a time-scored benchmark result such as `Fran in 4:41 rx`;
- a rating such as `sore quads 4/5`;
- a lift with a one-rep maximum, such as `405 lb back squat one-rep max` (3.0.0);
- an injury or illness, such as `left knee pain since Tuesday` (3.0.0);
- any other text as an athlete note.

The lift and the injury or illness ask follow-up questions. See
[questions.md](questions.md).

Examples:

```sh
ath log RMSSD 61 ms
ath log resting heart rate 52 bpm
ath log sore quads 4/5
ath log Fran in 4:41 rx
ath log Easy session, no soreness
```

Say `RMSSD` or `SDNN`. Plain `HRV` is refused because those statistics must not
share a baseline.

A point measurement entered as text uses the database's `manual` source. It is
never treated as device evidence.

Use `--at 2026-10-13T04:00:00.000Z` for an exact earlier event time. Normalized
times use UTC with fixed millisecond precision.

Use `--benchmark <key>` to name a time-scored result when the text does not contain
the intended benchmark name. If the key does not exist, the plain path creates a
custom time-scored benchmark definition in the same transaction.

Reuse a benchmark key only when the test definition is the same. A near variation
with different movements, loading, distance, or scoring needs a new definition.
Common named keys include `fran` and `murph`. Keep each `hyrox` course or division
under the definition that describes its exact stations and scoring.

Use structured input for rep scores, load scores, plans, predictions, nutrition,
and other records outside the narrow text parser.

## Attachments

Attach a PNG, JPEG, WebP, or PDF to one athlete report or nutrition entry:

```sh
ath log Meal photo --attachment ./receipt.png --json
ath log Meal photo --attachment ./receipt.png --yes
```

Pass `--attachment` more than once for several files. Each file may be at most
25 MiB. The command reads the real file type from its bytes. It refuses symbolic
links, unsupported images, and a file whose bytes do not match a supported type.

The preview includes the attachment records and links. `--json` does not copy any
file. After confirmation, the records, hashes, links, and owner-only stored files
are written together. A structured batch with attachments must have exactly one
`athlete_report` or `nutrition_entry` to own them.

## Structured envelope

Each item has:

| Top-level field | Required | Meaning |
|---|---|---|
| `record_type` | yes | A v1 record type except the tool-managed prediction-result link and grade |
| `data` | yes | Complete typed v1 data object |
| `record_id` | no | Lowercase UUIDv7; generated when omitted |
| `created_at` | no | UTC millisecond timestamp; current time when omitted |

Example athlete report:

```json
{
  "record_type": "athlete_report",
  "data": {
    "report_type": "soreness",
    "reported_at": "2026-10-13T04:00:00.000Z",
    "input_reported_at": {
      "timestamp_text": "2026-10-13T04:00:00.000Z",
      "utc_offset_text": "Z",
      "utc_offset_meaning": "documented_recording_offset",
      "timestamp_basis": "source_instant"
    },
    "reported_via": "text",
    "rating": 4,
    "rating_scale": "1-5",
    "body_region": "quads",
    "note": "Quads sore after intervals, 4/5."
  }
}
```

Run `ath log`, paste the object, and press Ctrl-D. A shell-quoted JSON object also
works.

An array uses the same item envelope:

```json
[
  {
    "record_type": "athlete_report",
    "data": {
      "report_type": "energy",
      "reported_at": "2026-10-13T04:00:00.000Z",
      "input_reported_at": {
        "timestamp_text": "2026-10-13T04:00:00.000Z",
        "utc_offset_text": "Z",
        "utc_offset_meaning": "documented_recording_offset",
        "timestamp_basis": "source_instant"
      },
      "reported_via": "text",
      "rating": 3,
      "rating_scale": "1-5",
      "note": "Energy 3/5."
    }
  },
  {
    "record_type": "goal",
    "data": {
      "authorship": {
        "author": {
          "author_type": "agent",
          "agent": "agent-harness",
          "model": "model-id"
        },
        "authored_at": "2026-10-13T04:00:00.000Z",
        "evidence": [],
        "content_version": 1,
        "status": "active"
      },
      "title": "Repeat the current benchmark"
    }
  }
]
```

Every item is validated before the batch writes. One invalid item means nothing is
written.

Structured logging cannot create `prediction_result_link` or `prediction_grade`
records. Those records must come from automatic result handling or `ath grade`, so
the tool can validate the exact prediction and result revisions and calculate the
grade.

`--agent <name>` names the actor making the structured database change. It does not
fill `data.authorship`. An authored record must still identify its athlete, agent,
or tool author inside `data`.

## Structured measured records

Structured measured data needs an existing source ID. Find sources first:

```sh
ath records list --type source --json
```

Do not claim a device source for a number supplied by the athlete. Use the manual
source ID for hand-entered measurements and results.

Example point measurement:

```json
{
  "record_type": "point_measurement",
  "data": {
    "source_id": "01890f3e-e7d3-7cc0-88c8-000000000001",
    "received_at": "2026-10-13T04:00:00.000Z",
    "received_at_basis": "local_write_time",
    "quantity": "hrv_rmssd",
    "recorded_at": "2026-10-13T04:00:00.000Z",
    "input_timestamp": {
      "timestamp_text": "2026-10-13T04:00:00.000Z",
      "utc_offset_text": "Z",
      "utc_offset_meaning": "documented_recording_offset",
      "timestamp_basis": "source_instant"
    },
    "value": {
      "standard_value": 61,
      "standard_unit": "ms",
      "input_value": 61,
      "input_unit": "ms"
    }
  }
}
```

Every measured record requires `source_id`, `received_at`, and
`received_at_basis`. Source values keep both the standard value and source receipt.
See [format.md](format.md) for other measured fields and units.

Athlete reports and nutrition entries have no `source_id`. Unknown fields are
rejected by their v1 data schemas.

## Strength sets (2.1.2)

A workout's `sets` can name the movement and how the load was carried, so
`strength-volume` converts and counts it correctly:

```json
"sets": [
  { "reps": 5, "weight": 100, "weight_unit": "kg", "movement": "back squat", "load_basis": "total" },
  { "reps": 10, "weight": 22.5, "weight_unit": "kg", "movement": "dumbbell bench press",
    "load_basis": "per_implement", "implement_count": 2 }
]
```

`load_basis` is `total` (the whole load) or `per_implement` (each implement's
load). `implement_count` is required with `per_implement` and refused otherwise.
`weight_unit` should be `kg` or `lb`.

## Session effort (2.1.2)

A session-RPE rating is the athlete's report, not a measurement. Ask about 30
minutes after the session, on one scale the athlete keeps using:

```json
{
  "record_type": "athlete_report",
  "data": {
    "report_type": "session_effort",
    "reported_at": "2026-10-13T18:30:00.000Z",
    "input_reported_at": {
      "timestamp_text": "2026-10-13T18:30:00.000Z",
      "utc_offset_text": "Z",
      "utc_offset_meaning": "documented_recording_offset",
      "timestamp_basis": "source_instant"
    },
    "reported_via": "text",
    "rating": 7,
    "rating_scale": "0-10",
    "duration_seconds": 3600,
    "workout_session_id": "01890f3e-e7d3-7cc0-88c8-00000000000a"
  }
}
```

A `session_effort` report needs `rating` and `rating_scale`. `duration_seconds` is
the time the rating covers; leave it out to use the linked workout's span.
`workout_session_id` must name an existing workout; it can be used on any report
type, such as soreness after a session. Erasing the workout erases reports that
name it.

## Authored records

Predictions, grades, error analyses, plans, planned sessions, coaching notes, saved
reviews, goals, benchmark definitions, and nutrition interpretations carry
`authorship`.

Agent authorship requires:

```json
{
  "author": {
    "author_type": "agent",
    "agent": "agent-harness",
    "model": "model-id"
  },
  "authored_at": "2026-10-13T04:00:00.000Z",
  "evidence": [
    {
      "record_id": "01890f3e-e7d3-7cc0-88c8-000000000010",
      "revision": 1
    }
  ],
  "content_version": 1,
  "status": "active"
}
```

Evidence always names an exact record ID and revision.

## Benchmark results and automatic grading

A structured benchmark result names `benchmark_definition_id`, not a benchmark key.
Find it with:

```sh
ath records list --type benchmark_definition --json
```

When a new result has exactly one matching open prediction, the same log transaction
adds a `prediction_result_link` and a tool-authored `prediction_grade`. The preview
shows all records.

No open prediction means only the result is written. Several matching predictions
mean no link or grade is guessed. Use explicit grading afterwards:

```sh
ath grade <prediction-id> --result <result-id> --json
```

## Corrections are not new logs

Use `ath correct` to replace the complete data of an existing record while keeping
its ID and prior revisions:

```sh
ath records show <record-id> --history --json
ath correct <record-id> --revision <current-revision> \
  --data '<complete-data-object>' --json
```

Pass `--attachment <path>` while correcting an athlete report or nutrition entry to
create and link a new attachment in the same database revision.

Use `ath link` to add or change a benchmark result's workout-session link. Do not
log a duplicate result to correct a value or link.
