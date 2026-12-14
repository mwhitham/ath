/**
 * `athleticstandard/database`: read and write a local Athletic Standard SQLite
 * database from JavaScript.
 *
 * Most functions send one named operation to the native `ath` executable,
 * which does the work in a new process. That process opens and checks the
 * database file again for each call. This module holds no SQL, import rule,
 * arithmetic, or record check of its own. A few functions, such as
 * `applyLogPlan`, combine other functions of this module.
 */
import { AsyncLocalStorage } from "node:async_hooks";
import { Buffer } from "node:buffer";
import { mkdtemp, realpath, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { NATIVE_CONSTANTS, type AttachmentFile } from "./generated/protocol.js";
import { defined, itemsOf, onDatabase, outputOf } from "./client/call.js";
import {
  MigrationRequiredError,
  PackageRepresentationError,
} from "./client/errors.js";
import {
  isOpen,
  makeHandle,
  markSkipCheckpoint,
  parseDatabaseTarget,
  skipsCheckpoint,
  targetOf,
} from "./client/handle.js";
import { remoteTargetRefusal } from "./client/remote.js";
import { callAsync, callSync } from "./client/worker.js";
import type {
  CurrentRecordT,
  EvidenceReferenceT,
  RecordActorT,
  RecordRevisionT,
  SeriesQuantity,
} from "./schema.js";
import type {
  AsOfQuery,
  AthleticDatabase,
  BacktestReplay,
  CalculateOptions,
  CalculationResult,
  CompleteRequest,
  CompleteResponse,
  ConfirmedMigrationResult,
  ConfirmedProviderRepairResult,
  CorrectRecordInput,
  DatabaseCheckResult,
  DatabaseMetadata,
  DatabaseStats,
  DeleteRecordInput,
  EraseRecordInput,
  ErasurePreview,
  EvidenceReferenceResolution,
  ExecuteConfirmedRepairOptions,
  ExportDatabaseOptions,
  ExportDatabaseResult,
  InstantRange,
  ListRecordOptions,
  LoadedPackage,
  LogPlan,
  MeasurementQuery,
  MigrationPreview,
  OpenDatabaseOptions,
  PackageConflictSet,
  PackageImportPreview,
  PackageImportResolution,
  PredictionEvidence,
  PredictionGradePlan,
  PreparedAttachment,
  ProviderEncodingRepairResult,
  ProviderImportChange,
  ProviderImportPreview,
  ProviderRecordDraft,
  RecordLink,
  SeriesQuery,
  SeriesView,
  SeriesViewOptions,
  SessionQuery,
  V1BacktestReport,
  WriteRecordChangesInput,
  WriteRecordInput,
  WriteRecordsOptions,
} from "./types.js";

export type {
  AsOfQuery,
  AthleticDatabase,
  BacktestReplay,
  BaselineStats,
  CalculateOptions,
  CalculationGroup,
  CalculationOperation,
  CalculationRecordKind,
  CalculationResult,
  ConfirmedMigrationResult,
  ConfirmedProviderRepairResult,
  CorrectRecordInput,
  DatabaseCheckIssue,
  DatabaseCheckResult,
  DatabaseMetadata,
  DatabaseStats,
  DeleteRecordInput,
  EraseRecordInput,
  ErasureAttachment,
  ErasurePreview,
  ErasureRecord,
  EvidenceReferenceResolution,
  ExpectedCurrentRevision,
  ExportDatabaseOptions,
  ExportDatabaseResult,
  ListRecordOptions,
  LoadedPackage,
  LogPlan,
  MeasurementQuery,
  MigrationPreview,
  MigrationStepPreview,
  OpenDatabaseOptions,
  PackageConflictSet,
  PackageImportConflict,
  PackageImportPreview,
  PackageImportResolution,
  PredictionEvidence,
  PredictionGradePlan,
  PreparedAttachment,
  ProviderEncodingRepairResult,
  ProviderImportConflict,
  ProviderImportPreview,
  ProviderPeriodType,
  RecordLink,
  SeriesCoverageStats,
  SeriesDay,
  SeriesQuery,
  SeriesView,
  SeriesViewOptions,
  SessionQuery,
  SourceStats,
  StructuredLogInput,
  TimeRange,
  V1BacktestReport,
  WriteRecordChangesInput,
  WriteRecordInput,
  WriteRecordsOptions,
} from "./types.js";
export { MigrationRequiredError, PackageRepresentationError };

// ---- Constants --------------------------------------------------------------

/**
 * The SQL schema version this package reads and writes.
 *
 * A database with a lower version must be migrated before normal use; see
 * {@link executeConfirmedDatabaseMigration}. A database with a higher version
 * was written by a newer `ath`, and opening it is refused.
 */
export const SQL_SCHEMA_VERSION = NATIVE_CONSTANTS.SQL_SCHEMA_VERSION;
/**
 * The number in the `application_id` field of the SQLite file header of every
 * database this package creates.
 *
 * It is the text `ATH1` read as a 32-bit whole number. Opening a file whose
 * `application_id` holds a different number, other than zero, is refused.
 */
export const SQLITE_APPLICATION_ID = NATIVE_CONSTANTS.SQLITE_APPLICATION_ID;
/**
 * The marker text, `ATH1`, in the `database_metadata` table of every database.
 *
 * Opening a database with a different marker is refused.
 */
export const SQLITE_APPLICATION_MARKER = NATIVE_CONSTANTS.SQLITE_APPLICATION_MARKER;
/**
 * The largest attachment file {@link prepareAttachments} accepts, in bytes.
 *
 * It is 25 MiB, or 26,214,400 bytes.
 */
export const MAX_ATTACHMENT_BYTES: number = NATIVE_CONSTANTS.MAX_ATTACHMENT_BYTES;
/**
 * The names of the range calculations {@link calculate} can run, such as
 * `summary`, `baseline`, and `trend`.
 */
export const CALCULATION_OPERATIONS = NATIVE_CONSTANTS.CALCULATION_OPERATIONS;
/**
 * The kinds of record a calculation can read: `measurement`,
 * `provider-score`, `provider-summary`, and `session-summary`.
 */
export const CALCULATION_RECORD_KINDS = NATIVE_CONSTANTS.CALCULATION_RECORD_KINDS;

// ---- Handles and temporary folders -----------------------------------------

/** Each worker starts fresh, so the backup-name counter 2.1.0 kept in its process lives here. */
let backupNameSequence = 0;

function nextBackupSequence(): number {
  backupNameSequence = (backupNameSequence + 1) % 10_000;
  return backupNameSequence;
}

function warnAll(warnings: readonly string[], warn: (message: string) => void): void {
  for (const warning of warnings) {
    warn(warning);
  }
}

/**
 * Creates a new, empty database file and returns a handle to it.
 *
 * The file must not exist yet, and an existing file is never replaced.
 * Missing parent folders are created. Only the file's owner can read or write
 * the new file. The file uses write-ahead log (WAL) mode, where SQLite keeps
 * recent changes in a side file.
 *
 * @param target - A file path or a `file:` URL. A remote URL, such as
 * `libsql://...`, is refused, because this package opens local files only.
 * @param options - `databaseId` is the database ID to store, a lowercase
 * UUIDv7. A new one is made by default. `createdAt` is the creation time to
 * store, a UTC instant such as `2026-01-02T03:04:05.678Z`. It is now by
 * default.
 * @throws `ZodError` when `databaseId` or `createdAt` is not valid.
 */
export async function createDatabase(
  target: string,
  options: { databaseId?: string; createdAt?: string } = {},
): Promise<AthleticDatabase> {
  const parsed = parseDatabaseTarget(target);
  if (parsed.localPath === undefined) {
    // 2.1.0 checked the options before it connected.
    if (options.databaseId !== undefined) {
      callSync("model.parse", { schema: "DatabaseId", value: options.databaseId });
    }
    if (options.createdAt !== undefined) {
      callSync("model.parse", { schema: "UtcTimestamp", value: options.createdAt });
    }
    throw remoteTargetRefusal(parsed.url);
  }
  const created = await callAsync(
    "database.create",
    defined({
      path: parsed.localPath,
      database_id: options.databaseId,
      created_at: options.createdAt,
    }),
  );
  return makeHandle(parsed.localPath, created.output.database_id, {
    allowOutdatedSchema: false,
    skipCheckpointOnRelease: false,
  });
}

/**
 * Opens an existing database file and returns a handle to it.
 *
 * The open checks the file's header, its metadata, and its SQL schema
 * version. It refuses a path through a symbolic link, or in a folder that
 * other users can write to. Then it switches the file to write-ahead log (WAL)
 * mode, where SQLite keeps recent changes in a side file, unless `deferWal` is
 * true.
 *
 * Each security warning goes to `onSecurityWarning`, or to `console.warn` by
 * default. The handle holds no open connection. Each later call opens and
 * checks the file again, and refuses it if a different database now has that
 * path.
 *
 * @param target - A file path or a `file:` URL. A remote URL, such as
 * `libsql://...`, is refused, because this package opens local files only.
 * @throws {@link MigrationRequiredError} when the database needs a SQL schema
 * migration and `allowOutdatedSchema` is not true.
 */
export async function openDatabase(
  target: string,
  options: OpenDatabaseOptions = {},
): Promise<AthleticDatabase> {
  const parsed = parseDatabaseTarget(target);
  if (parsed.localPath === undefined) {
    throw remoteTargetRefusal(parsed.url);
  }
  const opened = await callAsync("database.open", {
    path: parsed.localPath,
    allow_outdated_schema: options.allowOutdatedSchema === true,
    defer_wal: options.deferWal === true,
    now_iso: new Date().toISOString(),
    sequence: nextBackupSequence(),
  });
  warnAll(opened.output.warnings, options.onSecurityWarning ?? console.warn);
  return makeHandle(parsed.localPath, opened.output.database_id, {
    allowOutdatedSchema: options.allowOutdatedSchema === true,
    skipCheckpointOnRelease: false,
  });
}

/**
 * Opens a database file read-only, to look at it before a migration.
 *
 * The open never changes the file or its journal mode. It accepts a database
 * that still needs a SQL schema migration. Each security warning goes to
 * `onSecurityWarning`, or to `console.warn` by default.
 *
 * Only the open is read-only. A write function called with the returned
 * handle still opens the file for writing. {@link releaseLocalDatabase} closes
 * this handle without opening the file again.
 *
 * @param target - A file path or a `file:` URL. A remote URL is refused.
 */
export async function inspectDatabase(
  target: string,
  options: Pick<OpenDatabaseOptions, "onSecurityWarning"> = {},
): Promise<AthleticDatabase> {
  const parsed = parseDatabaseTarget(target);
  if (parsed.localPath === undefined) {
    throw remoteTargetRefusal(parsed.url);
  }
  const inspected = await callAsync("database.inspect", { path: parsed.localPath });
  warnAll(inspected.output.warnings, options.onSecurityWarning ?? console.warn);
  return makeHandle(parsed.localPath, inspected.output.database_id, {
    allowOutdatedSchema: true,
    skipCheckpointOnRelease: true,
  });
}

/**
 * Makes {@link releaseLocalDatabase} close this handle without opening the
 * file again.
 *
 * By default, a release opens the file for writing once more, to move recent
 * changes out of the write-ahead log (WAL) side file. Call this when the
 * release must not write to the file. Handles from {@link inspectDatabase}
 * already skip that step.
 */
export function markSkipWalCheckpointOnRelease(database: AthleticDatabase): void {
  markSkipCheckpoint(database);
}

/**
 * Closes a database handle after moving recent changes into the main
 * database file.
 *
 * SQLite keeps recent changes in a side file, the write-ahead log (WAL). The
 * release opens the file for writing once more, which moves those changes
 * into the main file and empties the side file. It tries once and does not
 * wait for other readers. A failure in that step is ignored, and the handle
 * still closes.
 *
 * Handles marked with {@link markSkipWalCheckpointOnRelease}, and handles from
 * {@link inspectDatabase}, close without that step.
 */
export async function releaseLocalDatabase(database: AthleticDatabase): Promise<void> {
  if (!database.isLocal) {
    database.close();
    return;
  }
  if (isOpen(database) && !skipsCheckpoint(database)) {
    try {
      await onDatabase(database, "database.release", {});
    } catch {
      // The file may be read-only or already gone; 2.1.0 ignored this too.
    }
  }
  database.close();
}

/**
 * Makes a new folder in the system's temporary folder and returns its path.
 *
 * Only the current user can open the new folder. Its name starts with
 * `prefix`, followed by random characters. The path uses the temporary
 * folder's real location, without symbolic links. On macOS, for example,
 * `/var` is a link to `/private/var`.
 */
export async function makeTemporaryDirectory(prefix: string): Promise<string> {
  return mkdtemp(join(await realpath(tmpdir()), prefix));
}

/**
 * Removes a folder and everything in it.
 *
 * A missing folder is not an error. The removal tries again up to five times,
 * 100 milliseconds apart, while another process still holds files open.
 */
export async function removeTemporaryDirectory(path: string): Promise<void> {
  (globalThis as { gc?: () => void }).gc?.();
  await new Promise((resolve) => setImmediate(resolve));
  await rm(path, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
}

// ---- Backups and migration --------------------------------------------------

/**
 * Formats a time as the short UTC text used in backup file names, such as
 * `20260115T120000.123Z`.
 *
 * This function needs no database.
 */
export function formatMigrationBackupTimestamp(date: Date): string {
  return callSync("backup.timestamp", { iso: date.toISOString() });
}

/**
 * Returns the default path of a migration backup for a database file.
 *
 * The path is `<database file>.migration-backup.<time>-<n>.sqlite`, beside
 * the database. `<n>` is a counter this module keeps, so two names made in
 * the same millisecond differ. This function creates no file.
 *
 * @param now - The time to put in the name. Defaults to the current time.
 */
export function defaultMigrationBackupPath(databasePath: string, now = new Date()): string {
  return callSync("backup.default_path", {
    database_path: databasePath,
    now_iso: now.toISOString(),
    sequence: nextBackupSequence(),
  });
}

/**
 * Returns the `.backup` command that copies a database to `backupPath` with
 * the `sqlite3` command-line program.
 *
 * The path is in double quotes, with quotes, backslashes, and line breaks
 * escaped. The command ends with a line break. This package makes its own
 * backups with the SQLite library instead; see {@link createVerifiedSqliteBackup}.
 */
export function sqlite3BackupDotCommand(backupPath: string): string {
  return callSync("backup.sqlite3_command", { backup_path: backupPath });
}

/**
 * Copies a database to a new backup file and checks the copy.
 *
 * The copy comes from one read snapshot of the database at `sourcePath`,
 * through the SQLite backup feature. The check compares SQLite integrity,
 * metadata, database ID, schema version, database revision, and record count.
 * A copy that fails the check is removed.
 *
 * The backup is one file, with no write-ahead log beside it. Only its owner
 * can read it. An existing file at `backupPath` is never replaced.
 *
 * @param sourceDatabase - An open handle on the source database. It must name
 * a local file.
 * @param sourceMetadata - The metadata the copy must match, from
 * {@link readDatabaseMetadata}.
 * @throws When `sourceDatabase` is closed or is not a local database.
 */
export async function createVerifiedSqliteBackup(
  sourceDatabase: AthleticDatabase,
  sourcePath: string,
  backupPath: string,
  sourceMetadata: DatabaseMetadata,
): Promise<void> {
  if (!sourceDatabase.isLocal) {
    throw new Error("SQL schema migration backup requires a local database file");
  }
  targetOf(sourceDatabase);
  await callAsync("database.backup", {
    source_path: sourcePath,
    backup_path: backupPath,
    source_metadata: sourceMetadata,
  });
}

/**
 * Returns true when the metadata's SQL schema version is older than
 * {@link SQL_SCHEMA_VERSION}.
 *
 * This function needs no database. Pass it the metadata from
 * {@link readDatabaseMetadata}.
 */
export function databaseNeedsMigration(metadata: DatabaseMetadata): boolean {
  return callSync("migration.needs_migration", { metadata });
}

/**
 * Builds the migration plan for a database with this metadata, without
 * changing anything.
 *
 * The plan lists each SQL schema step to apply. It includes a backup path only
 * when `localPath` is given and a migration can run. This function needs no
 * open database.
 *
 * @param metadata - The database's metadata, from {@link readDatabaseMetadata}.
 * @param localPath - The database file path, used to name the planned backup.
 * @param now - The time to put in the backup name. Defaults to the current
 * time.
 */
export function buildMigrationPreview(
  metadata: DatabaseMetadata,
  localPath?: string,
  now = new Date(),
): MigrationPreview {
  return callSync(
    "migration.preview",
    defined({
      metadata,
      local_path: localPath,
      now_iso: now.toISOString(),
      sequence: nextBackupSequence(),
    }),
  );
}

/**
 * Reads the database's metadata: its marker, SQL schema version, format
 * version, database ID, and creation time.
 *
 * This function only reads.
 */
export async function readDatabaseMetadata(database: AthleticDatabase): Promise<DatabaseMetadata> {
  return outputOf(database, "database.metadata", {});
}

/**
 * Applies every pending SQL schema step in one transaction, without making a
 * backup.
 *
 * This changes the database file. It does nothing when the database is up to
 * date. Open the handle with `allowOutdatedSchema: true`. Make your own backup
 * first, or call {@link executeConfirmedDatabaseMigration}, which makes a
 * checked backup before it migrates.
 *
 * @throws When no migration path leads from the database's version to
 * {@link SQL_SCHEMA_VERSION}.
 */
export async function applyPendingDatabaseMigrations(database: AthleticDatabase): Promise<void> {
  await onDatabase(database, "database.apply_migrations", {});
}

/**
 * Applies every pending SQL schema step without making a backup, as
 * {@link applyPendingDatabaseMigrations} does.
 *
 * Prefer {@link executeConfirmedDatabaseMigration}, which makes a checked
 * backup first.
 */
export async function migrateDatabase(database: AthleticDatabase): Promise<void> {
  await applyPendingDatabaseMigrations(database);
}

/**
 * Makes a checked backup of the database, then applies every pending SQL
 * schema step in one transaction.
 *
 * These are the steps `ath migrate` takes after the person confirms. Open the
 * handle with `allowOutdatedSchema: true`, and review the plan from
 * {@link buildMigrationPreview} first. When no migration is needed, it makes
 * no backup and returns `migrated: false`.
 *
 * The migration changes nothing when the database changed after the backup
 * was made. Any other failure undoes the whole migration, and the error names
 * the backup.
 *
 * @param options - `backupPath` is the new backup file. By default, a name
 * beside the database is made from `now`, which defaults to the current time.
 * @throws When the database changed after the backup, or when no migration
 * path leads to {@link SQL_SCHEMA_VERSION}.
 */
export async function executeConfirmedDatabaseMigration(
  database: AthleticDatabase,
  options: { backupPath?: string; now?: Date } = {},
): Promise<ConfirmedMigrationResult> {
  return outputOf(
    database,
    "database.migrate_confirmed",
    defined({
      backup_path: options.backupPath,
      now_iso: (options.now ?? new Date()).toISOString(),
      sequence: nextBackupSequence(),
    }),
  );
}

// ---- Records ----------------------------------------------------------------

/** Attachment files prepared for the write that runs inside withPreparedAttachmentFiles. */
interface AttachmentScope {
  database: AthleticDatabase;
  files: Map<string, AttachmentFile>;
}

const attachmentScope = new AsyncLocalStorage<AttachmentScope>();

/** The prepared files whose attachment records this write creates. */
function attachmentFilesFor(
  database: AthleticDatabase,
  inputs: readonly WriteRecordInput[],
): AttachmentFile[] | undefined {
  const scope = attachmentScope.getStore();
  if (scope === undefined || scope.database !== database) {
    return undefined;
  }
  const files: AttachmentFile[] = [];
  for (const input of inputs) {
    const file = input.record_id === undefined ? undefined : scope.files.get(input.record_id);
    if (input.record_type === "attachment" && file !== undefined) {
      files.push(file);
      scope.files.delete(input.record_id!);
    }
  }
  return files.length === 0 ? undefined : files;
}

/**
 * Writes new records to the database as one change.
 *
 * Each input is checked as a complete record before anything is saved. All
 * the records save together, or none do. A measured record must name its
 * source in `data.source_id`, and an athlete report cannot name one.
 *
 * Inside {@link withPreparedAttachmentFiles}, a prepared attachment record
 * saves together with its file.
 *
 * @returns The saved records, in input order, and the database revision after
 * the write.
 * @throws `ZodError` when an input is not a valid record.
 * @throws An error whose `code` is `ATH_STALE` when a record in
 * `expected_current_revisions` is deleted or not at the expected revision.
 */
export async function writeRecords(
  database: AthleticDatabase,
  inputs: readonly WriteRecordInput[],
  options: WriteRecordsOptions = {},
): Promise<{ records: CurrentRecordT[]; database_revision: number }> {
  targetOf(database);
  return outputOf(
    database,
    "records.write",
    defined({
      inputs,
      expected_current_revisions: options.expected_current_revisions,
      attachments: attachmentFilesFor(database, inputs),
    }),
  );
}

/**
 * Writes one new record. It calls {@link writeRecords} with a single input.
 *
 * @returns The saved record and the database revision after the write.
 */
export async function writeRecord(
  database: AthleticDatabase,
  input: WriteRecordInput,
): Promise<{ record: CurrentRecordT; database_revision: number }> {
  const result = await writeRecords(database, [input]);
  return { record: result.records[0]!, database_revision: result.database_revision };
}

/**
 * Writes corrections to existing records, and new records, as one change.
 *
 * All the changes save together, or none do. Each correction replaces a
 * record's `data` and keeps its `extensions`. New records in this call save
 * without their `extensions`. Inside {@link withPreparedAttachmentFiles}, a
 * prepared attachment record saves together with its file.
 *
 * @returns The saved records and the database revision after the write.
 * @throws An error whose `code` is `ATH_STALE` when a corrected record, or a
 * record in `expected_current_revisions`, changed after you read it.
 */
export async function writeRecordChanges(
  database: AthleticDatabase,
  input: WriteRecordChangesInput,
): Promise<{ records: CurrentRecordT[]; database_revision: number }> {
  targetOf(database);
  return outputOf(
    database,
    "records.write_changes",
    defined({
      corrections: input.corrections,
      records: input.records,
      expected_current_revisions: input.expected_current_revisions,
      attachments: attachmentFilesFor(database, input.records ?? []),
    }),
  );
}

/**
 * Saves a new revision of an existing record with new `data`.
 *
 * The record keeps its ID, and its earlier revisions stay. Leave out
 * `extensions` to keep the record's current extension values.
 *
 * @returns The corrected record and the database revision after the write.
 * @throws An error whose `code` is `ATH_STALE` when the record is not at
 * `expected_revision`.
 * @throws When the record does not exist or is deleted.
 */
export async function correctRecord(
  database: AthleticDatabase,
  input: CorrectRecordInput,
): Promise<{ record: CurrentRecordT; database_revision: number }> {
  return outputOf(database, "records.correct", input);
}

/**
 * Deletes a record and keeps its history.
 *
 * A deleted record is left out of current views and queries. Its data and
 * revisions stay in the database. To remove a record's values for good, use
 * {@link previewRecordErasure} and {@link eraseRecord} instead.
 *
 * @returns The record ID, the revision that was deleted, and the database
 * revision after the write.
 * @throws An error whose `code` is `ATH_STALE` when the record is not at
 * `expected_revision`.
 */
export async function deleteRecord(
  database: AthleticDatabase,
  input: DeleteRecordInput,
): Promise<{ record_id: string; record_revision: number; database_revision: number }> {
  return outputOf(database, "records.delete", input);
}

/**
 * Reads one record at its current revision.
 *
 * A deleted record is returned too, with `is_deleted` set to true. This
 * function only reads.
 *
 * @returns The record, or `null` when no record has that ID.
 */
export async function readRecord(
  database: AthleticDatabase,
  recordId: string,
): Promise<CurrentRecordT | null> {
  return outputOf(database, "records.read", { record_id: recordId });
}

/** Another name for {@link readRecord}. */
export { readRecord as getRecord };

/**
 * Lists records at their current revisions, oldest first.
 *
 * Records are sorted by `created_at`, then by record ID. Deleted records are
 * left out unless `include_deleted` is true. This function only reads.
 */
export async function listRecords(
  database: AthleticDatabase,
  options: ListRecordOptions = {},
): Promise<CurrentRecordT[]> {
  return itemsOf(database, "records.list", options);
}

/**
 * Reads every saved revision of a record, oldest first.
 *
 * This function only reads. It returns an empty list when no record has that
 * ID.
 */
export async function readRecordRevisions(
  database: AthleticDatabase,
  recordId: string,
): Promise<RecordRevisionT[]> {
  return itemsOf(database, "records.revisions", { record_id: recordId });
}

/**
 * Reads every link into and out of a record, such as the source a
 * measurement names.
 *
 * Links are sorted by direction, relation, record ID, and revision. This
 * function only reads.
 */
export async function readRecordLinks(
  database: AthleticDatabase,
  recordId: string,
): Promise<RecordLink[]> {
  return outputOf(database, "records.links", { record_id: recordId });
}

/**
 * Formats a record as the plain text `ath records show` prints.
 *
 * This function needs no database.
 *
 * @param options - `revision` is the revision to show. `history` and `links`
 * add the record's revisions and links, from {@link readRecordRevisions} and
 * {@link readRecordLinks}.
 */
export function renderRecord(
  record: CurrentRecordT,
  options: {
    revision?: RecordRevisionT;
    history?: readonly RecordRevisionT[];
    links?: readonly RecordLink[];
  } = {},
): string {
  return callSync(
    "render.record",
    defined({ record, revision: options.revision, history: options.history, links: options.links }),
  );
}

/**
 * Formats records as the plain-text list `ath records list` prints.
 *
 * This function needs no database.
 */
export function renderRecordList(records: readonly CurrentRecordT[]): string {
  return callSync("render.record_list", { records });
}

/**
 * Makes a new UUIDv7, the lowercase ID form used for records and databases.
 *
 * A UUIDv7 is a UUID that begins with the time it was made, so newer IDs sort
 * after older ones.
 *
 * @param now - The time to put in the ID, in whole milliseconds since
 * 1970-01-01 UTC. Defaults to the current time.
 * @throws When `now` is negative, not a whole number, or too large for the
 * ID's 48-bit time field.
 */
export function createUuidV7(now?: number): string {
  if (now === undefined) {
    return callSync("ids.uuid_v7", {});
  }
  // JSON has no NaN or Infinity; text keeps them distinct from a missing time.
  return callSync("ids.uuid_v7", { now: Number.isFinite(now) ? now : String(now) });
}

// ---- Queries and views ------------------------------------------------------

/**
 * Finds current point measurements, such as resting heart rate, in time order.
 *
 * Deleted records are always left out. Measurements from manual sources are
 * left out unless `include_manual` is true. Results are sorted by
 * `recorded_at`, then by record ID. This function only reads.
 */
export async function queryMeasurements(
  database: AthleticDatabase,
  query: MeasurementQuery = {},
): Promise<CurrentRecordT[]> {
  return itemsOf(database, "query.measurements", { query });
}

/**
 * Finds current measurement samples of one quantity, such as heart rate, in
 * time order.
 *
 * Deleted records are always left out. Samples from manual sources are left
 * out unless `include_manual` is true. Set `order` to `descending` for the
 * newest first. This function only reads.
 */
export async function querySeries(
  database: AthleticDatabase,
  query: SeriesQuery,
): Promise<CurrentRecordT[]> {
  return itemsOf(database, "query.series", { query });
}

/**
 * Finds current sleep and workout sessions, sorted by start time.
 *
 * Set `session_type` to read one kind only. Deleted records are always left
 * out. Sessions from manual sources are left out unless `include_manual` is
 * true. This function only reads.
 */
export async function querySessions(
  database: AthleticDatabase,
  query: SessionQuery = {},
): Promise<CurrentRecordT[]> {
  return itemsOf(database, "query.sessions", { query });
}

/**
 * Returns each record as the database knew it at a past time.
 *
 * For each record, it returns the newest revision whose `became_known_at` is
 * not after `as_of`. So a correction the database learned later does not
 * appear. A record deleted by `as_of` is left out.
 *
 * Results are sorted by `created_at`. Each result's `current_revision` is the
 * revision shown, which can be older than the record's latest. This function
 * only reads.
 */
export async function queryRecordsAsOf(
  database: AthleticDatabase,
  query: AsOfQuery,
): Promise<CurrentRecordT[]> {
  return itemsOf(database, "query.as_of", { query });
}

/**
 * Returns the calendar date, `YYYY-MM-DD`, of a timestamp in a time zone.
 *
 * This function needs no database.
 *
 * @param timeZone - An IANA time zone name, the standard form such as
 * `Europe/London`, or a fixed UTC offset such as `+05:30`.
 * @throws When the timestamp or the time zone is not valid.
 */
export function calendarDateInZone(timestamp: string, timeZone: string): string {
  return callSync("calendar.date_in_zone", { timestamp, time_zone: timeZone });
}

/**
 * Reads a measurement-sample series as one summary row per calendar day and
 * source.
 *
 * Each day row gives the sample count, minimum, maximum, and mean. Sources are
 * never combined, so two devices on one day give two rows. Samples from manual
 * sources are left out. Set `raw: true` to get the samples instead of day rows.
 *
 * It matches `ath series`, and it only reads.
 *
 * @throws When a time zone is needed and neither `options.time_zone` nor the
 * athlete profile gives one.
 */
export async function readSeriesView(
  database: AthleticDatabase,
  quantity: SeriesQuantity,
  options: SeriesViewOptions = {},
): Promise<SeriesView> {
  return outputOf(database, "view.series", { quantity, options });
}

/**
 * Turns `from` and `to` into exact UTC instants, using the given time zone or
 * the athlete profile's.
 *
 * A calendar day, `YYYY-MM-DD`, in `from` starts at its first millisecond. A
 * calendar day in `to` ends at its last millisecond. An exact UTC instant stays
 * as it is. A time zone is needed for a calendar day, and whenever `raw` is not
 * true. This function only reads.
 *
 * @throws When `from` is after `to`, or a time zone is needed and none is
 * known.
 */
export async function resolveCalendarRange(
  database: AthleticDatabase,
  options: SeriesViewOptions,
): Promise<InstantRange> {
  return outputOf(database, "view.calendar_range", { options });
}

/**
 * Turns an as-of value into an exact UTC instant.
 *
 * No value means now. An exact UTC instant stays as it is. A calendar day,
 * `YYYY-MM-DD`, becomes the last millisecond of that day, in
 * `explicitTimeZone` or the athlete profile's time zone. This function only
 * reads.
 *
 * @returns The instant, and the time zone used when `value` is a calendar day.
 * @throws When `value` is a calendar day and no time zone is known.
 */
export async function resolveAsOfTime(
  database: AthleticDatabase,
  value: string | undefined,
  explicitTimeZone?: string,
): Promise<{ as_of: string; time_zone?: string }> {
  return outputOf(database, "view.as_of_time", defined({ value, time_zone: explicitTimeZone }));
}

/**
 * Formats a series view as the plain text `ath series` prints.
 *
 * This function needs no database.
 */
export function renderSeriesView(view: SeriesView): string {
  return callSync("render.series_view", { view });
}

// ---- Checks, statistics, and repair ------------------------------------------

/**
 * Checks that the database still follows every rule of the format, and lists
 * each problem it finds.
 *
 * The check covers SQLite integrity, the header and metadata, foreign keys,
 * record shapes, revision chains, deletions, erasure markers, and attachment
 * files. It also checks the two-tier rule: measured records name a source, and
 * athlete reports do not.
 *
 * It matches `ath check`, and it only reads.
 *
 * @returns The result. `valid` is true when no issue has severity `error`.
 */
export async function checkDatabase(database: AthleticDatabase): Promise<DatabaseCheckResult> {
  return outputOf(database, "database.check", {});
}

/**
 * Counts what the database holds: records by type, sources, device
 * baselines, sample series, benchmarks, and predictions.
 *
 * It matches `ath stats`, and it only reads.
 */
export async function databaseStats(database: AthleticDatabase): Promise<DatabaseStats> {
  return outputOf(database, "database.stats", {});
}

/**
 * Formats database statistics as the plain text `ath stats` prints.
 *
 * This function needs no database.
 */
export function renderDatabaseStats(stats: DatabaseStats): string {
  return callSync("render.stats", { stats });
}

/**
 * Counts the records that an encoding repair would rebuild.
 *
 * The database keeps each record's current revision, and a copy of its fields
 * in a table for its record type. An older provider import could save that
 * copy in a different encoding, such as another JSON key order. This function
 * only reads.
 */
export async function countProviderEncodingRepairCandidates(
  database: AthleticDatabase,
): Promise<number> {
  return (await outputOf(database, "repair.candidates", {})).encoding_record_count;
}

/**
 * Counts the records whose record-type table copy disagrees with the current
 * revision in meaning.
 *
 * Fixing them needs `fromRevision: true` in
 * {@link executeConfirmedProviderEncodingRepair}, which rebuilds each copy from
 * the current revision. This function only reads.
 */
export async function countRevisionAlignRepairCandidates(
  database: AthleticDatabase,
): Promise<number> {
  return (await outputOf(database, "repair.candidates", {})).revision_align_record_ids.length;
}

/**
 * Lists the IDs of the records that
 * {@link countRevisionAlignRepairCandidates} counts.
 *
 * This function only reads.
 */
export async function listRevisionAlignRepairRecordIds(
  database: AthleticDatabase,
): Promise<string[]> {
  return (await outputOf(database, "repair.candidates", {})).revision_align_record_ids;
}

/**
 * Rebuilds record-type table rows that differ from the current revision only
 * in encoding, without making a backup.
 *
 * The repair runs in one transaction and creates no record revision. It raises
 * the database revision by one when it changes rows. It stops and changes
 * nothing when a row differs in meaning.
 *
 * Prefer {@link executeConfirmedProviderEncodingRepair}, which makes a checked
 * backup first.
 */
export async function repairProviderEncoding(
  database: AthleticDatabase,
): Promise<ProviderEncodingRepairResult> {
  return outputOf(database, "repair.provider_encoding", {});
}

/**
 * Makes a checked backup, then rebuilds record-type table rows from each
 * record's current revision.
 *
 * These are the steps `ath repair` takes after the person confirms. The repair
 * runs in one transaction and creates no record revision. When nothing needs
 * repair, it makes no backup and returns an empty `backup_path`.
 *
 * Rows that disagree in meaning need `fromRevision: true`. Review them first
 * with {@link listRevisionAlignRepairRecordIds}. The repair changes nothing
 * when the database changed after the backup.
 *
 * @throws When rows disagree in meaning and `fromRevision` is not true.
 */
export async function executeConfirmedProviderEncodingRepair(
  database: AthleticDatabase,
  options: ExecuteConfirmedRepairOptions = {},
): Promise<ConfirmedProviderRepairResult> {
  return outputOf(
    database,
    "repair.confirmed",
    defined({
      backup_path: options.backupPath,
      now_ms: options.now?.getTime(),
      from_revision: options.fromRevision,
    }),
  );
}

// ---- Calculations -------------------------------------------------------------

/**
 * Runs one built-in range calculation and returns its result with the inputs
 * it used.
 *
 * The calculation reads one snapshot of the database and writes nothing.
 * Manual sources never enter a device calculation, and sources are never
 * combined. One request reads one quantity, and mixed units are refused.
 *
 * It matches `ath calculate`.
 *
 * @throws When more than 100,000 records match, or an option does not fit the
 * operation.
 */
export async function calculate(
  database: AthleticDatabase,
  options: CalculateOptions,
): Promise<CalculationResult> {
  return outputOf(database, "calculate.range", { options });
}

/**
 * Formats a calculation result as the plain text `ath calculate` prints.
 *
 * This function needs no database.
 */
export function renderCalculation(calculation: CalculationResult): string {
  return callSync("render.calculation", { calculation });
}

// ---- Logging, attachments, grading, evidence, and backtests -------------------

/**
 * Turns one log entry into planned records, without writing anything.
 *
 * Plain text becomes one record: a manual measurement, a benchmark result, a
 * rated athlete report, or a note. Text that starts with `{` or `[` is read as
 * JSON: one {@link StructuredLogInput}, or an array of them.
 *
 * A manual measurement is saved under the manual source, so device baselines
 * leave it out. When a new result has exactly one open prediction for its
 * benchmark, the plan also links and grades them.
 *
 * Pass the plan to {@link applyLogPlan}. It matches `ath log`.
 *
 * @param input - `text` is the entry. `actor` is who made it. `created_at` is
 * the exact UTC time of the entry, now by default. `benchmark` names the
 * workout for a plain-text result.
 */
export async function planLogEntry(
  database: AthleticDatabase,
  input: { text: string; actor: RecordActorT; created_at?: string; benchmark?: string },
): Promise<LogPlan> {
  return outputOf(database, "log.plan", input);
}

/**
 * Writes the records of a log plan as one change.
 *
 * It calls {@link writeRecords} with the plan's records and expected
 * revisions. To save attachment files too, call it inside
 * {@link withPreparedAttachmentFiles}.
 *
 * @returns The saved records and the database revision after the write.
 * @throws An error whose `code` is `ATH_STALE` when a record the plan depends
 * on changed after planning.
 */
export async function applyLogPlan(
  database: AthleticDatabase,
  plan: LogPlan,
): Promise<{ records: CurrentRecordT[]; database_revision: number }> {
  return writeRecords(database, plan.inputs, {
    expected_current_revisions: plan.expected_current_revisions,
  });
}

/**
 * Reads and checks attachment files, and makes an `attachment` record input
 * for each one.
 *
 * Nothing is written. Each file must be a regular file, reached without a
 * symbolic link, and at most {@link MAX_ATTACHMENT_BYTES} bytes. Its first
 * bytes must show a PNG, JPEG, WebP, or PDF file. The database must be a local
 * file.
 *
 * Next, call {@link addAttachmentsToLogPlan}, then write inside
 * {@link withPreparedAttachmentFiles}.
 *
 * @param createdAt - The UTC time to store as each attachment record's
 * `created_at`.
 * @returns One prepared attachment per path, or an empty list when `paths` is
 * empty.
 */
export async function prepareAttachments(
  database: AthleticDatabase,
  paths: readonly string[],
  actor: RecordActorT,
  createdAt: string,
): Promise<PreparedAttachment[]> {
  if (paths.length === 0) {
    return [];
  }
  if (database.localPath === undefined) {
    throw new Error("attachment ingestion requires a local SQLite database");
  }
  const prepared = await outputOf(database, "attachments.prepare", {
    paths,
    actor,
    created_at: createdAt,
  });
  return prepared.map((attachment) => ({
    input: attachment.input,
    bytes: Buffer.from(attachment.bytes_base64, "base64"),
    final_path: attachment.final_path,
  }));
}

/**
 * Adds prepared attachment records to a log plan, and links them to the
 * plan's one athlete report or nutrition entry.
 *
 * The link puts the attachment IDs in that record's `attachment_ids`. This
 * function needs no database. It returns a new plan, or the same plan when
 * `attachments` is empty.
 *
 * @throws When the plan does not hold exactly one `athlete_report` or
 * `nutrition_entry` record.
 */
export function addAttachmentsToLogPlan(
  plan: LogPlan,
  attachments: readonly PreparedAttachment[],
): LogPlan {
  if (attachments.length === 0) {
    return plan;
  }
  return callSync("log.add_attachments", {
    plan,
    attachments: attachments.map((attachment) => attachment.input),
  });
}

/**
 * Runs `write` so that prepared attachment files save together with their
 * records.
 *
 * Inside `write`, a write to the same handle that creates a prepared
 * attachment record sends that file with it. The files and the records save
 * together, or none do. The database must be a local file.
 *
 * @returns What `write` returns.
 */
export async function withPreparedAttachmentFiles<T>(
  database: AthleticDatabase,
  attachments: readonly PreparedAttachment[],
  write: () => Promise<T>,
): Promise<T> {
  if (attachments.length === 0) {
    return write();
  }
  if (database.localPath === undefined) {
    throw new Error("attachment ingestion requires a local SQLite database");
  }
  const files = new Map<string, AttachmentFile>();
  for (const attachment of attachments) {
    const input = attachment.input;
    files.set(input.record_id!, {
      record_id: input.record_id!,
      created_at: input.created_at!,
      changed_by: input.changed_by,
      data: input.data,
      bytes_base64: Buffer.from(attachment.bytes).toString("base64"),
    });
  }
  return attachmentScope.run({ database, files }, write);
}

/**
 * Checks a prediction and a benchmark result, and plans their link and the
 * grade, without writing anything.
 *
 * Both must be current records for the same benchmark definition. Grading the
 * same pair again reuses their link. Pass the plan to {@link gradePrediction}.
 * It matches `ath grade`.
 *
 * @param input - `prediction_id` and `result_id` name the two records. `actor`
 * is who grades. `calculation_version` names the grade rule,
 * `prediction-grade-v1` by default. `created_at` is the write time, now by
 * default.
 */
export async function planPredictionGrade(
  database: AthleticDatabase,
  input: {
    prediction_id: string;
    result_id: string;
    actor: RecordActorT;
    calculation_version?: string;
    created_at?: string;
  },
): Promise<PredictionGradePlan> {
  return outputOf(database, "grade.plan", input);
}

/**
 * Writes a planned grade, and the link between the prediction and the result,
 * as one change.
 *
 * Make the plan with {@link planPredictionGrade} first.
 *
 * @returns The link record, the grade record, and the database revision after
 * the write.
 * @throws An error whose `code` is `ATH_STALE` when the prediction, the
 * result, or their link changed after planning.
 */
export async function gradePrediction(
  database: AthleticDatabase,
  plan: PredictionGradePlan,
): Promise<{ link: CurrentRecordT; grade: CurrentRecordT; database_revision: number }> {
  const written = await writeRecordChanges(database, {
    corrections: plan.link_correction === null ? [] : [plan.link_correction],
    records: plan.link_input === null ? [plan.grade_input] : [plan.link_input, plan.grade_input],
    expected_current_revisions: [
      { record_id: plan.prediction.record_id, revision: plan.prediction.current_revision },
      { record_id: plan.result.record_id, revision: plan.result.current_revision },
      ...(plan.existing_link === null
        ? []
        : [{ record_id: plan.existing_link.record_id, revision: plan.existing_link.current_revision }]),
    ],
  });
  const link =
    written.records.find((record) => record.record_type === "prediction_result_link") ??
    plan.existing_link;
  const grade = written.records.find((record) => record.record_type === "prediction_grade");
  if (link === undefined || link === null || grade === undefined) {
    throw new Error("prediction grade write did not return its link and grade");
  }
  return { link, grade, database_revision: written.database_revision };
}

/**
 * Gathers what the database knew about one benchmark at a cut-off time, for a
 * prediction to use.
 *
 * The evidence holds the benchmark definition, earlier results, device
 * measurements, athlete reports, sleep and workout sessions, and earlier
 * predictions. It uses each record's revision known at `as_of`. Measurements
 * from manual sources are left out. Athlete reports stay reports and never
 * count as measured evidence.
 *
 * This is evidence, not a prediction. It needs no network, and it only reads.
 *
 * @param input - `benchmark` is a benchmark definition record ID or benchmark
 * key. `as_of` is the cut-off, now by default. `window_days` is how many days
 * of measurements, reports, and sessions to read before the cut-off, 90 by
 * default. `limit` caps the records read, 100,000 by default.
 */
export async function buildEvidence(
  database: AthleticDatabase,
  input: { benchmark: string; as_of?: string; limit?: number; window_days?: number },
): Promise<PredictionEvidence> {
  return outputOf(database, "evidence.build", input);
}

/**
 * Looks up the exact record revision an evidence reference names.
 *
 * This function only reads.
 *
 * @returns The revision when it exists, the erasure marker when the record was
 * erased, or `missing`.
 */
export async function resolveEvidenceReference(
  database: AthleticDatabase,
  input: EvidenceReferenceT,
): Promise<EvidenceReferenceResolution> {
  return outputOf(database, "evidence.resolve_reference", { reference: input });
}

/**
 * Replays past benchmark results with one or more models, and measures how far
 * off each prediction was.
 *
 * The first result of each benchmark is skipped, because nothing earlier
 * exists to predict from. Each later result is replayed with the evidence the
 * database had one millisecond before that result was recorded or first known.
 * Each model request goes to your `complete` function. A failed request is
 * recorded in the report, and the backtest goes on.
 *
 * The backtest only reads, so athlete data never changes. Save the report with
 * {@link writeV1BacktestReport}. It matches `ath backtest`.
 *
 * @param input - `models` names the models to ask. `gateway` is passed on to
 * `complete` in each request. `complete` sends one request to a model and
 * returns its reply. `created_at` is the report time, now by default.
 */
export async function runV1Backtest(
  database: AthleticDatabase,
  input: {
    models: readonly string[];
    gateway: "vercel" | "openrouter";
    complete: (request: CompleteRequest) => Promise<CompleteResponse>;
    created_at?: string;
  },
): Promise<V1BacktestReport> {
  const result = await onDatabase(
    database,
    "backtest.run",
    defined({ models: input.models, gateway: input.gateway, created_at: input.created_at }),
    { callbacks: { complete: input.complete } },
  );
  return result.output;
}

/**
 * Writes a backtest report as a new JSON file beside the database file, and
 * returns the file's path.
 *
 * The file is named `backtest-<created_at>.json`, with colons and dots removed
 * from the time. Only its owner can read it. An existing file is never
 * replaced. This function needs no open handle.
 *
 * @param databasePath - The local database file path. A remote URL is refused.
 */
export async function writeV1BacktestReport(
  databasePath: string,
  report: V1BacktestReport,
): Promise<string> {
  return (await callAsync("backtest.write_report", { database_path: databasePath, report })).output;
}

// ---- Export and package import ------------------------------------------------

/** Turn a JavaScript value into plain JSON data as `JSON.stringify` would see it after 2.1.0's key walk. */
function plainJson(value: unknown): unknown {
  if (Array.isArray(value)) {
    return value.map(plainJson);
  }
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([key, child]) => [key, plainJson(child)]),
    );
  }
  return value;
}

