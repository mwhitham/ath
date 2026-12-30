---
name: athletic-standard
description: Reads and writes an athlete's Athletic Standard SQLite database (.ath.sqlite) with the ath CLI. Applies when someone logs a workout, lift, named benchmark such as Fran, HRV as RMSSD or SDNN, resting heart rate, sleep, soreness, nutrition, or another athlete report; asks what training or recovery data shows; asks for a benchmark prediction or backtest; reports a result to grade; imports Apple Health, WHOOP, Oura, Garmin, or Strava, or an Athletic Standard 2.0.0, 2.1.0, 2.1.1, 2.1.2, 2.1.3, 3.0.0, 3.1.0, 3.2.0, or 3.3.0 package; reads an Open Wearables or Junction JSON file through a mapping file; exports a complete package; runs ath apply on one record; or asks about Athletic Standard records, revisions, calculations, deletion, or privacy erasure.
license: MIT
compatibility: Requires the ath CLI 3.3.0 or later on PATH, from the athleticstandard npm package or a native release archive. Local database use needs no network. Optional terminal model calls need a configured gateway.
metadata:
  version: "3.3.0"
  kind: tool
---

# Athletic Standard

The live local record is one SQLite database named `athlete.ath.sqlite`. `ath` reads
and writes it. A JSON package is an explicit complete snapshot. It is not a second
live copy.

This skill expects Athletic Standard **3.3.0**. A version 1.0.0, 2.0.0, 2.1.0, 2.1.1,
2.1.2, 2.1.3, 3.0.0, 3.1.0, or 3.2.0 database upgrades with `ath migrate`. A 2.0.0,
2.1.0, 2.1.1, 2.1.2, 2.1.3, 3.0.0, 3.1.0, or 3.2.0 package still imports.
Prerelease `0.x` JSON documents are not imported.

Local use needs no account, network connection, subscription, or hosted service.
Optional bare-terminal prediction and backtest commands can call a model gateway.

The database contains sensitive health data. It is not encrypted by `ath`. Recommend
operating-system disk encryption. Anyone who can read the file can read the athlete
record.

Not an app, not a coach, not medical advice. This skill describes what the data
shows. It does not prescribe training or diagnose a condition. Training advice comes
only from a coaching skill the athlete chose to install (below), and is saved as an
authored record.

## Before the first ath command

This skill runs `ath`, the Athletic Standard program, version 3.3.0 or later.
Check it once with `ath --version`.

- If `ath` is not found, it is not installed. It comes from the npm package
  `athleticstandard`. The npm package named `ath` is a different program. Install it
  with `npm install -g athleticstandard`, which needs Node.js 22 or later. Other ways
  to install it are at https://www.npmjs.com/package/athleticstandard.
- If the version is older than 3.3.0, update it with `ath --update`.
- Install or update only after the person agrees. Then run `ath --version` again. If
  it is still older than 3.3.0, say so and stop.

If the answer needs the athlete's records or a calculation and `ath` cannot run, stop.
Tell the person what is missing and how to fix it. Do not read the database another
way or do the calculation yourself: the calculations and their checks run only in
`ath`. For any other message from `ath`, follow what it says, and ask before anything
that creates or changes a file.

## Three kinds of skill

| Kind | Skills | Use it to |
|---|---|---|
| Tool | `athletic-standard` (this skill) | Find, read, log, correct, import, and export records. |
| Calculation | `hrv-change`, `resting-heart-rate-change`, `sleep-change`, `heart-rate-recovery`, `heart-rate-zones`, `training-load-heart-rate`, `training-load-effort`, `resting-heart-rate`, `sleep-duration`, `sleep-efficiency`, `sleep-interruptions`, `sleep-regularity`, `sleep-stages`, `sleep-timing`, `strength-volume`, `hyrox-race-splits`; range: `summary`, `baseline`, `trend`, `coverage`, `compare-sources`, `correlation`, `workout-drift`, `provider-period-summary` | Get one reproducible number, with its method, inputs, and limits. |
| Coaching | `crossfit`, `hyrox` | Assess, plan, adapt, and review training for one sport. |

