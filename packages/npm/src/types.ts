/**
 * The public types of `athleticstandard/database`.
 *
 * The native `ath` executable fills these values. Nothing here checks or
 * computes anything. Types that functions use but the entry point does not
 * export by name are at the end of the file.
 */
import type { Buffer } from "node:buffer";
import type {
  ATHLETIC_STANDARD_VERSION,
  AthleticStandardPackageT,
  CurrentRecordT,
  EvidenceReferenceT,
  ExportManifestT,
  PointMeasurementType,
  ProviderReportingPeriodT,
  RecordActorT,
  RecordDeletionT,
  RecordErasureMarkerT,
  RecordImportKeyT,
  RecordRevisionT,
  RecordTypeT,
  SeriesQuantity,
} from "./schema.js";
import type { RecordExtensionsT } from "./extensions.js";
import type { NATIVE_CONSTANTS } from "./generated/protocol.js";

/** The options for {@link queryRecordsAsOf}. */
export interface AsOfQuery {
  /**
   * The cut-off, an exact UTC instant such as `2026-01-02T03:04:05.678Z`.
   * Each record appears as the database knew it at this time.
   */
  as_of: string;
  /** Read only records of this type. Do not combine it with `record_types`. */
  record_type?: RecordTypeT;
  /**
   * Read only records of these types. The list must not be empty. Do not
   * combine it with `record_type`.
   */
  record_types?: readonly RecordTypeT[];
  /** The most records to return: 10,000 by default, and 100,000 at most. */
  limit?: number;
}

/**
 * A handle on a local database file, from {@link openDatabase},
 * {@link createDatabase}, or {@link inspectDatabase}.
 *
 * The handle holds no open connection. Each call opens and checks the file
 * again. The functions of this module refuse a closed handle, and an object
 * they did not make.
 */
export interface AthleticDatabase {
  /** The database file as a `file:` URL. */
  readonly url: string;
  /** True when the handle names a local file. Handles this module makes are always local. */
  readonly isLocal: boolean;
  /** The absolute path of the database file. */
  readonly localPath?: string;
  /**
   * Closes the handle. Later calls with it throw.
   *
   * To also move recent changes into the main database file, call
   * {@link releaseLocalDatabase} instead.
   */
  close(): void;
}

/** One model's attempt at one past benchmark result in a backtest. */
export interface BacktestReplay {
  /** The model asked. */
  model: string;
  /** The record ID of the benchmark result replayed. */
  benchmark_result_id: string;
  /** The benchmark's key, from its definition. */
  benchmark_key: string;
  /** The replay cut-off. The model saw only what the database knew at this time. */
  as_of: string;
  /** The value the model predicted. Absent when the request failed. */
  predicted_value?: number;
  /** The result's actual value. */
  actual_value: number;
  /**
   * The size of the error as a percentage of the actual value, rounded to one
   * decimal place. Absent when the request failed.
   */
  absolute_error_percentage?: number;
  /** Why the request failed. Absent when it succeeded. */
  error?: string;
}

/**
 * A baseline of one point-measurement quantity from one source, in
 * {@link DatabaseStats}.
 *
 * The window is the 90 days that end at the source's latest measurement of
 * the quantity. Manual sources have no baseline, and sources are never
 * combined.
 */
export interface BaselineStats {
  /** The record ID of the source. */
  source_id: string;
  /** The point-measurement quantity, such as `hrv_rmssd`. */
  quantity: PointMeasurementType;
  /** The standard unit of the values. */
  unit: string;
  /** The mean of the values in the window, rounded to one decimal place. */
  mean: number;
  /** The sample standard deviation of the values, rounded to one decimal place. */
  standard_deviation: number;
  /** The number of values in the window. */
  observation_count: number;
  /** The time of the first value in the window. */
  from: string;
  /** The time of the last value in the window. */
  to: string;
  /** The length of the window in days. Always 90. */
  window_days: 90;
  /** How the baseline is worked out. Always `sample_mean_and_standard_deviation`. */
  method: "sample_mean_and_standard_deviation";
}

/** The options for {@link calculate}. */
export interface CalculateOptions {
  /** The calculation to run, one of {@link CALCULATION_OPERATIONS}. */
  operation: CalculationOperation;
  /** The measurement quantity, provider metric, or summary type to read, such as `hrv_rmssd`. */
  quantity: string;
  /** Which kind of record to read. Defaults to `measurement`. */
  record_kind?: CalculationRecordKind;
  /**
   * The provider reporting period type to group by, such as `oura_sleep_day`.
   * Required for `provider-period-summary`, and refused for every other
   * operation.
   */
  provider_period_type?: ProviderPeriodType;
  /**
   * Read only this source, by its record ID. Required for `compare-sources`.
   * Without it, every source that is not manual is read.
   */
  source_id?: string;
  /**
   * The second source, by its record ID. Required for `compare-sources`. For
   * `correlation`, it is the source of `other_quantity`.
   */
  compare_source_id?: string;
  /** The second quantity. Required for `correlation`. */
  other_quantity?: string;
  /** The record ID of the workout session to read. Required for `workout-drift`. */
  workout_session_id?: string;
  /**
   * The start of the window: a calendar day, `YYYY-MM-DD`, from its first
   * moment, or an exact UTC instant. Absent means no start.
   */
  from?: string;
  /**
   * The end of the window: a calendar day, read to its last moment, or an
   * exact UTC instant. Absent means no end.
   */
  to?: string;
  /**
   * The IANA time zone name for calendar days, such as `Europe/London`.
   * Defaults to the athlete profile's time zone. A calendar day with neither
   * is refused.
   */
  time_zone?: string;
  /** The calendar grouping for `summary` and `baseline`. Defaults to `none`. */
  group?: CalculationGroup;
}

