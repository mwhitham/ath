/**
 * The error classes callers catch, and how errors from the native `ath`
 * executable become them.
 *
 * A failed check of the input becomes a `ZodError`. Another failure becomes an
 * `Error` whose `code` names its kind, such as `ATH_STALE` when the database
 * changed after a preview.
 */
import { ZodError } from "zod";
import type { MigrationPreview } from "../types.js";

/**
 * The error thrown when a database's SQL schema is older than this package
 * can use.
 *
 * {@link openDatabase} throws it unless `allowOutdatedSchema` is true. The
 * message asks you to run `ath migrate`. To upgrade from code instead, open
 * the database with `allowOutdatedSchema: true`. Then call
 * {@link executeConfirmedDatabaseMigration}.
 */
export class MigrationRequiredError extends Error {
  /** The migration plan: the SQL schema steps to apply, and the planned backup path. */
  readonly preview: MigrationPreview;

  /**
   * Makes the error from a migration plan.
   *
   * @param preview - The migration plan the error describes.
   */
  constructor(preview: MigrationPreview) {
    super(
      `Database SQL schema ${preview.source_sql_schema_version} must be upgraded to ${preview.target_sql_schema_version} before other commands can run. Run ath migrate.`,
    );
    this.name = "MigrationRequiredError";
    this.preview = preview;
  }
}

/** The most entries a PackageRepresentationError keeps in each list. */
const MAX_REPRESENTATION_ISSUES = 1_000;

/**
 * The error thrown when a package holds fields or records that this version
 * cannot import.
 *
 * {@link loadAthleticStandardPackage} throws it, and nothing is imported. Each
 * list keeps at most 1,000 entries.
 */
export class PackageRepresentationError extends Error {
  /** The package's database ID, when it could be read. */
  readonly source_database_id: string | undefined;
  /** The package's database revision, when it could be read. */
  readonly source_database_revision: number | undefined;
  /** One line for each record this version cannot represent, in the form `<path>: <reason>`. */
  readonly unrepresentable_records: string[];
  /** The path of each field this version does not know. */
  readonly unknown_fields: string[];

  /**
   * Makes the error from the problems found in a package.
   *
   * @param options - The package's database ID and revision, when known, and
   * the lists of problems. Each list is cut to its first 1,000 entries.
   */
  constructor(options: {
    source_database_id?: string;
    source_database_revision?: number;
    unrepresentable_records?: string[];
    unknown_fields?: string[];
  }) {
    const detail = options.unrepresentable_records?.[0] ?? options.unknown_fields?.[0];
    super(
      "package has unknown fields or records that v1 cannot represent" +
        (detail === undefined ? "" : `: ${detail}`),
    );
    this.name = "PackageRepresentationError";
    this.source_database_id = options.source_database_id;
    this.source_database_revision = options.source_database_revision;
    this.unrepresentable_records =
      options.unrepresentable_records?.slice(0, MAX_REPRESENTATION_ISSUES) ?? [];
    this.unknown_fields = options.unknown_fields?.slice(0, MAX_REPRESENTATION_ISSUES) ?? [];
  }
}

/** The error object a worker sends. */
export interface WorkerError {
  code: string;
  message?: string;
  issues?: Array<{ path: Array<string | number>; code: string; message: string }>;
  preview?: MigrationPreview;
  source_database_id?: string;
  source_database_revision?: number;
  unrepresentable_records?: string[];
  unknown_fields?: string[];
}

/** The JavaScript error for a worker error. */
export function errorFromWorker(error: WorkerError): Error {
  switch (error.code) {
    case "invalid":
      if (error.issues !== undefined && error.issues.length > 0) {
        return new ZodError(error.issues as ConstructorParameters<typeof ZodError>[0]);
      }
      return new Error(error.message ?? "invalid input");
    case "migration_required":
      if (error.preview !== undefined) {
        return new MigrationRequiredError(error.preview);
      }
      return new Error(error.message ?? "migration required");
    case "package_representation":
      return new PackageRepresentationError({
        ...(error.source_database_id === undefined ? {} : { source_database_id: error.source_database_id }),
        ...(error.source_database_revision === undefined
          ? {}
          : { source_database_revision: error.source_database_revision }),
        ...(error.unrepresentable_records === undefined
          ? {}
          : { unrepresentable_records: error.unrepresentable_records }),
        ...(error.unknown_fields === undefined ? {} : { unknown_fields: error.unknown_fields }),
      });
    default: {
      const result = new Error(error.message ?? "the native operation failed");
      Object.defineProperty(result, "code", { value: `ATH_${error.code.toUpperCase()}`, enumerable: false });
      return result;
    }
  }
}