/**
 * Turns a value into JSON text with sorted keys, two-space indentation, and a
 * final line break.
 *
 * The same value always gives the same bytes. This function needs no
 * database.
 *
 * @returns The JSON text as UTF-8 bytes.
 */
export function deterministicJson(value: unknown): Buffer {
  const plain = plainJson(value);
  const text = JSON.stringify(plain);
  if (text === undefined) {
    return Buffer.from(`${text}\n`, "utf8");
  }
  return Buffer.from(callSync("json.deterministic", { value: JSON.parse(text) as unknown }), "utf8");
}

/**
 * Writes a complete JSON package of the database into a new folder.
 *
 * The package holds `athlete.ath.json`, `export-manifest.json`, and files such
 * as measurement series and attachments. The folder must not exist yet. It is
 * built in a private staging folder and appears in one step when complete.
 *
 * It matches `ath export`, and it only reads the database.
 *
 * @param outputDirectory - The path of the new package folder.
 */
export async function exportRecords(
  database: AthleticDatabase,
  outputDirectory: string,
  options: ExportDatabaseOptions = {},
): Promise<ExportDatabaseResult> {
  return outputOf(
    database,
    "export.run",
    defined({ output_directory: outputDirectory, exported_at: options.exported_at }),
  );
}

/**
 * Reads and checks a package from its folder or its `athlete.ath.json` file.
 *
 * This function needs no database. Pass the result to
 * {@link previewPackageImport}. Later calls refuse the package if its files
 * change after this load.
 *
 * @param inputPath - The package folder, or its `athlete.ath.json` file.
 * @throws {@link PackageRepresentationError} when the package holds fields or
 * records this version cannot represent.
 */