/**
 * The calendar grouping of a `summary` or `baseline` calculation: one result
 * for the whole window, or one per day, week, or month. Weeks start on Monday.
 */
export type CalculationGroup = "none" | "day" | "week" | "month";

/**
 * The name of a range calculation, one of {@link CALCULATION_OPERATIONS}.
 *
 * - `summary`: count, minimum, maximum, mean, sum, and standard deviation for
 *   each source.
 * - `baseline`: mean and standard deviation for each source.
 * - `trend`: the least-squares slope per day for each source.
 * - `coverage`: the calendar days with and without a reading, for each source.
 * - `compare-sources`: two sources' summaries and the difference between their
 *   means.
 * - `correlation`: the Pearson correlation of two quantities' same-day means.
 * - `workout-drift`: the change in mean from the first half of one workout to
 *   the second half.
 * - `provider-period-summary`: a summary for each exact provider reporting
 *   period, such as an Oura sleep day.
 */
export type CalculationOperation = (typeof NATIVE_CONSTANTS.CALCULATION_OPERATIONS)[number];

/**
 * The kind of record a calculation reads, one of
 * {@link CALCULATION_RECORD_KINDS}.
 *
 * - `measurement`: point measurements and measurement samples.
 * - `provider-score`: a provider's composite scores, such as a recovery or
 *   readiness score.
 * - `provider-summary`: a provider's reported totals or durations, such as
 *   active energy.
 * - `session-summary`: summaries a sleep or workout session reported. Only
 *   `provider-period-summary` reads them.
 */
export type CalculationRecordKind = (typeof NATIVE_CONSTANTS.CALCULATION_RECORD_KINDS)[number];

/** The result of {@link calculate}, with a record of what it read. */
export interface CalculationResult {
  /**
   * The version of the calculation rules that made the result. This package
   * writes `ath-runtime-v2`, which adds result fields to `ath-runtime-v1` (D244).
   */
  calculation_version: "ath-runtime-v1" | "ath-runtime-v2";
  /** The calculation that ran. */
  operation: CalculationOperation;
  /** The kind of record read. */
  record_kind: CalculationRecordKind;
  /**
   * The provider reporting period type that `provider-period-summary` grouped
   * by. Absent for every other operation.
   */
  provider_period_type?: ProviderPeriodType;
  /** The method in words, such as `count, minimum, maximum, mean, and sum per source`. */
  method: string;
  /** The measurement quantity, provider metric, or summary type read. */
  quantity: string;
  /** The standard unit of the values read, such as `ms` or `bpm`. */
  unit: string;
  /** The window read, and the time zone used for calendar days. */
  range: {
    /** The start of the window, included. Absent when the window has no start. */
    from?: string;
    /** The end of the window, included. Absent when the window has no end. */
    to?: string;
    /** The IANA time zone name used for calendar days. Absent when none was used. */
    time_zone?: string;
  };
  /** The record IDs of the sources the inputs came from, sorted. */
  sources: string[];
  /** How many records the calculation used, and which revisions. */
  input: {
    /** The number of records used. */
    record_count: number;
    /** The exact record revisions used, in input order, at most 1,000. */
    record_references: Array<{ record_id: string; revision: number }>;
    /**
     * True when `record_references` stops at its 1,000 limit. The arithmetic
     * still uses every input.
     */
    references_truncated: boolean;
  };
  /** What the calculation left out, in words, such as `manual sources excluded`. */
  exclusions: string[];
  /** The operation's own result. Its shape depends on `operation`. */
  result: unknown;
}

/** The result of {@link executeConfirmedDatabaseMigration}. */
export interface ConfirmedMigrationResult {
  /** The path of the checked backup, or `null` when no migration was needed. */
  backup_path: string | null;
  /** True when the migration ran. */
  migrated: boolean;
  /** The migration plan that was carried out. */
  preview: MigrationPreview;
}

/** The result of {@link executeConfirmedProviderEncodingRepair}. */
export interface ConfirmedProviderRepairResult {
  /**
   * The path of the checked backup. It is empty text when nothing needed
   * repair, so no backup was made.
   */
  backup_path: string;
  /** The number of records whose rows differed only in encoding, and were rebuilt. */
  repaired_record_count: number;
  /**
   * The number of records whose rows disagreed in meaning, and were rebuilt
   * from the current revision.
   */
  revision_align_record_count: number;
  /** The database revision after the repair. */
  database_revision: number;
}

/**
 * New data for an existing record, for {@link correctRecord} or
 * {@link writeRecordChanges}.
 */