When a question needs a number, open the matching calculation skill and run it
rather than doing the arithmetic yourself. Each calculation skill states its
method, minimum data, how to read the result, and a worked example.

Coaching skills are installed only when named: `ath skill install crossfit` or
`ath skill install hyrox`. If the athlete asks for a plan and no coaching skill is
installed, say so and offer to install the matching one; do not improvise a
program under this skill.

## Start here

1. Run `ath stats --json`. It reports current counts, sources, coverage, and
   baselines.
2. Use `ath records list --type <record-type> --limit 10000 --json` when stable
   record IDs are needed. It lists records in the order they were saved, the first
   saved first, and returns 100 by default. `more` in the result is true when more
   records exist past `--limit`. `--newest` lists the most recently saved records
   first. The order is by when each record was added, not when it happened, so to
   find the latest workout, compare `start_at`, and raise `--limit` while `more` is
   true.
3. Choose a command below. Full options and examples are in
   [references/cli.md](references/cli.md).
4. Pass `--json` for structured output. On commands that require confirmation,
   `--json` is a preview and never acts as `--yes`.
5. Before changing athlete data with `log`, `link`, `correct`, `delete`, `erase`,
   `grade`, or `import`, show the preview and wait for approval. Then run the command
   without `--json` and confirm, or pass `--yes`.
6. Erasure needs a second confirmation. Never supply
   `--confirm-erasure <record-id>` until the full dependency preview has been
   approved.
7. For a prediction, run `ath predict <benchmark> --json`. This returns evidence,
   not a prediction. Reason over it and save a v1 `prediction` record through
   structured `ath log`.

## The two-tier wall

Measured records and athlete reports never mix.

A measured record must have a `source_id`. The database enforces the source
reference. A hand-entered measurement uses the `manual` source. It never counts as a
device measurement or enters a device baseline.

An `athlete_report` or `nutrition_entry` has no source field. It cannot claim that a
device measured the athlete's words, rating, meal, or note.

`intensity` and `Feeling` in `supplied_fields` are labels a source sent. Quote them
only as "the source said". Never use them as evidence. A calculation cannot read
them.

Authored records are separate again. Predictions, grades, plans, goals, reviews, and
model interpretations name their author and exact evidence record revisions. Coaching
advice is always an authored record: never write it as a measurement or as an
athlete report.

Since 2.1.3 an author can also be a human coach, with `author_type: "coach"`, the
coach's name, and a `coach_id` that a host assigned. A coach can write only coaching
notes, training plans, planned sessions, and, since 3.0.0, approvals, intensity
references, and events. Keep a coach's name and ID as they are.
Never write a coach author yourself: you are an agent.

A link from an athlete report to a workout (`workout_session_id`) is allowed. It
says which session the report describes. The report still has no source.

Use measured records for the predicted number. Athlete reports may change confidence
and may support a later explanation. Keep the distinction explicit.

## Heart-rate variability

RMSSD (`hrv_rmssd`) and SDNN (`hrv_sdnn`) are different statistics. Never compare,
average, or trend them together, and never say "HRV" without naming which.

| Device | What is stored |
|---|---|
| Apple Health | SDNN as intraday `measurement_sample` records, taken at moments while still. `ath` also calculates RMSSD from Apple beat data (`field_basis.value: calculated_on_import`). |
| WHOOP | Nightly RMSSD (`point_measurement`). |
| Oura | Nightly RMSSD (`point_measurement`), with Oura's sleep day. |
| Garmin | The overnight value does not name its statistic, so it is not stored as RMSSD or SDNN. |

`hrv-change` compares one day with the same device's earlier days, keeping record
type and basis apart. `baseline` with a time zone gives a daily-mean normal. Use
`coverage` before describing a week.

## Session effort and strength sets

Log a session-RPE rating as an athlete report with `report_type: session_effort`,
`rating`, `rating_scale` (`0-10`, `1-10`, or `6-20`), `duration_seconds` for the
time it covers, and `workout_session_id` when a workout record exists.
`training-load-effort` turns it into load; any other report type is refused.