export async function loadAthleticStandardPackage(inputPath: string): Promise<LoadedPackage> {
  const result = await callAsync("package.load", { input_path: inputPath });
  const document = result.output.package;
  const arrays = new Map<string, unknown[]>();
  for (const key of Object.keys(document)) {
    if (Array.isArray(document[key]) && (document[key] as unknown[]).length === 0) {
      arrays.set(key, document[key] as unknown[]);
    }
  }
  for (const item of result.items) {
    let list = arrays.get(item.key);
    if (list === undefined) {
      list = [];
      arrays.set(item.key, list);
      document[item.key] = list;
    }
    list.push(item.value);
  }
  const packageValue = document as unknown as LoadedPackage["package"];
  return {
    package: packageValue,
    series_files: result.output.series_files,
    all_records: packageValue.records,
    all_revisions: packageValue.record_revisions,
    all_deletions: packageValue.record_deletions,
    all_import_keys: packageValue.record_import_keys,
    sample_record_id_examples: result.output.sample_record_id_examples,
    source_path: result.output.source_path,
    source_fingerprint: result.output.source_fingerprint,
    source_directory: result.output.source_directory,
    attachment_files: new Map(result.output.attachment_files),
  };
}

/**
 * Reads one record from a loaded package, including the measurement samples
 * in its series files.
 *
 * This function needs no database.
 *
 * @returns The record, or `null` when the package does not hold it.
 * @throws An error whose `code` is `ATH_STALE` when it must read a series
 * file and the package changed after it was loaded.
 */