export interface CorrectRecordInput {
  /** The ID of the record to correct. */
  record_id: string;
  /**
   * The record's current revision, as you last read it. The correction is
   * refused when the record is at a different revision.
   */
  expected_revision: number;
  /** The complete new `data` of the record. It replaces the old data as a whole. */
  data: unknown;
  /**
   * New extension values. Leave this out to keep the record's current ones.
   * {@link writeRecordChanges} always keeps them.
   */
  extensions?: RecordExtensionsT;
  /** Who made the correction: the athlete, an agent, a tool, or a coach. */
  changed_by: RecordActorT;
  /**
   * When the database learned the new state, a UTC instant. Defaults to now.
   * It cannot be earlier than the revision before it.
   */
  became_known_at?: string;
  /** How the new state arrived. Defaults to `local_write`. */
  became_known_at_basis?: "local_write" | "provider_import" | "package_merge";
}

/** One problem {@link checkDatabase} found. */
export interface DatabaseCheckIssue {
  /** `error` makes the database not valid. `warning` does not. */
  severity: "error" | "warning";
  /** The name of the check that found the problem. */
  check: string;
  /** What is wrong, in words. */
  message: string;
  /** The record the problem concerns, when it concerns one record. */
  record_id?: string;
}

/** The result of {@link checkDatabase}. */
export interface DatabaseCheckResult {
  /** The database metadata, or `null` when it cannot be read. */
  metadata: DatabaseMetadata | null;
  /** True when no issue has severity `error`. */
  valid: boolean;
  /** The number of records, deleted records included. */
  record_count: number;
  /** The problems found: at most 1,000, then a final warning that counts the rest. */
  issues: DatabaseCheckIssue[];
}

/** The metadata stored inside every database file. */
export interface DatabaseMetadata {
  /** Always `ATH1`. It marks the file as an Athletic Standard database. */
  application_marker: typeof NATIVE_CONSTANTS.SQLITE_APPLICATION_MARKER;
  /** The SQL schema version of the file. Compare it with {@link SQL_SCHEMA_VERSION}. */
  sql_schema_version: number;
  /** The record format version that the file's SQL schema matches, such as `3.2.0`. */
  athleticstandard_version: string;
  /** The database ID, a lowercase UUIDv7. A restore from a package keeps the package's ID. */
  database_id: string;
  /** When the database was created, a UTC instant. */
  created_at: string;
}

/** What a database holds, from {@link databaseStats}. */
export interface DatabaseStats {
  /** The record format version of the database. */
  athleticstandard_version: string;
  /** The database ID. */
  database_id: string;
  /** The database revision, a number that rises by one with each change. */
  database_revision: number;
  /** The athlete profile's data, or `null` when there is no profile. */
  athlete: Record<string, unknown> | null;
  /** Counts of the records that are not deleted. */
  current_records: {
    /** The number of records that are not deleted. */
    total: number;
    /** The number of those records of each record type. */
    by_type: Record<string, number>;
  };
  /** Each source, with how many measured records name it and when they happened. */
  sources: SourceStats[];
  /** A 90-day baseline for each source and point-measurement quantity. */
  baselines: BaselineStats[];
  /** The coverage of each measurement-sample series, by source and quantity. */
  series: SeriesCoverageStats[];
  /** Benchmark counts. */
  benchmarks: {
    /** The number of benchmark definitions. */
    defined: number;
    /** The number of benchmark results. */
    results: number;
  };
  /** Prediction counts. */
  predictions: {
    /** The number of predictions. */
    total: number;
    /** The number of `prediction_grade` records. */
    graded: number;
    /** The number of predictions by each author, most first. */
    by_author: Array<{
      /** The author: an agent and the model it ran, a tool, or `athlete`. */
      author: string;
      /** The number of predictions by this author. */
      predictions: number;
    }>;
  };
}

/** The record to delete with {@link deleteRecord}. */
export interface DeleteRecordInput {
  /** The ID of the record to delete. */
  record_id: string;
  /**
   * The record's current revision, as you last read it. The deletion is
   * refused when the record is at a different revision.
   */
  expected_revision: number;
  /** Who deleted the record. A coach cannot delete a record. */
  deleted_by: RecordActorT;
  /** When the record was deleted, a UTC instant. Defaults to now. */
  deleted_at?: string;
}

/** The input of {@link eraseRecord}. */
export interface EraseRecordInput {
  /** The preview from {@link previewRecordErasure}, unchanged. */
  preview: ErasurePreview;
  /** Why the records are erased. The marker each erased record leaves keeps this code. */
  reason_code: "athlete_request" | "legal_requirement" | "recorded_in_error" | "other";
  /** When the erasure happened, a UTC instant. Defaults to now. */
  erased_at?: string;
}

/** One attachment file an erasure removes. */
export interface ErasureAttachment {
  /** The ID of the attachment record that names the file. */
  record_id: string;
  /** The file's path, in the `attachments` folder beside the database. */
  path: string;
  /** True when the file exists now. */
  present: boolean;
}

/**
 * What an erasure would remove, from {@link previewRecordErasure}.
 *
 * Pass it unchanged to {@link eraseRecord}.
 */
export interface ErasurePreview {
  /** The ID of the record you asked to erase. */
  root_record_id: string;
  /** The revision of that record the preview was built for. */
  root_expected_revision: number;
  /**
   * The database revision the preview was built at. The erasure is refused
   * when the database changed after it.
   */
  database_revision: number;
  /** Every record the erasure removes: the record you named, and each record that depends on it. */
  records: ErasureRecord[];
  /** Every attachment file the erasure removes. */
  attachments: ErasureAttachment[];
}