Log strength sets with `movement` and `load_basis` (`total` or `per_implement` with
`implement_count`), so `strength-volume` counts two dumbbells as two. Templates are
in [references/logging.md](references/logging.md).

CrossFit and HYROX result details (variant, time cap, tiebreak, season, format,
division, race splits) go in the `org.athleticstandard/crossfit-score` and
`org.athleticstandard/hyrox-race` extensions on a benchmark result. The coaching
skills and `hyrox-race-splits` describe them.

## Follow-up questions

Fill in what measured data and the athlete's saved preferences show, and ask for
the rest (D298). `ath log --json` lists its follow-up questions with
`question_count`. Say how many there are, ask one at a time, let the athlete skip
any, and pass answers back with `--answer <id>=<value>`. A skipped answer stays
empty. When the athlete chose `ask_none`, you may answer an `assumable` question
from context with `--assume`, and the record labels it as assumed. Every record
type's questions are in [references/questions.md](references/questions.md).

Since 3.0.0 the record also holds thresholds and other intensity references, events,
approvals, and saved calculation results. Only the athlete or a coach approves a
plan; never write an approval yourself. A coach may also write intensity references
and events.

## Stable IDs and revisions

Every logical record has a UUIDv7 `record_id` and a positive
`current_revision`. Corrections keep the ID and add a complete revision. Evidence
names both the record ID and revision.

A measured record states its basis in `field_basis`, such as `provider`,
`calculated_on_import`, or `entered_by_hand`. A record from before 2.1.0 has none.
When a correction replaces a measured value with one a person typed, set
`field_basis.value` to `entered_by_hand`. The values are in
[references/format.md](references/format.md).

Use:

```sh
ath records list --type <record-type> --limit 10000 --json
ath records show <record-id> --history --links --json
```

Do not build links from timestamps. Use stable record IDs.

## Commands

Set up:

| Command | Purpose |
|---|---|
| `ath init` | Create `athlete.ath.sqlite`, a manual source, and standard benchmarks |
| `ath init --empty` | Create a revision-zero restore destination |
| `ath skill` | Show installed skill copies, their kind, and edited calculation copies |
| `ath skill install` | Add missing skill files, replace an older tool or coaching skill, and update an unedited calculation skill |
| `ath skill install <name>` | Install one named skill, such as the `crossfit` or `hyrox` coaching skill |
| `ath --update` | Update `ath` and refresh skills as `ath skill install` does |
| `ath key` | Manage an optional terminal model-gateway key outside athlete data |
| `ath models` | List gateway models or save a terminal default |
| `ath mcp install` | Set up the MCP connector in the AI apps on this computer; with no terminal it prints a page address for the athlete to open |
| `ath mcp status` | Show which AI apps have the connector, the version each starts, the record and access each uses, and any link to a hosted connector |
| `ath mcp access` | Show or change what the AI apps may see: full access, read only, or chosen data categories |
| `ath mcp remove` | Take the MCP connector out of AI apps; the record stays as it is |
| `ath mcp serve` | Run the MCP connector for one AI app; the app starts it itself |
| `ath mcp link <address>` | Link this computer to a hosted connector, so Claude or ChatGPT can use the record here while the computer is on; signs in through the browser and adds a login item |
| `ath mcp unlink` | End the link to a hosted connector, and remove its sign-in and its login item |
| `ath migrate` | Preview and apply a SQL schema migration after a verified backup |
| `ath repair` | Repair typed-table bytes after npm 1.0.0 imports; use `--from-revision` when typed columns disagree with the revision |

Import, export, and create:

