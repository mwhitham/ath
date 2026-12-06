# Athletic Standard SQL contract

Language-neutral SQLite schema for Athletic Standard. The ordered SQL files in
`migrations/` are the executable migrations. The ath program embeds them unchanged,
and a new database runs the same chain as an upgrade. `contract.json` declares what
direct SQL clients may rely on. The native store checks a live database against it
(`src/store/contract.rs`).

Published migration files never change. A new SQL schema step adds a new file.

## Versions

| Field | Meaning |
|---|---|
| `athleticstandard_version` | Record and JSON package format (see `core/src/model/`). |
| `sql_schema_version` | SQLite encoding in `database_metadata.sql_schema_version`. |
| `PRAGMA user_version` | Local mirror of `sql_schema_version` on file-backed databases. |

These versions are independent. See `contract.json` for the current `sql_schema_version`.

## Minimum SQLite

Use SQLite **3.45.0** or newer with `STRICT` table support.

## Required connection pragmas

Every client must enable:

```sql
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```

## File header pragmas

After the initial migration and metadata insert on a **local file**, the runner must
set:

```sql
PRAGMA application_id = 0x41544831;
PRAGMA user_version = <sql_schema_version>;
```

`application_id` marks the file as Athletic Standard (`ATH1`). `user_version` must
match `database_metadata.sql_schema_version`. See `contract.json` for the current
version number.

Read-only commands (`check`, `stats`, `migrate --dry-run`, and similar) must not
write `PRAGMA user_version` or otherwise change the database file. If
`PRAGMA user_version` does not match `database_metadata.sql_schema_version`, every
command refuses until the file is fixed. Restore from a verified migration or repair
backup, or build a new database with `ath init --empty` and `ath import` from a
complete JSON package exported earlier.

## Write transactions

SQLite resets `defer_foreign_keys` after each `COMMIT` or `ROLLBACK`. Do not set it
once per connection and assume it persists.

At the start of **every** write transaction:

```sql
BEGIN IMMEDIATE;
PRAGMA foreign_keys = ON;
PRAGMA defer_foreign_keys = ON;
```

Then run the record steps below and `COMMIT`. On failure, `ROLLBACK`.

## Migrations

| Order | File | `sql_schema_version` after apply |
|---|---|---|
| 1 | `migrations/001-initial.sql` | 1 |
| 2 | `migrations/002-provider-encoding-repair.sql` | 2 |
| 3 | `migrations/003-version-2.sql` | 3 |
| 4 | `migrations/004-version-2-1.sql` | 4 |
| 5 | `migrations/005-version-2-1-1.sql` | 5 |
| 6 | `migrations/006-version-2-1-2.sql` | 6 |
| 7 | `migrations/007-version-2-1-3.sql` | 7 |
| 8 | `migrations/008-version-3-0-0.sql` | 8 |
| 9 | `migrations/009-version-3-1-0.sql` | 9 |
| 10 | `migrations/010-version-3-2-0.sql` | 10 |

Rules:

- Run each migration in order inside a single transaction when possible.
- `database_metadata` is the version table. Do not add a second version source.
- After `001-initial.sql`, the runner inserts one `database_metadata` row and one
  `database_state` row, then sets the file header pragmas above. The runner supplies
  `database_id` and `created_at`. They are not embedded in the SQL file.
- Migration `002-provider-encoding-repair.sql` bumps `database_metadata` to schema 2.
  The runner aligns typed-table `data_json` to `record_revisions.record_json` inside
  the same write transaction using semantic equality (key-order-only mismatches from
  npm 1.0.0 provider imports). It sets `PRAGMA user_version = 2` before `COMMIT`. The
  runner bumps `database_state.current_revision` when at least one row changes.
- Migration `005-version-2-1-1.sql` records software version 2.1.1 and creates the
  internal table `internal_pending_file_operations`. It changes no athlete-owned table
  or column. Records written before this step stay as they are.
- Migration `006-version-2-1-2.sql` records software version 2.1.2 and adds the
  nullable column `athlete_reports.workout_session_id`. It changes no existing row.
- Migration `007-version-2-1-3.sql` records software version 2.1.3 and creates the
  internal tables `internal_change_log`, `internal_write_receipts`, and
  `internal_access_state`, and the triggers that fill the change log. It changes no
  athlete-owned table, column, or row.
- Migration `008-version-3-0-0.sql` records software version 3.0.0 and rebuilds the
  `records` table once. The rebuilt table names its record type with a foreign key
  to the new table `record_types` instead of a CHECK constraint (D292). A later
  version adds a record type by inserting a row. Every record row is copied
  unchanged, and no other athlete-owned row changes. Run this step with foreign keys
  off: set `PRAGMA foreign_keys = OFF` before `BEGIN`, run the file, check that
  `PRAGMA foreign_key_check` returns no rows, `COMMIT`, and set
  `PRAGMA foreign_keys = ON` again. SQLite ignores `PRAGMA foreign_keys` inside a
  transaction. With foreign keys on, dropping the old `records` table would delete
  every row that refers to it, so the file's first statement stops the step when
  foreign keys are on and records exist. A new, empty database may run it with
  foreign keys on.
- Migration `009-version-3-1-0.sql` records software version 3.1.0. It changes no
  table, column, or row (D334).
- Migration `010-version-3-2-0.sql` records software version 3.2.0. It changes no
  table or column (D337). In the same transaction, `ath migrate` then moves the
  `route` of each current, not deleted workout into position recordings, with
  altitude, speed, and distance recordings when the points carry them, and saves a
  new workout revision without `route` (D350). Earlier revisions and deleted
  workouts keep their points. The move needs the program's block encoding, so it is
  not in the file. A runner that runs only the file leaves routes inside their
  workouts, where they stay valid.