/** One record an erasure removes. */
export interface ErasureRecord {
  /** The record's ID. */
  record_id: string;
  /** The record's type. */
  record_type: CurrentRecordT["record_type"];
  /** The record's revision when the preview was built. */
  current_revision: number;
}

/**
 * The result of {@link resolveEvidenceReference}. `status` says which case
 * applies.
 */
export type EvidenceReferenceResolution =
  | {
      /** The revision exists. */
      status: "available";
      /** The reference you asked about. */
      reference: EvidenceReferenceT;
      /** The exact record revision the reference names. */
      revision: RecordRevisionT;
    }
  | {
      /** The record was erased. */
      status: "erased";
      /** The reference you asked about. */
      reference: EvidenceReferenceT;
      /** The marker the erasure left: the record ID, the time, and the reason code. */
      erasure_marker: RecordErasureMarkerT;
    }
  | {
      /** No such record revision exists, and no erasure marker explains why. */
      status: "missing";
      /** The reference you asked about. */
      reference: EvidenceReferenceT;
    };

/**
 * A record that must still be at a given revision when a write saves.
 *
 * Otherwise the write is refused, and nothing is saved.
 */
export interface ExpectedCurrentRevision {
  /** The record's ID. */
  record_id: string;
  /** The revision the record must be at. The record must also not be deleted. */
  revision: number;
}

/** The options for {@link exportRecords}. */
export interface ExportDatabaseOptions {
  /**
   * An exact UTC time to write in the package manifest. Without it, the
   * manifest has no time, so two exports of one database revision are
   * identical, byte for byte.
   */
  exported_at?: string;
}

/** The result of {@link exportRecords}. */
export interface ExportDatabaseResult {
  /** The absolute path of the new package folder. */
  directory: string;
  /** The database ID. */
  database_id: string;
  /** The database revision the package holds. */
  database_revision: number;
  /** The package manifest, as written to `export-manifest.json`. */
  manifest: ExportManifestT;
}

/** The options for {@link listRecords}. */
export interface ListRecordOptions {
  /** List only records of this type. */
  record_type?: RecordTypeT;
  /** Include deleted records. False by default. */
  include_deleted?: boolean;
  /** The most records to return: 100 by default, from 1 to 10,000. */
  limit?: number;
}

/** A package read and checked by {@link loadAthleticStandardPackage}. */
export interface LoadedPackage {
  /** The checked contents of `athlete.ath.json`, the package's main file. */
  package: AthleticStandardPackageT;
  /** Each measurement-series file: its entry in the main file, and its path on disk. */
  series_files: Array<{
    /** The file's entry in the main file. */
    reference: AthleticStandardPackageT["measurement_series_files"][number];
    /** The file's path on disk. */
    path: string;
  }>;
  /**
   * The records in `athlete.ath.json`. Measurement samples stay in the series
   * files and are not listed here.
   */
  all_records: CurrentRecordT[];
  /** The record revisions in `athlete.ath.json`, without those of measurement samples. */
  all_revisions: RecordRevisionT[];
  /** The record deletions in `athlete.ath.json`, without those of measurement samples. */
  all_deletions: RecordDeletionT[];
  /** The provider import keys in `athlete.ath.json`, without those of measurement samples. */
  all_import_keys: RecordImportKeyT[];
  /** The first measurement-sample record IDs, at most 1,000. */
  sample_record_id_examples: string[];
  /** The absolute path that was loaded. */
  source_path: string;
  /**
   * A SHA-256 hash over every package file's name, size, and hash. Later calls
   * compare it, to refuse a package that changed.
   */
  source_fingerprint: string;
  /** The package folder. */
  source_directory: string;
  /** Each attachment record ID, mapped to the path of its file in the package. */
  attachment_files: Map<string, string>;
}

/** The records a log entry would write, from {@link planLogEntry}. */
export interface LogPlan {
  /** The records to create. */
  inputs: WriteRecordInput[];
  /** Records the plan depends on, at the revisions the plan saw. */
  expected_current_revisions: ExpectedCurrentRevision[];
  /** How the entry was understood, such as `athlete note`. */
  interpretation: string;
}

/**
 * The options for {@link queryMeasurements}.
 *
 * `from` and `to` filter on each measurement's `recorded_at` time.
 */
export interface MeasurementQuery extends TimeRange {
  /** Read only this point-measurement quantity, such as `hrv_rmssd`. */
  quantity?: PointMeasurementType;
  /** Read only this source, by its record ID. */
  source_id?: string;
  /**
   * Include measurements from manual sources. False by default, so a value
   * typed by hand never joins device data.
   */
  include_manual?: boolean;
  /** The most records to return: 10,000 by default, and 100,000 at most. */
  limit?: number;
}