| Command | Purpose |
|---|---|
| `ath import <path>` | Preview a provider export or complete v1 package |
| `ath import <path> --yes` | Apply a conflict-free preview in one transaction |
| `ath import <path> --mapping <name>` | Preview a JSON file read through a mapping file, such as `open-wearables` or `junction` |
| `ath conflicts show` | Show complete local and imported values from a package conflict |
| `ath conflicts resolve <record-id>` | Record a local, imported, or corrected choice without changing athlete data |
| `ath export <directory>` | Write a complete deterministic JSON package |
| `ath host connect <url>` | Sign in to a host and download the record into a new local database; `ath host sync` keeps it in step, `ath host status` shows what waits to be sent |
| `ath log [entry...]` | Create one plain-text record or one structured object or array |
| `ath link <result-id> <session-id> --revision <n>` | Revise a benchmark result to link a workout session |
| `ath correct <record-id>` | Replace complete current data and retain the old revision |
| `ath delete <record-id>` | Hide the current record while retaining history |
| `ath erase <record-id>` | Irreversibly remove values and every stored dependency |

`ath log --attachment <path>` adds PNG, JPEG, WebP, or PDF files to exactly one
athlete report or nutrition entry. `ath correct --attachment <path>` can add one to
an existing report or nutrition entry. Preview first. `--json` never copies a file.

Read and calculate:

| Command | Purpose |
|---|---|
| `ath check [file]` | Check SQLite integrity, schema versions, foreign keys, revisions, relationships, domain rules, sessions, and attachments |
| `ath stats [file]` | Show the fixed overview |
| `ath records list` | Find current stable IDs, the first saved first, or the most recently saved first with `--newest`; pass `--limit`, because the default is 100, and `more` says when more exist |
| `ath records show <record-id>` | Read a current record, revision, history, and links |
| `ath series <quantity>` | Read dense samples from SQLite |
| `ath lookup <reference>` | Look up `athleticstandard:<database_id>/<record_id>@<revision>`, or get the reference to a record here: available, changed since, deleted, erased, not found, or another database |
| `ath recordings [recording-id]` | Read a device recording's readings, at its current or an earlier revision, or one quantity across recordings with `--quantity`, `--from`, and `--to` |
| `ath calculate <operation> <quantity>` | Run named arithmetic without writing athlete data |
| `ath apply <calculation>` | Run one calculation skill file on one record, or a threshold method on a window with `--set name=value`; `--save` previews the result to save and `--save --yes` saves it |
| `ath connect <provider>` | Sign in to Garmin, Polar, WHOOP, Withings, Ultrahuman, or Google Health with the athlete's own developer app or key; `ath connect list` shows who syncs and why not, `ath connect status` each connection |
| `ath disconnect <provider>` | Cancel a provider login at the provider and delete it here; records already pulled stay |
| `ath pull <provider>` | Preview new data from a connected provider; `--yes` writes it, `--all` reads every connected provider, `ath pull garmin --date <day>` reads one day as 2.1.0 did |
| `ath sync on <provider>` | After the athlete confirms, pull a provider every 6 hours through the computer's scheduler; `ath sync status` lists each scheduled pull and `ath sync off <provider>` stops it. Never switch it on without the athlete asking |

The calculation operations are `summary`, `baseline`, `trend`, `coverage`,
`compare-sources`, `correlation`, `workout-drift`, and
`provider-period-summary`. Use `--record-kind` to choose a measurement, provider
score, provider summary, or summary nested in a session. Measurements are the
default. The provider-period operation also requires `--period-type`. It groups by
the stored Oura day, WHOOP cycle, or Apple activity-summary day without turning that
period into a calendar day.

Results remain separate by source. Manual sources are excluded. RMSSD and SDNN are
different quantities and never share a calculation. A receipt lists at most 1,000
input revisions and says when the list was shortened. Arithmetic refuses more than
100,000 inputs until the request is narrowed. Receipts are `ath-runtime-v2`: a
baseline adds daily means, a trend its standard error, and a correlation needs three
paired days.

`ath apply <name>` runs the calculation skill with that name, such as
`heart-rate-zones`. The program reads the installed `SKILL.md`; editing that file
changes the result. The result names the `operation` that ran, the other records it
read (`inputs`), what it left out (`exclusions`), and, for an operation replaced in
2.1.2, a `method_notice`. If you see a notice, tell the athlete the copy uses an
older method and that `ath skill install` updates an unedited copy. An edited copy
is kept and `ath skill` marks it edited. `ath apply` refuses a range calculation
(run `ath calculate`) and a coaching skill.