export async function readImportedPackageRecord(
  loaded: LoadedPackage,
  recordId: string,
): Promise<CurrentRecordT | null> {
  const main = loaded.all_records.find((record) => record.record_id === recordId);
  if (main !== undefined) {
    return main;
  }
  if (loaded.series_files.length === 0) {
    return null;
  }
  return (
    await callAsync("package.read_imported", {
      source_path: loaded.source_path,
      source_fingerprint: loaded.source_fingerprint,
      record_id: recordId,
    })
  ).output;
}

/**
 * Compares a loaded package with the database and reports what an import
 * would do, without writing anything.
 *
 * An empty database takes a restore: it adopts the package's database ID and
 * complete history. Otherwise, the package must come from the same database,
 * and the import merges it. A package from a different database is a conflict
 * that blocks the import.
 *
 * Pass the preview to {@link importRecords}. Save any conflicts with
 * {@link savePackageConflictSet}.
 *
 * @throws An error whose `code` is `ATH_STALE` when the package changed after
 * it was loaded.
 */
export async function previewPackageImport(
  database: AthleticDatabase,
  loaded: LoadedPackage,
): Promise<PackageImportPreview> {
  const preview = await outputOf(database, "package.preview", {
    source_path: loaded.source_path,
    source_fingerprint: loaded.source_fingerprint,
  });
  return { ...preview, loaded };
}