/** A migration plan, shown before anything changes. */
export interface MigrationPreview {
  /** True when the database's SQL schema version is older than this package's. */
  migration_needed: boolean;
  /** The database's SQL schema version now. */
  source_sql_schema_version: number;
  /** The SQL schema version after the migration, {@link SQL_SCHEMA_VERSION}. */
  target_sql_schema_version: number;
  /** The database ID. */
  database_id: string;
  /** Each step the migration applies, in order. */
  planned_steps: MigrationStepPreview[];
  /**
   * Where the checked backup will be made. It is `null` when no migration can
   * run, or when no path was planned.
   */
  planned_backup_path: string | null;
  /**
   * What the migration means for the database, and for older programs that
   * read it with SQL, in words.
   */
  compatibility_effect: string;
}

/** One step of a migration plan. */
export interface MigrationStepPreview {
  /** The SQL schema version this step reaches. */
  target_sql_schema_version: number;
  /** The name of the SQL file the step runs. */
  migration_file: string;
  /** What the step changes, in words. */
  description: string;
}

/** The options for {@link openDatabase}. */
export interface OpenDatabaseOptions {
  /**
   * Called once for each security warning, such as a database file or folder
   * that other local users can read. Defaults to `console.warn`.
   */
  onSecurityWarning?: (message: string) => void;
  /**
   * Open a database that still needs a SQL schema migration. When this is not
   * true, the open throws {@link MigrationRequiredError} instead. Later calls on
   * the handle also accept the older schema.
   */
  allowOutdatedSchema?: boolean;
  /**
   * Leave the file's journal mode as it is, instead of switching it to
   * write-ahead log (WAL) mode. Use it before a migration preview or a backup.
   */
  deferWal?: boolean;
}

/**
 * The conflicts of a package import, saved in the conflict file beside the
 * database, with the choices made so far.
 */
export type PackageConflictSet = {
  /** The version of this file's layout. Always `1`. */
  conflict_set_version: 1;
  /** The path of the package the conflicts came from. */
  source_path: string;
  /** The package's fingerprint at the preview. */
  source_fingerprint: string;
  /** The package's database ID. */
  source_database_id: string;
  /** The package's database revision. */
  source_database_revision: number;
  /** The ID of the database the package is imported into. */
  destination_database_id: string;
  /** That database's revision at the preview. Saved choices go stale when it changes. */
  destination_database_revision: number;
  /** One entry per conflicting record. */
  conflicts: {
    /** The ID of the conflicting record. */
    record_id: string;
    /** Why the record conflicts, in words. */
    message: string;
    /**
     * The choice made: keep the `local` record, take the `imported` one, or
     * save `corrected` data. Absent until a choice is made.
     */
    resolution?: { choice: "local" } | { choice: "imported" } | { choice: "corrected"; data: unknown } | undefined;
  }[];
};

/** One conflict in a package import preview. */
export interface PackageImportConflict {
  /**
   * The ID of the conflicting record. It is absent for a conflict about the
   * whole package, such as a package from a different database. That kind
   * cannot be resolved.
   */
  record_id?: string;
  /** Why the import conflicts, in words. */
  message: string;
}

/** What a package import would do, from {@link previewPackageImport}. */
export interface PackageImportPreview {
  /** The package's database ID. */
  source_database_id: string;
  /** The package's database revision. */
  source_database_revision: number;
  /** The ID of the database the package is imported into. */
  destination_database_id: string;
  /**
   * That database's revision at the preview. The import is refused when it
   * changed after the preview.
   */
  destination_database_revision: number;
  /**
   * True when the database is empty, so the import is a restore. A restore
   * adopts the package's database ID, record IDs, and complete history.
   */
  restore: boolean;
  /** The IDs of records new to the database, at most 1,000. */
  new_records: string[];
  /** The number of records new to the database. */
  new_record_count: number;
  /** The IDs of records the database already holds as the package has them, at most 1,000. */
  matching_records: string[];
  /** The number of records the database already holds as the package has them. */
  matching_record_count: number;
  /** The IDs of records the package brings later revisions for, at most 1,000. */
  changed_records: string[];
  /** The number of records the package brings later revisions for. */
  changed_record_count: number;
  /** True when a list of record IDs stops at its 1,000 limit. The counts are always complete. */
  record_lists_truncated: boolean;
  /**
   * Differences that need a choice. Each conflict needs a resolution before
   * {@link importRecords} runs.
   */
  conflicts: PackageImportConflict[];
  /** Records this version cannot represent. The package cannot be imported while this list has entries. */
  unrepresentable_records: string[];
  /** Fields this version does not know. The package cannot be imported while this list has entries. */
  unknown_fields: string[];
  /** The loaded package this preview describes. */
  loaded: LoadedPackage;
}

/** One choice for one conflicting record, for {@link importRecords}. */
export interface PackageImportResolution {
  /** The ID of the conflicting record. */
  record_id: string;
  /**
   * `local` keeps the local record. `imported` saves the package's value as a
   * new local revision. `corrected` saves `data` as a new local revision.
   */
  choice: "local" | "imported" | "corrected";
  /** The complete new data, for the `corrected` choice. */
  data?: unknown;
}

/**
 * What the database knew about one benchmark at a cut-off time, from
 * {@link buildEvidence}.
 */
