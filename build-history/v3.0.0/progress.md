# v3.0.0 progress

Status: **being built; not released.** The plan is [spec.md](spec.md).

| Step | What | Status |
|---|---|---|
| 1 | Plan, decisions D290–D317, device recordings study, reasoning guide | done |
| 2 | Shared shapes, `record_types` lookup table, migration step 8, version 3.0.0, retired workout fields | done |
| 3 | New record types and fields | not started |
| 4 | Follow-up questions and `ath log` | not started |
| 5 | Recordings and import changes | not started |
| 6 | Calculations and their research | not started |
| 7 | References and lookup command | not started |
| 8 | Core and WebAssembly | not started |
| 9 | `ath` connects to a host; host permissions; large writes; test kit | not started |
| 10 | Guides | not started |
| 11 | Synthetic journey and release evidence | not started |

## Step 2: what was built

- Migration step 8 rebuilds `records` once and replaces the CHECK constraint on
  `record_type` with a foreign key to `record_types` (D292). `ath migrate` runs the
  steps in one transaction with foreign keys off, checks `PRAGMA foreign_key_check`
  before it commits, and switches them on again. The step's first statement stops it
  when foreign keys are on and records exist. `ath check` compares the rows of
  `record_types` with the version's list.
- Gate 4 (migration), locally: the 2.0.0 fixture and the 2.1.0 demo, each brought to
  step 7, move to step 8 with every row of every table unchanged
  (`tests/record_3_0_0.rs`). The npm 1.0.0 fixture goes through the full chain to
  step 8 in `tests/migration.rs`, row for row against the 2.1.0 migration.
- Gate 4 on a local libSQL server (sqld 0.24.32): a 2.1.3 copy of the invented demo
  moved to step 8 from the published file with every row unchanged, no broken link,
  and an unlisted record type refused. The guard stopped a run with foreign keys on
  and changed nothing.
- The host's qualification suite (`host_api.rs`, ignored by default) now passes
  against a local libSQL server: report save median 36 ms, demo package restore
  415 ms.
- Version 3.0.0 under the version rule of D290 (SPEC.md section 13). The 2.1.3
  migration and schemas are pinned in `tests/published_files.rs`.
- The shared shapes `sport`, `machine`, `machine_details`, `environment`, and
  `after` (`src/model/training.rs`, SPEC.md section 5.8).
- New writes refuse `maximum_heart_rate_bpm` and `resting_heart_rate_bpm` (D301).
  `ath correct` drops them and offers the maximum as an intensity reference.

## Choices made during the build

These follow the guide and the decisions. Each is open to review.

1. **Step 8 drops and recreates two views and two triggers.** A libSQL server uses
   SQLite 3.45, which refuses to rename a table while a view or trigger names a
   missing table, and it refuses temporary tables and `PRAGMA legacy_alter_table`.
   So step 8 drops `sql_v1_current_records`, `sql_v1_active_records`, and the two
   `record_revisions_record_type_matches_parent_*` triggers before the rebuild and
   creates them again with their published text.
2. **The host sends schema scripts one statement at a time to a libSQL server.**
   The libSQL client prints a batch's statements again from its own parse and drops
   the comma in `STRICT, WITHOUT ROWID`, so a remote database failed at step 7. This
   was a 2.1.3 bug; its live libSQL run was still pending.
3. **Empty shared shapes are refused.** `machine_details`, `environment`, and
   `after` each need at least one field, because an empty one says nothing.
   `threshold_reference` is refused without `work_above_threshold_kj`.
4. **Only the maximum is offered as an intensity reference.** `resting_heart_rate`
   is not an intensity-reference quantity, so `ath correct` drops it without an
   offer; resting heart rate comes from measured readings (D301).
5. **The host API description is not pinned yet.** It names the record schema
   folder of the current version, so it changes in 3.0.0. How a released API
   description is kept is a question for step 9.

## Open items carried forward

- The heart-rate zone and heart-rate load skills still show worked examples with a
  workout that holds `maximum_heart_rate_bpm`. Their tests store that workout the
  way an older program did. Step 6 moves both skills to the new operations, which
  read the maximum from an intensity reference.
- The host has no way yet to move a remote database from step 7 to step 8. Step 9
  adds it, with a provider restore point and a complete export first (D258).
- One citation in `build-history/v3.0.0/appendix/maximum-heart-rate-study.md` has an
  author surname that the pre-push word check flags. A push needs the maintainer to
  review that line.