/**
 * Imports a previewed package into the database as one change.
 *
 * The package is loaded and compared with the database again first. Every
 * conflict needs exactly one resolution. It matches the package part of
 * `ath import`.
 *
 * @param resolutions - One choice per conflicting record, such as those from
 * {@link conflictResolutions}.
 * @returns The database revision after the import, and whether the import was
 * a restore into an empty database.
 * @throws An error whose `code` is `ATH_STALE` when the package or the
 * database changed after the preview.
 * @throws When a conflict has no resolution, or a resolution matches no
 * conflict.
 */
export async function importRecords(
  database: AthleticDatabase,
  preview: PackageImportPreview,
  resolutions: readonly PackageImportResolution[] = [],
): Promise<{ database_revision: number; restored: boolean }> {
  return outputOf(database, "package.import", {
    source_path: preview.loaded.source_path,
    source_fingerprint: preview.loaded.source_fingerprint,
    destination_database_id: preview.destination_database_id,
    destination_database_revision: preview.destination_database_revision,
    resolutions,
  });
}

/** The preview fields the conflict file compares, without the loaded records. */
function previewSummary(preview: PackageImportPreview): Record<string, unknown> {
  return {
    source_database_id: preview.source_database_id,
    source_database_revision: preview.source_database_revision,
    destination_database_id: preview.destination_database_id,
    destination_database_revision: preview.destination_database_revision,
    restore: preview.restore,
    conflicts: preview.conflicts,
    loaded: {
      source_path: preview.loaded.source_path,
      source_fingerprint: preview.loaded.source_fingerprint,
    },
  };
}