export interface PredictionEvidence {
  /** Always `prediction_evidence`. */
  purpose: "prediction_evidence";
  /** Always false. This is evidence, not a prediction. */
  is_prediction: false;
  /** The cut-off time, a UTC instant. */
  as_of: string;
  /** The benchmark definition. */
  benchmark: Extract<CurrentRecordT, { record_type: "benchmark_definition" }>;
  /** Results of this benchmark from before the cut-off. */
  prior_results: Extract<CurrentRecordT, { record_type: "benchmark_result" }>[];
  /** Point measurements in the window. Measurements from manual sources are left out. */
  device_measurements: Extract<
    CurrentRecordT,
    { record_type: "point_measurement" }
  >[];
  /** Athlete reports in the window. They are what the athlete said, never measured evidence. */
  athlete_reports: Extract<CurrentRecordT, { record_type: "athlete_report" }>[];
  /** Sleep sessions in the window. */
  sleep_sessions: Extract<CurrentRecordT, { record_type: "sleep_session" }>[];
  /** Workout sessions in the window. */
  workout_sessions: Extract<
    CurrentRecordT,
    { record_type: "workout_session" }
  >[];
  /** Predictions for this benchmark from before the cut-off. */
  prior_predictions: Extract<CurrentRecordT, { record_type: "prediction" }>[];
  /** Missing evidence, in words, such as `No earlier result exists for this benchmark.` */
  gaps: string[];
}

/**
 * A checked grade from {@link planPredictionGrade}, ready for
 * {@link gradePrediction}.
 */
export interface PredictionGradePlan {
  /** The prediction, at its current revision. */
  prediction: Extract<CurrentRecordT, { record_type: "prediction" }>;
  /** The benchmark result, at its current revision. */
  result: Extract<CurrentRecordT, { record_type: "benchmark_result" }>;
  /** The link already saved between this prediction and this result, or `null`. */
  existing_link: Extract<
    CurrentRecordT,
    { record_type: "prediction_result_link" }
  > | null;
  /** A new link to create, or `null` when a link already exists. */
  link_input: WriteRecordInput | null;
  /**
   * A correction to the existing link, when the result was corrected after it
   * was linked. Otherwise `null`.
   */
  link_correction: CorrectRecordInput | null;
  /** The grade record to create. */
  grade_input: WriteRecordInput;
}

/** An attachment file read and checked by {@link prepareAttachments}, not yet saved. */
export interface PreparedAttachment {
  /** The `attachment` record to create. */
  input: WriteRecordInput;
  /** The file's contents. */
  bytes: Buffer;
  /** Where the file will be stored, in the `attachments` folder beside the database. */
  final_path: string;
}

/** The result of {@link repairProviderEncoding}. */
export interface ProviderEncodingRepairResult {
  /** The number of records whose rows were rebuilt. */
  repaired_record_count: number;
  /** The database revision after the repair. */
  database_revision: number;
}

/** One conflict in a provider import preview. */
export interface ProviderImportConflict {
  /** The key that identifies the provider item. A later import of the same item matches on it. */
  match_key: string;
  /** The ID of the stored record the item conflicts with, when there is one. */
  record_id?: string;
  /** Why the item conflicts, in words. */
  message: string;
}

/** What a provider import would do, from {@link previewProviderImport}. */
export interface ProviderImportPreview {
  /** The provider export format: `apple`, `whoop`, or `oura`. */
  provider: ProviderExportFormat;
  /** A short name for the export, such as `WHOOP export`. */
  label: string;
  /**
   * The database revision the preview was read at. The import is refused when
   * the database changed after it.
   */
  database_revision: number;
  /** The records the import would create. */
  new_records: Array<{ record_id: string; record_type: RecordTypeT }>;
  /** The stored records that already hold the same data. */
  matching_records: Array<{ record_id: string; record_type: RecordTypeT }>;
  /** The stored records the import would correct, each with its current revision. */
  changed_records: Array<{
    record_id: string;
    record_type: RecordTypeT;
    current_revision: number;
  }>;
  /** The items that conflict with stored records. The import is refused while any remain. */
  conflicts: ProviderImportConflict[];
  /** The data the import leaves out, by reason, with a count and an example of each. */
  skipped: Record<string, { count: number; example?: string }>;
  /** The records the import would write. */
  plan: ProviderImportPlan;
  /** What the preview decided for each planned record. */
  changes: ProviderImportChange[];
}

/**
 * A provider reporting period type, such as `oura_sleep_day`. A calculation
 * never turns a provider period into a calendar day.
 */
export type ProviderPeriodType = ProviderReportingPeriodT["period_type"];

/** One link into or out of a record, from {@link readRecordLinks}. */
export interface RecordLink {
  /** `outgoing` when this record names the other record. `incoming` when the other record names this one. */
  direction: "outgoing" | "incoming";
  /** What the link means, such as `source`. */
  relation: string;
  /** The other record's ID. */
  record_id: string;
  /** The exact revision the link names, when it names one. */
  revision?: number;
}

/** The coverage of one measurement-sample series, in {@link DatabaseStats}. */
export interface SeriesCoverageStats {
  /** The record ID of the source. */
  source_id: string;
  /** The sample quantity, such as `heart_rate`. */
  quantity: string;
  /** The standard unit of the samples. */
  unit: string;
  /** The number of samples that are not deleted. */
  sample_count: number;
  /** The time of the first sample. */
  from: string;
  /** The time of the last sample. */
  to: string;
}

