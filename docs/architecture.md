# Architecture

Athletic Standard is one Rust core (`core/`), one Rust library and the `ath`
executable built on it, a WebAssembly build of the core (`wasm/`), and the
optional `ath-host` program. This document names who owns each job and follows two ordinary operations from input to the
database file. It describes the current code. Read `build-history/` for why a
choice was made; read this to find where to change something.

Paths below are relative to the repository root.

## Owners

| Job | Owner | Depends on |
|---|---|---|
| The core: no file, database, or network access (D312) | `core/` (`athleticstandard-core`) | serde, chrono |
| Record shapes, validation, JSON Schema | `core/src/model/` | `core/src/json.rs` |
| The typed rows of a record and the statements that save them | `core/src/save.rs` | model |
| Threshold and maximum heart-rate arithmetic | `core/src/thresholds.rs` | nothing |
| One JSON request in, one answer out, for every caller of the core | `core/src/engine.rs` | model, save, thresholds |
| The core as WebAssembly, with no logic of its own | `wasm/` (`athleticstandard-wasm`) | the core |
| JSON text with JavaScript's rules | `core/src/json.rs` | nothing |
| JavaScript text rules (`trim`, `Number()`) | `src/text.rs` | nothing |
| Private files, staging, durable writes, attachment files | `src/files/` | `src/error.rs` |
| SQLite connections, the one record encoder, writes, reads, migrations, backup, check, repair, stats | `src/store/` | model, files |
| Provider imports: detection, readers, matching, staging, preview, apply | `src/import/` | model, store, files |
| Complete JSON packages, conflicts, attachments, erasure | `src/package/` | model, store, files |
| Calculation settings, methods, range arithmetic, receipts, threshold outcomes, and the memory reader | `core/src/calculate/` | model, calendar, thresholds |
| The SQLite calculation reader, the reads of recordings, intensity references, and threshold windows, and the database entry points (`ath apply`, `ath calculate`) | `src/calculate/` | core, store |
| Calendar days, timezones, and range bounds | `core/src/calendar.rs` | model |
| Series and record views, the saved profile timezone | `src/view/` | model, store |
| Prediction evidence, grading, backtest | `src/prediction/` | model, store, calculate |
| `ath log` planning | `src/log.rs` | model, store |
| Optional network and system services: password store, model gateways, updates, the Garmin pull, and a local copy of a hosted record (browser sign-in and sync, D313) | `src/runtime/` | model, import, package |
| Partial packages and the sync merge two copies of one record share | `src/package/sync.rs` | store |
| Shipped skills, embedded on every platform | `core/src/assets.rs` | nothing |
| Installed skill copies and shipped mappings | `src/assets/` | core, files |
| Limits on untrusted input | `src/input_policy.rs` | nothing |
| Arguments, help, prompts, rendering | `src/cli/` | everything above |
| The npm launcher, JavaScript client, and Zod compatibility facade | `packages/npm/` | the `ath` executable |
| The npm loader for the WebAssembly core (`athleticstandard/core`) | `packages/npm/src/core.ts` | the WebAssembly core |
| Hosting many athletes' records: sign-in checks, grants, the HTTPS API, write receipts, working copies, attachment buckets | `host/` (`ath-host`) | the library with its `changesets` feature |
| The npm host connection (`connectHost`) | `packages/npm/src/host.ts` | the host API |
| iPhone and Android bindings: the UniFFI crate, the Swift package (manifest: root `Package.swift`), the Android library, the example apps, their build and test scripts | `mobile/` ([app guide](https://github.com/mwhitham/ath/blob/main/mobile/README.md), [contributing](https://github.com/mwhitham/ath/blob/main/mobile/CONTRIBUTING.md)) | the core, with its `uniffi` feature |

Rules that keep this table true:

- `core/` has no database, terminal, network, or process dependency, so the
  WebAssembly build runs the same code (gate 5, `tests/wasm_gate.rs`).
- `src/store/` never prompts and never calls a model.
- `src/store/` keeps its SQLite connection and transactions private (D223).
  Public operations take a `Store`. Code outside the library that needs SQL
  opens its own connection to the database file, as a direct-SQL client does.
- Readers in `src/import/` produce typed candidates. They never write SQL.
- `src/cli/` holds no record-to-table mapping, matching rule, grading
  arithmetic, or history rule. It parses, calls one library operation, and
  renders the result.
- Local record commands never start a network client or a credential store.
- The `cli` feature, on by default, holds `src/cli/`, `src/import/`,
  `src/runtime/`, `src/prediction/`, `src/log.rs`, package zips
  (`src/package/zipped.rs`), and the protocol operations that use them. The phone storage binding builds the library without it, so
  the store, packages, calculations, and views must not depend on those
  modules (D327). `mobile/tests/dependencies.rs` checks the result.
- A calculation reads only through `CalculationReader` (D326). Its SQL lives
  in `src/calculate/sqlite.rs`, with the 3.0.0 reads of recordings, intensity
  references, and threshold windows in `src/calculate/recorded.rs`,
  `recorded_inputs.rs`, and `window.rs`. `core/src/calculate/memory.rs`
  answers the same requests from supplied records, and refuses the 3.0.0
  recording and threshold requests, which need a database.
  `tests/calculate_readers.rs` runs every worked example and every case in
  `tests/calculation_support/cases.rs` on both readers and compares the
  complete results. A new filter in one reader needs the same filter in the
  other and a case that exercises it.
- `protocol::run_in_process` runs a protocol operation on a store the caller
  holds open. The phone binding uses it, so phone edits get the same handlers
  as the npm client.
- `host/` never writes record tables with its own SQL. It calls the library for
  every record operation. In remote mode it sends the row changes the library
  recorded (D268). [`hosting.md`](hosting.md) is the guide for operators and app
  developers.

## The one record encoder

A record's current state lives in three places that must agree: the complete
JSON in `record_revisions`, a typed row in the record type's table, and ordered
child rows for its collections. `core/src/save.rs` is the only code that maps
a record onto those rows. `typed_columns` and `child_rows` describe the mapping
as data, and `save_statements` lists the exact statements that store it.
`src/store/encode.rs` runs those statements in the write's transaction. `ath check` compares the same
description with what is stored, and `ath repair` rebuilds rows from it. A new
field is mapped once, in `save.rs`, or not at all if it lives only in the JSON.

## One correction, from input to disk

`ath correct <record-id> --revision 3 --data '{...}' --yes`

1. `src/cli/parse.rs` reads the arguments from the command table in
   `src/cli/spec.rs`. `src/cli/commands/edit.rs` finds the database
   (`Context::find_database`) and opens it for writing
   (`Context::open_for_write`), which refuses an outdated database or offers
   `ath migrate` in a terminal, and finishes any pending attachment cleanup.
2. The command reads the current record (`Store::get_record`) and parses
   `--data` with the record type's shape: `RecordData::decode` in
   `core/src/model/record.rs`. A bad field is refused here with the published
   message, such as `data.end_at: Workout session end cannot precede its start`.
3. The command renders the preview and asks for confirmation, unless `--yes`.
   `--json` prints the preview and writes nothing.
4. The command builds one `Correction` and hands it to
   `package::apply_with_attachments`, which calls `Store::apply`
   (`src/store/write.rs`) directly when no `--attachment` was given. With
   attachments, it first writes and synchronizes the files and records them as
   pending work, so the transaction never names a missing file. In one
   immediate SQLite transaction the store checks
   that the record is still at revision 3, validates the complete new current
   record, inserts revision 4 into `record_revisions`, writes the typed row and
   child rows through `encode::write_current_state`, moves `records` to
   revision 4, checks prediction links and grades
   (`validate_relationships`), and advances the database revision once.
   Foreign keys are checked at commit. SQLite triggers still refuse a broken
   revision chain or a source claim on an athlete report even if this code
   were bypassed.
5. The file stays owner-only, and the command prints the result.

## One provider import, from input to disk

`ath import ./whoop-export --yes`

1. `src/cli/commands/write.rs` opens the database for writing and calls
   `import::preview` (`src/import/provider.rs`). No write lock is held while
   the input is read.
2. `src/import/detect.rs` classifies the input: a package, a provider export,
   or a single file. `src/import/input.rs` reads folders and zip archives under
   the limits in `src/input_policy.rs`, measuring expanded bytes as it reads.
3. The registered reader, here `src/import/whoop.rs`, streams rows and sends a
   typed `Candidate` for each record to the `CandidateSink`: complete record
   data with its time and value receipts, a match key, and a section. It names
   sources through the sink, so a measured record always has a source. It
   reports each skipped row with a reason and an example.
4. The sink validates each candidate as a complete current record and stages
   it in a private temporary SQLite file (`src/import/staging.rs`), so a large
   export never sits in memory.
5. Matching compares each staged candidate with the live database by import
   key: new, matching, changed, or conflict. A changed record in an ambiguous
   group is a conflict, never a guess. Two devices that describe one workout
   stay two source records.
6. The preview records the database revision it was built from. The command
   renders it, or prints it with `--json`.
7. With confirmation, `ProviderPreview::apply` opens one write transaction,
   refuses a stale plan if the database revision moved, writes new sources,
   new records, and corrections through `store::write::write_in` in bounded
   batches, inserts import keys, and advances the database revision once. A
   plan with nothing to write leaves the revision unchanged. The staging file
   is removed when the preview is dropped.

## Packages and files

`src/package/` exports one consistent read snapshot to a private staging folder
and publishes it by rename, with the manifest written last. Restore and merge
write through the same encoder. SQLite cannot commit file changes, so
attachment writes and erasure record their file work in the internal table
`internal_pending_file_operations` (migration 005). A later write command
finishes or cleans up that work; `ath check` reports it.

## Contracts outside the code

- `spec/sql/migrations/*.sql` are the executable migrations, embedded unchanged.
  `spec/sql/contract.json` describes what direct-SQL clients may rely on.
- `schema/<version>/` holds the published JSON Schema files, generated from
  `core/src/model/` (`core/src/model/json_schema.rs`).
- `skills/` and `mappings/` are built into the program by `build.rs`.
- `tests/vectors/` and `tests/golden/` hold the recorded 2.1.0 behavior that
  the native code is compared with. `tools/reference/` holds the generators
  that recorded them from the reference program.
- `tests/generated.rs` is the one generation entry point. It builds the JSON
  Schema files, the npm protocol module, the skill's command reference, and the
  demo database in `examples/demo-athlete/`, and fails when a committed copy
  differs. `ATH_WRITE_GENERATED=1 cargo test --test generated` writes them.

## Adding things

- A new optional field on a record: declare it in `core/src/model/data.rs`, add a
  typed column in `core/src/save.rs` only if direct SQL needs it, then run
  `ATH_WRITE_GENERATED=1 cargo test --test generated`. Nothing else maps fields.
- A new provider: write a reader that implements `ProviderReader` and a
  detection rule (`src/import/README.md`). It needs no SQL and no command code.
- A new command: add it to the table in `src/cli/spec.rs` and a handler in
  `src/cli/commands/` that calls a library operation.