function conflictFileDatabase(database: AthleticDatabase): string {
  if (database.localPath === undefined) {
    throw new Error("temporary import conflicts require a local SQLite database");
  }
  return database.localPath;
}

/**
 * Returns the path of the conflict file beside the database,
 * `<database file>.import-conflicts.json`.
 *
 * @throws When the database is not a local file.
 */
export function packageConflictSetPath(database: AthleticDatabase): string {
  return callSync("conflicts.path", { database_path: conflictFileDatabase(database) });
}

/**
 * Saves a preview's conflicts to the conflict file beside the database, with
 * no choices yet.
 *
 * Saving the file does not change athlete data. When the preview has no
 * conflicts, or has one that names no record, it removes any old conflict
 * file and returns `null`.
 *
 * @returns The saved conflict set, or `null` when nothing was saved.
 * @throws When there is something to save and the database is not a local
 * file.
 */
export async function savePackageConflictSet(
  database: AthleticDatabase,
  preview: PackageImportPreview,
): Promise<PackageConflictSet | null> {
  if (database.localPath === undefined) {
    // 2.1.0 cleared nothing and returned null when there was nothing to
    // save, and refused only when it had a file to write.
    const savable =
      preview.conflicts.length > 0 && preview.conflicts.every((conflict) => conflict.record_id !== undefined);
    if (!savable) {
      return null;
    }
  }
  return (
    await callAsync("conflicts.save", {
      database_path: conflictFileDatabase(database),
      preview: previewSummary(preview),
    })
  ).output;
}