/** One calendar day of one source, in a series view. */
export interface SeriesDay {
  /** The calendar day, `YYYY-MM-DD`, in the view's time zone. */
  date: string;
  /** The record ID of the source. */
  source_id: string;
  /** The number of samples on this day. */
  sample_count: number;
  /** The lowest sample value. */
  minimum: number;
  /** The highest sample value. */
  maximum: number;
  /** The mean sample value, rounded to one decimal place. */
  mean: number;
  /** The time of the day's first sample. */
  first_at: string;
  /** The time of the day's last sample. */
  last_at: string;
}

/**
 * The options for {@link querySeries}.
 *
 * `from` and `to` filter on each sample's `recorded_at` time.
 */
export interface SeriesQuery extends TimeRange {
  /** The sample quantity to read, such as `heart_rate`. */
  quantity: SeriesQuantity;
  /** Read only this source, by its record ID. */
  source_id?: string;
  /** Include samples from manual sources. False by default. */
  include_manual?: boolean;
  /** The most samples to return: 10,000 by default, and 100,000 at most. */
  limit?: number;
  /** `ascending`, the oldest first, by default. `descending` returns the newest first. */
  order?: "ascending" | "descending";
}

/** A sample series read by {@link readSeriesView}. */
export interface SeriesView {
  /** The sample quantity. */
  quantity: SeriesQuantity;
  /** The standard unit of the samples. */
  unit: string;
  /** The time zone used for calendar days. */
  time_zone?: string;
  /** The start of the window, as a UTC instant. Absent when the window has no start. */
  from?: string;
  /** The end of the window, as a UTC instant. Absent when the window has no end. */
  to?: string;
  /** The source read, when the options named one. */
  source_id?: string;
  /** True when the read stopped at the limit, so later samples are missing. */
  truncated: boolean;
  /** The samples, when `raw` was true. */
  samples?: CurrentRecordT[];
  /** One row per calendar day and source, when `raw` was not true. */
  days?: SeriesDay[];
}

/** The options for {@link readSeriesView} and {@link resolveCalendarRange}. */
export interface SeriesViewOptions {
  /** The first calendar day, `YYYY-MM-DD`, or the first UTC instant. Absent for no lower bound. */
  from?: string;
  /**
   * The last calendar day, or the last UTC instant. A day counts to its end.
   * Absent for no upper bound.
   */
  to?: string;
  /** Read only this source, by its record ID. */
  source_id?: string;
  /**
   * The time zone for calendar days: an IANA name such as `America/Chicago`,
   * or a fixed UTC offset such as `+05:30`. Defaults to the athlete profile's
   * time zone.
   */
  time_zone?: string;
  /** Return the samples instead of day rows. */
  raw?: boolean;
  /** The most samples to read: 10,000 by default. */
  limit?: number;
}

/**
 * The options for {@link querySessions}.
 *
 * `from` and `to` filter on each session's `start_at` time.
 */
export interface SessionQuery extends TimeRange {
  /** Read only `sleep_session` or only `workout_session` records. Both by default. */
  session_type?: "sleep_session" | "workout_session";
  /** Read only this source, by its record ID. */
  source_id?: string;
  /** Include sessions from manual sources. False by default. */
  include_manual?: boolean;
  /** The most sessions to return in total: 10,000 by default, and 100,000 at most. */
  limit?: number;
}

/**
 * One source in {@link DatabaseStats}: where measured data came from, and how
 * much of it there is.
 */
export interface SourceStats {
  /** The source record's ID. */
  record_id: string;
  /** The kind of route the data came by. */
  source_type: string;
  /** The device, app, or service that wrote the data, such as `Apple Watch`. */
  data_writer: string;
  /** The path the data took into the record, such as `manual_entry`. */
  data_route: string;
  /** The company whose app, export, or service delivered the data, or `null`. */
  vendor: string | null;
  /** The sensor that measured the data, or `null`. */
  sensor_type: string | null;
  /** The number of measured records, not deleted, that name this source. */
  current_record_count: number;
  /** The event time of the earliest of those records, or `null` when there are none. */
  first_recorded_at: string | null;
  /** The event time of the latest of those records, or `null` when there are none. */
  last_recorded_at: string | null;
}

/**
 * One record in a structured log entry.
 *
 * {@link planLogEntry} reads JSON text as one of these, or as an array of
 * them. A field not listed here is refused.
 */
export interface StructuredLogInput {
  /**
   * The record type. `prediction_result_link` and `prediction_grade` are
   * refused; use {@link planPredictionGrade} for those.
   */
  record_type: string;
  /** The record's data. */
  data: unknown;
  /** The record ID. A new UUIDv7 by default. */
  record_id?: string;
  /** When the record was created, a UTC instant. Defaults to the entry's time. */
  created_at?: string;
  /** Must be `1` when given. */
  current_revision?: number;
  /** Must be `false` when given. */
  is_deleted?: boolean;
  /** The record's extension values. */
  extensions?: RecordExtensionsT;
}

/**
 * A time window. Both ends are exact UTC instants, such as
 * `2026-01-02T03:04:05.678Z`, and both ends are included.
 */
export interface TimeRange {
  /** The first instant. Absent for no lower bound. */
  from?: string;
  /** The last instant. Absent for no upper bound. */
  to?: string;
}