Predict and grade:

| Command | Purpose |
|---|---|
| `ath predict <benchmark> --json` | Return evidence for a harness |
| `ath predict <benchmark>` | Optional terminal model call that may save after confirmation |
| `ath grade <prediction-id> --result <record-id>` | Grade one existing prediction against one existing result |
| `ath backtest` | Replay history and write a report, without changing athlete data |
| `ath share` | Not built; names the latest backtest report |

`ath grade` never logs a result. A result is entered only through `ath log`. Explicit
grading creates or reuses the exact prediction-result link and writes a deterministic
grade. If the result record was corrected, grading revises the existing link so
older grades keep the earlier exact link revision.

## Import and export

Provider import always starts with a preview. Review new, matching, changed, skipped,
and conflicting records. A package preview instead reports unrepresentable and
unknown records. Run again with `--yes` only when the preview is acceptable. A
conflict is never resolved by guessing.

Provider rows use route-specific import keys. Repeating unchanged data is a match.
Changed content with the same key creates a revision.

A JSON file from Open Wearables or Junction is read with `--mapping open-wearables`
or `--mapping junction`. A mapping file lists their field and our field. A mapped
field becomes the typed value. Every other field stays in `supplied_fields` under
the name it arrived with. The result lists each object that was left out and why.
The preview runs the whole import and rolls it back, so it shows what `--yes` would
write. If one object cannot be written, the import writes nothing.
A person can add a mapping file in `.agents/mappings/`. A mapping that would turn a
personal report into a measured record, or rename a generic HRV field to RMSSD or
SDNN, is refused before anything is written.

For a v1 package conflict, run `ath conflicts show`. Record one explicit choice for
each record with `ath conflicts resolve`: `local`, `imported`, or `corrected`.
These commands change only a temporary conflict file. Rerun the same package import
with `--yes` after every conflict is resolved. A changed package or database makes
the choices stale.

`ath export` writes:

```text
athlete.ath.json
series/*.ath-series.json
attachments/*
export-manifest.json
```

The package contains current records, retained revisions, normal deletions, erasure
markers, provider import keys, generated sample files, and permitted attachments.
The manifest contains hashes, byte counts, record counts, the source database ID,
and the database revision.

Export time is absent by default. The same database revision and options produce the
same bytes. The package does not stay synchronized with SQLite.

## Delete and erase

`ath delete` is reversible through retained history. It writes a deletion record and
hides the current record.

`ath erase` is for privacy removal. It removes values, revisions, samples, dependent
records, and attachment files. It may leave only value-free erasure markers. It
cannot remove copies already present in exports, backups, snapshots, journals, or
storage-device history.

The erasure preview records the database revision and complete dependency set. The
write is refused if either changes. Interactive use asks for confirmation and then
requires the exact record ID. Non-interactive use needs both `--yes` and
`--confirm-erasure <record-id>`. `--json` never erases.

## What still needs judgment

- No recorded workout means no recording. It does not prove a rest day.
- Association does not prove cause.
- Cite dates, values, source IDs, record IDs, and revisions.
- State missing coverage and conflicting sources.
- A hand-entered value is not a device reading.
- Provider scores may support a claim, but they are source-reported composites.
- RMSSD and SDNN are different statistics.

## Open these when needed

- [references/cli.md](references/cli.md) — generated command options and examples.
- [references/format.md](references/format.md) — record envelopes, record types, and
  package layout.
- [references/logging.md](references/logging.md) — v1 structured logging and
  benchmark naming.
- [references/predicting.md](references/predicting.md) — prediction evidence and the
  v1 prediction record.
- [references/grading.md](references/grading.md) — explicit grading and prediction
  error analysis.
- [references/questions.md](references/questions.md) — follow-up questions for each
  record type, and how to ask them.