/**
 * Reads the saved conflict file beside the database.
 *
 * @throws When there is no conflict file, the file is not valid, or the
 * database is not a local file.
 */
export async function readPackageConflictSet(
  database: AthleticDatabase,
): Promise<PackageConflictSet> {
  return (await callAsync("conflicts.read", { database_path: conflictFileDatabase(database) })).output;
}

/**
 * Removes the conflict file beside the database, when one exists.
 *
 * It does nothing for a database that is not a local file.
 */
export async function clearPackageConflictSet(database: AthleticDatabase): Promise<void> {
  if (database.localPath === undefined) {
    return;
  }
  await callAsync("conflicts.clear", { database_path: database.localPath });
}

/**
 * Checks that a saved conflict set still matches the package, the preview,
 * and the database.
 *
 * Call it before you import with saved choices. This function only reads.
 *
 * @throws An error whose `code` is `ATH_STALE` when the package, the
 * conflicts, the database ID, or the database revision changed after the set
 * was saved.
 */
export async function assertPackageConflictSetCurrent(
  database: AthleticDatabase,
  state: PackageConflictSet,
  preview: PackageImportPreview,
): Promise<void> {
  await onDatabase(database, "conflicts.assert_current", {
    state,
    preview: previewSummary(preview),
  });
}