/** The report of {@link runV1Backtest}. */
export interface V1BacktestReport {
  /** The record format version that made the report. */
  athleticstandard_version: typeof ATHLETIC_STANDARD_VERSION;
  /** When the report was made, a UTC instant. */
  created_at: string;
  /** The models asked. */
  models: string[];
  /** The number of results replayed: every benchmark result except the first of each benchmark. */
  replayable_result_count: number;
  /** The number of first results skipped, one for each benchmark that has results. */
  skipped_first_result_count: number;
  /** Each model's attempt at each result. */
  replays: BacktestReplay[];
  /** One summary for each model. */
  summary: Array<{
    /** The model. */
    model: string;
    /** The number of replays that returned a prediction. */
    completed: number;
    /** The number of replays that failed. */
    failed: number;
    /**
     * The median error percentage of the completed replays, rounded to one
     * decimal place. It is `null` when no replay completed.
     */
    median_absolute_error_percentage: number | null;
  }>;
}

/**
 * The changes for {@link writeRecordChanges}. Give at least one correction or
 * one new record.
 */
export interface WriteRecordChangesInput extends WriteRecordsOptions {
  /** Corrections to existing records. Each keeps the record's extension values. */
  corrections?: readonly CorrectRecordInput[];
  /** New records to create. Their `extensions` are not saved. */
  records?: readonly WriteRecordInput[];
}

/** One new record for {@link writeRecords}. */
export interface WriteRecordInput {
  /** The record type. It sets the shape of `data`. */
  record_type: RecordTypeT;
  /**
   * The record's data. A measured record must name its source in `source_id`.
   * An athlete report cannot name a source.
   */
  data: unknown;
  /** Who wrote the record: the athlete, an agent, a tool, or a coach. */
  changed_by: RecordActorT;
  /** The record's extension values. */
  extensions?: RecordExtensionsT;
  /** The record ID, a lowercase UUIDv7. A new one is made by default. */
  record_id?: string;
  /** When the record was created, a UTC instant. Defaults to now. */
  created_at?: string;
  /** When the database learned the record, a UTC instant. Defaults to `created_at`. */
  became_known_at?: string;
  /** How the record arrived. Defaults to `local_write`. */
  became_known_at_basis?: "local_write" | "provider_import";
}

/** The options for {@link writeRecords}. */
export interface WriteRecordsOptions {
  /** Records that must still be at these revisions when the write saves. Otherwise nothing is saved. */
  expected_current_revisions?: readonly ExpectedCurrentRevision[];
}

/** The provider export formats {@link previewProviderImport} reads: Apple Health, WHOOP, and Oura. */
export type ProviderExportFormat = "apple" | "whoop" | "oura";

/** One record a provider import preview plans to write. */
export interface ProviderRecordDraft {
  /** The record ID the import would use. */
  record_id: string;
  /** The record type. */
  record_type: RecordTypeT;
  /** The record's data. */
  data: unknown;
  /** The name and version of the rule that matches provider items to stored records. */
  match_key_method: string;
  /** The key that identifies the provider item. */
  match_key: string;
  /** Not set by {@link previewProviderImport}. */
  collision_group?: string;
  /** Not set by {@link previewProviderImport}. */
  existing_record_id?: string;
}

/** The records a provider import preview plans to write. */
export interface ProviderImportPlan {
  /** One draft per planned record. */
  drafts: ProviderRecordDraft[];
  /** The import time stored on the records, a UTC instant. */
  received_at: string;
}

/** What a provider import preview decided for one planned record. */
export interface ProviderImportChange {
  /** The planned record. */
  draft: ProviderRecordDraft;
  /** Not set by {@link previewProviderImport}. */
  current?: CurrentRecordT;
  /** `new` creates a record. `matching` leaves a stored record as it is. `changed` corrects a stored record. */
  action: "new" | "matching" | "changed";
}

/** A time window turned into exact UTC instants, from {@link resolveCalendarRange}. */
export interface InstantRange {
  /** The first instant in the window. Absent for no lower bound. */
  from?: string;
  /** The last instant in the window. Absent for no upper bound. */
  to?: string;
  /** The time zone used for calendar days. Absent when none was given or needed. */
  time_zone?: string;
}

/** The options for {@link executeConfirmedProviderEncodingRepair}. */
export interface ExecuteConfirmedRepairOptions {
  /**
   * The new backup file. By default, it is
   * `<database file>.repair-backup.<time>-<n>.sqlite`, beside the database.
   */
  backupPath?: string;
  /** The time to put in the default backup name. Defaults to now. */
  now?: Date;
  /**
   * Also rebuild rows that disagree with the current revision in meaning.
   * Review them first with {@link listRevisionAlignRepairRecordIds}.
   */
  fromRevision?: boolean;
}

/** One model request that a backtest sends to your `complete` function. */
export interface CompleteRequest {
  /** The `gateway` value given to {@link runV1Backtest}. */
  gateway: "vercel" | "openrouter";
  /** The model to ask. */
  model: string;
  /** The instruction for the model. It asks for JSON with the predicted score, confidence, and reasoning. */
  system: string;
  /** The evidence, as text. */
  user: string;
}

/** A model's reply to one backtest request. */
export interface CompleteResponse {
  /** The reply text, which the backtest reads as JSON. */
  content: string;
  /** The name of the model that answered. */
  model: string;
}