- Roll back the transaction on failure. A failed migration must leave the prior file
  usable.
- `ath migrate` makes a verified backup with SQLite's backup API first. It then runs
  every pending step in one write transaction. If the database changed after the
  backup, nothing is migrated and the preview must be made again.
- Software before 2.1.1 refuses a database at SQL schema 5, software before 2.1.2
  refuses one at schema 6, software before 2.1.3 refuses one at schema 7, software
  before 3.0.0 refuses one at schema 8, software before 3.1.0 refuses one at
  schema 9, and software before 3.2.0 refuses one at schema 10. To go back, restore
  the verified pre-migration backup and keep the newer file separately. The backup
  does not contain work recorded after it was made.

npm `athleticstandard@1.0.0` ships SQL schema version 1. npm `1.1.0` adds migration
002 for existing databases created by `1.0.0`.

## Stable read views

View names use the `sql_v1_` prefix for `sql_schema_version` 1. Column lists and
descriptions are in `contract.json`. Prefer these views over ad hoc joins.

| View | Role |
|---|---|
| `sql_v1_database_info` | Identity, format versions, monotonic `database_revision`. |
| `sql_v1_current_records` | Current revision for every record, including soft-deleted. |
| `sql_v1_active_records` | Current revision for records with `is_deleted = 0`. |
| `sql_v1_record_revisions` | Full revision history. |
| `sql_v1_record_deletions` | Soft-deletion audit rows. |

New SQL schema versions may add parallel `sql_vN_*` views. Retiring a view name
requires a documented migration policy change.

## Stable writable tables

Direct writers may insert and update only the tables listed as
`stable_writable_tables` in `contract.json`. Every other table is internal encoding.
Internal tables may change in a future ordered migration without a format-version
bump when they are not listed as stable.

### New record (inside one write transaction)

1. `write_transaction_start` (see above)
2. `INSERT INTO records`
3. `INSERT INTO record_revisions`
4. Insert or upsert the typed table for `record_type`
5. Insert child collection rows from the full payload
6. `UPDATE database_state SET current_revision = current_revision + 1`
7. `COMMIT`

### Correction

1. `write_transaction_start`
2. `INSERT INTO record_revisions` with `revision = current_revision + 1`
3. `UPDATE records SET current_revision`
4. Upsert the typed table for the new payload
5. **Replace child collections** (see below)
6. `UPDATE database_state SET current_revision = current_revision + 1`
7. `COMMIT`

### Child collection replacement

On every create and correction, ordered child tables and link tables are **replaced**
from the full logical payload:

1. `DELETE` all child rows whose parent column equals the record's `record_id`.
2. `INSERT` the child rows in order from the payload.

If the payload omits a child that existed before, the `DELETE` removes it. An empty
collection in the payload means delete all prior child rows and insert none.

Direct writers may use these `DELETE` statements during a correction even though
other deletes are uncommon. The tables and parent columns are listed in
`contract.json` under `collection_replacement`.

Examples: `provider_reporting_periods` for summaries with provider periods,
`authored_record_evidence` for authored records, `record_attachment_links` for
reports and nutrition entries.

### Soft delete

1. `write_transaction_start`
2. `INSERT INTO record_deletions`
3. `UPDATE records SET is_deleted = 1`
4. `UPDATE database_state SET current_revision = current_revision + 1`
5. `COMMIT`

`database_metadata` is written at creation and by each migration step.
`record_import_keys` and `record_erasure_markers` are reserved for official import and
privacy-erasure flows.

`internal_pending_file_operations` (SQL schema 5) is internal. Direct writers must not
write it. The ath program records attachment file work there that a SQL transaction
cannot include: a file written before its record commits, or a file an erasure must
still remove. Rows hold operation IDs, kinds, relative paths, and times. They hold no
health values. The table is not athlete-owned history, so a JSON package never
includes it. `ath check` reports pending rows as warnings. `contract.json` describes
each internal table under `internal_table_notes`.

`internal_change_log` (SQL schema 7) records one row for each record revision,
deletion, and erasure, with the database revision that committed it. The triggers
listed under `internal_triggers` in `contract.json` fill it in the same transaction,
so a direct writer that follows the recipes above is included: a trigger records
`database_state.current_revision + 1`, which is the revision the final `UPDATE` of
the transaction sets. Direct writers must not write the table themselves. Rows hold
record IDs and numbers, no health values, and no foreign keys. An erasure removes the
record's earlier rows and leaves one erasure row. A restore into an empty database
starts a new log.

`internal_write_receipts` and `internal_access_state` (SQL schema 7) belong to a host
program that shares a record. A receipt holds a keyed digest of an accepted request
and its result, never the request body. The access state holds one access epoch. A
database that never connects to a host keeps no receipts and an epoch of 0. Direct
writers must not write either table. None of the three is part of a JSON package.

## Enforcement

Constraints, foreign keys, and triggers in the migration enforce the two-tier wall,
revision order, deletion state, and protected links (D116). Trigger names are listed
in `contract.json` under `enforcement_triggers`. Invalid direct writes must fail in
SQLite even when the Node library is not used. The change-log triggers are listed
separately under `internal_triggers`; they enforce nothing.

## Drift check

The native tests check that `contract.json` agrees with the embedded migration
chain, the trigger names in the SQL files, and the tables the record encoder writes.
They also check that new and migrated databases match the contract exactly: every
listed table, view, column, and trigger exists, and nothing unlisted does.

In the 2.1.0 TypeScript build, `pnpm check:schema-drift` verified that:

- Generated files match the TypeScript migration source.
- A database from `createDatabase()` matches a database built with `sqlite3` and
  `migrations/001-initial.sql`, including `sqlite_master` and file header pragmas.