/**
 * Shows one conflict: its message, the local record, and the record in the
 * package.
 *
 * This function only reads.
 *
 * @throws When the record is not one of the preview's conflicts.
 */
export async function previewConflict(
  database: AthleticDatabase,
  preview: PackageImportPreview,
  recordId: string,
): Promise<{
  record_id: string;
  message: string;
  local: Awaited<ReturnType<typeof readRecord>>;
  imported: Awaited<ReturnType<typeof readImportedPackageRecord>>;
}> {
  const conflict = preview.conflicts.find((candidate) => candidate.record_id === recordId);
  if (conflict === undefined) {
    throw new Error(`record is not in the package conflict preview: ${recordId}`);
  }
  return {
    record_id: recordId,
    message: conflict.message,
    local: await readRecord(database, recordId),
    imported: await readImportedPackageRecord(preview.loaded, recordId),
  };
}

/**
 * Records one choice for a conflict in the conflict file, and returns the
 * updated set.
 *
 * The choice keeps the `local` record, takes the `imported` one, or saves
 * `corrected` data. Corrected data is checked as a valid record first. Athlete
 * data does not change until {@link importRecords}. It matches
 * `ath conflicts resolve`.
 *
 * @param state - The conflict set, from {@link readPackageConflictSet}.
 * @throws When the record is not in the conflict set, or the local record no
 * longer exists.
 */
export async function resolvePackageConflict(
  database: AthleticDatabase,
  state: PackageConflictSet,
  recordId: string,
  resolution: PackageImportResolution,
): Promise<PackageConflictSet> {
  return outputOf(database, "conflicts.resolve", { state, record_id: recordId, resolution });
}

/** Another name for {@link resolvePackageConflict}. */
export const resolveConflict: (
  database: AthleticDatabase,
  state: PackageConflictSet,
  recordId: string,
  resolution: PackageImportResolution,
) => Promise<PackageConflictSet> = resolvePackageConflict;

/**
 * Returns the choices recorded in a conflict set, in conflict order, ready for
 * {@link importRecords}.
 *
 * Conflicts without a choice are left out. This function needs no database.
 */
export function conflictResolutions(state: PackageConflictSet): PackageImportResolution[] {
  return callSync("conflicts.resolutions", { state });
}

// ---- Privacy erasure ------------------------------------------------------------

/**
 * Lists everything an erasure would remove: the record, every record that
 * depends on it, and their attachment files.
 *
 * This function only reads. Pass the preview to {@link eraseRecord}.
 *
 * @param expectedRevision - The record's current revision, as you reviewed it.
 * @throws An error whose `code` is `ATH_STALE` when the record is not at
 * `expectedRevision`.
 * @throws When the record does not exist or was already erased.
 */
export async function previewRecordErasure(
  database: AthleticDatabase,
  recordId: string,
  expectedRevision: number,
): Promise<ErasurePreview> {
  return outputOf(database, "erase.preview", {
    record_id: recordId,
    expected_revision: expectedRevision,
  });
}

/**
 * Permanently erases everything an erasure preview lists.
 *
 * It removes the records, all their revisions, and their attachment files.
 * Each erased record leaves only a marker with its ID, the time, and the
 * reason code. This cannot be undone from the database. It matches
 * `ath erase`.
 *
 * @returns The erased record IDs, the number of attachment files removed, and
 * the database revision after the erasure.
 * @throws An error whose `code` is `ATH_STALE` when the database changed after
 * the preview.
 */
export async function eraseRecord(
  database: AthleticDatabase,
  input: EraseRecordInput,
): Promise<{ erased_record_ids: string[]; erased_attachment_count: number; database_revision: number }> {
  return outputOf(
    database,
    "erase.apply",
    defined({ preview: input.preview, reason_code: input.reason_code, erased_at: input.erased_at }),
  );
}

// ---- Provider imports -------------------------------------------------------------

/** The export path, import time, and export fingerprint of a preview this client made. */
const providerPreviewSources = new WeakMap<
  ProviderImportPreview,
  { input_path: string; received_at: string; input_fingerprint: string }
>();

/**
 * Reads an Apple Health, WHOOP, or Oura export and reports what importing it
 * would do, without writing anything.
 *
 * Each record from the export is new, matches a stored record, changes a
 * stored record, or conflicts with one. The preview also counts the data it
 * skips, by reason. Pass the preview to {@link importProviderRecords}.
 *
 * @param inputPath - The path of the export, a file or a folder.
 * @param options - `received_at` is the import time stored on the records, now
 * by default.
 */
export async function previewProviderImport(
  database: AthleticDatabase,
  inputPath: string,
  options: { received_at?: string } = {},
): Promise<ProviderImportPreview> {
  const result = await onDatabase(
    database,
    "provider.preview",
    defined({ input_path: inputPath, received_at: options.received_at }),
  );
  const drafts: ProviderRecordDraft[] = [];
  const changes: ProviderImportChange[] = [];
  for (const planned of result.items) {
    const draft: ProviderRecordDraft = {
      record_id: planned.record_id,
      record_type: planned.record_type,
      data: planned.data,
      match_key_method: result.output.match_key_method,
      match_key: planned.match_key,
    };
    drafts.push(draft);
    changes.push({ draft, action: planned.action });
  }
  const {
    received_at: receivedAt,
    match_key_method: _method,
    input_fingerprint: inputFingerprint,
    ...summary
  } = result.output;
  const preview: ProviderImportPreview = {
    ...summary,
    plan: { drafts, received_at: receivedAt },
    changes,
  };
  providerPreviewSources.set(preview, {
    input_path: inputPath,
    received_at: receivedAt,
    input_fingerprint: inputFingerprint,
  });
  return preview;
}

/**
 * Imports a previewed provider export into the database as one change.
 *
 * The export is read and previewed again first, at the same import time. The
 * import is refused while the preview has conflicts. Pass the preview object
 * that {@link previewProviderImport} returned; a copy of it is refused.
 *
 * @returns The database revision after the import, and the counts of new,
 * changed, and matching records.
 * @throws An error whose `code` is `ATH_STALE` when the export or the database
 * changed after the preview.
 */
export async function importProviderRecords(
  database: AthleticDatabase,
  preview: ProviderImportPreview,
): Promise<{
  database_revision: number;
  new_record_count: number;
  changed_record_count: number;
  matching_record_count: number;
}> {
  const source = providerPreviewSources.get(preview);
  targetOf(database);
  if (source === undefined) {
    throw new Error("provider import preview was not made by previewProviderImport; preview it again");
  }
  return outputOf(database, "provider.import", {
    input_path: source.input_path,
    received_at: source.received_at,
    input_fingerprint: source.input_fingerprint,
    database_revision: preview.database_revision,
    new_record_count: preview.new_records.length,
    matching_record_count: preview.matching_records.length,
    changed_record_count: preview.changed_records.length,
    conflict_count: preview.conflicts.length,
  });
}
