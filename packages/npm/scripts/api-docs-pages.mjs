/**
 * The pages of the JavaScript API reference, for scripts/generate-api-docs.mjs.
 *
 * Each TypeScript entry point of package.json `exports` is cut into pages by
 * topic. A page lists its exports in the order they appear on it. Every
 * export must be on exactly one page, so a new export fails the npm tests
 * until it is placed here. The text in this file is published: write it in
 * plain English, as docs/project/contribute/writing-docs.mdx asks.
 */

/** Where the pages are on the docs site. */
export const SITE_PATH = "/developers/api/javascript";

/** The first page: what the package exports and where each part is described. */
export const INDEX_PAGE = {
  slug: "index",
  title: "JavaScript API reference",
  sidebarTitle: "Overview",
  description: "Every function, type, and constant the athleticstandard npm package exports, grouped by entry point and topic.",
  keywords: ["athleticstandard npm", "JavaScript API", "TypeScript API", "API reference", "Node.js library"],
  intro: `
The \`athleticstandard\` npm package lets a Node.js program read and write an Athletic Standard record and check records against the format. It also works with a record on a host. These pages list every function, type, and constant the package exports, with the doc comment from its source code.

The package needs Node.js 22 or later. The functions that open a record run the native \`ath\` program that the package installs, so the record is checked by the same code as the \`ath\` command.
`,
  after: `
Each entry point is a separate import path. Import only the ones you use:

\`\`\`ts
import { connectHost } from "athleticstandard";
import { openDatabase, listRecords } from "athleticstandard/database";
import { CurrentRecord, type CurrentRecordT } from "athleticstandard/schema";
\`\`\`

The package root also exports everything in \`athleticstandard/schema\`, and all of \`athleticstandard/database\` as the namespace \`database\`.
`,
};

/** The page for the exports that are files rather than code. */
export const FILES_PAGE = {
  slug: "files",
  title: "Files in the package",
  description: "The JSON Schema files, the agent skill, and the WebAssembly module that the athleticstandard npm package exports as files.",
  keywords: ["JSON Schema", "athleticstandard json-schema", "agent skill", "WebAssembly", "SKILL.md"],
  intro: `
Some exports of the \`athleticstandard\` package are files, not code. Import a JSON file as a module, or resolve a file's path when another program needs the file itself:

\`\`\`ts
import packageSchema from "athleticstandard/json-schema" with { type: "json" };
import { fileURLToPath } from "node:url";

const skillPath = fileURLToPath(import.meta.resolve("athleticstandard/skill"));
\`\`\`

Each section below names the import path and the file it points to in the package.
`,
};

/** The package exports that are files. Their targets come from package.json. */
export const FILE_EXPORTS = [
  {
    subpath: "./json-schema",
    heading: "Package JSON Schema",
    summary: "The JSON Schema for `athlete.ath.json`, the main file of an exported package.",
    details: `
JSON Schema is a standard way to describe the shape of a JSON file, so other programs can check one. This schema follows draft 2020-12. It checks the main package document: every current record, its saved revisions, deletions, erasure markers, and import keys. The \`ath\` program checks more rules than JSON Schema can express, so a file that passes this schema can still be refused on import.
`,
  },
  {
    subpath: "./json-schema/export-manifest",
    heading: "Export manifest JSON Schema",
    summary: "The JSON Schema for `export-manifest.json`, the list of files and record counts in an exported package.",
    details: `
An export writes the manifest last. It lists every other file in the package with its size and SHA-256 hash, a fingerprint that changes when any byte of the file changes, and counts the records of each type.
`,
  },
  {
    subpath: "./json-schema/measurement-series",
    heading: "Measurement-series JSON Schema",
    summary: "The JSON Schema for the measurement-series files in an exported package's `series/` folder.",
    details: `
A measurement-series file holds the \`measurement_sample\` records of one source and one quantity, such as the heart rate samples from one watch. A large series is split across numbered files. The main package document lists each file in \`measurement_series_files\`.
`,
  },
  {
    subpath: "./core/wasm",
    heading: "WebAssembly core module",
    summary: "The WebAssembly build of the record core, which `loadCore` reads.",
    details: `
WebAssembly is a compact program format that runs inside JavaScript engines. This module holds the record model and its checks with no file, database, or network access. Most programs call \`loadCore\` from [\`athleticstandard/core\`](${SITE_PATH}/core) instead. Import the file directly when your bundler or runtime needs to load it itself, then pass its bytes to \`loadCore\`.
`,
  },
  {
    subpath: "./skill",
    heading: "Agent skill",
    summary: "`SKILL.md`, the agent skill that teaches an AI agent to use the `ath` command.",
    details: `
An agent skill is a Markdown file of instructions that an AI coding agent loads when a task needs it. This skill tells the agent how to read and write a record with \`ath\`. The \`ath skill install\` command installs it for you; import the file when you build your own agent setup.
`,
  },
];

const ROOT_PAGES = [
  {
    slug: "root",
    title: "athleticstandard",
    sidebarTitle: "Package root",
    description: "The exports of the athleticstandard package root: the package version and the client that connects to a host.",
    keywords: ["athleticstandard", "connectHost", "HostError", "ATH_PACKAGE_VERSION", "host client"],
    intro: `
The package root holds the client for a host and the software version of the package. A host is \`ath-host\`, an optional program that stores records and shares parts of them with coaches and apps. The root also exports everything in [\`athleticstandard/schema\`](${SITE_PATH}/schema/versions-and-ids), and \`athleticstandard/database\` as the namespace \`database\`.
`,
    members: [
      "ATH_PACKAGE_VERSION",
      "connectHost",
      "HostConnectionOptions",
      "HostWriteOptions",
      "HostWriteResult",
      "HostError",
      "HostErrorCode",
    ],
  },
  {
    slug: "host/connection",
    title: "HostConnection: athletes and packages",
    sidebarTitle: "Athletes and packages",
    description: "The HostConnection methods that read the host's settings, manage athletes, move whole packages, and send large writes in pieces.",
    keywords: ["HostConnection", "connectHost", "ath-host client", "host API", "staged write"],
    intro: `
\`connectHost\` returns a \`HostConnection\`. Each method sends one request to the host's API and returns its reply. The host checks the signed-in person's access token and grants on every request, so a method fails with a \`HostError\` when that person may not do what it asks. The methods are spread over four pages by topic; this page has the first group.
`,
    members: ["HostConnection"],
    parts: {
      of: "HostConnection",
      members: [
        "url",
        "capabilities",
        "me",
        "createAthlete",
        "listAthletes",
        "athlete",
        "putPackage",
        "exportPackage",
        "exportChanges",
        "mergeChanges",
        "changes",
        "startStagedWrite",
        "stagedWrite",
        "putReadingsPiece",
        "commitStagedWrite",
      ],
    },
  },
  {
    slug: "host/connection-records",
    title: "HostConnection: records and attachments",
    sidebarTitle: "Records and attachments",
    description: "The HostConnection methods that list, read, add, correct, delete, and erase records on a host, and upload and download attachments.",
    keywords: ["HostConnection", "host records", "createRecord", "upload", "erase"],
    intro: `
These \`HostConnection\` methods work with the records of an athlete you own, and with the files attached to them. A coach or app that reads shared data uses the methods on [shared data and coaching](${SITE_PATH}/host/connection-coaching) instead.
`,
    members: [],
    parts: {
      of: "HostConnection",
      members: [
        "listRecords",
        "getRecord",
        "createRecord",
        "correctRecord",
        "deleteRecord",
        "eraseRecord",
        "upload",
        "downloadAttachment",
      ],
    },
  },
  {
    slug: "host/connection-sharing",
    title: "HostConnection: sharing and access",
    sidebarTitle: "Sharing and access",
    description: "The HostConnection methods that offer, list, narrow, and end grants, manage apps and guardians, and review who can see the record.",
    keywords: ["HostConnection", "grants", "apps", "access review", "guardian"],
    intro: `
These \`HostConnection\` methods share an athlete's record and control who can see it. A grant gives a coach, an app, or a service access to some data categories. A data category is a named group of record data, such as workout summaries.
`,
    members: [],
    parts: {
      of: "HostConnection",
      members: [
        "createGrantOffer",
        "acceptGrantOffer",
        "listGrants",
        "revokeGrant",
        "narrowGrant",
        "setGrantAccess",
        "createServiceGrant",
        "listServiceGrants",
        "listApps",
        "connectApp",
        "disconnectApp",
        "requestAppAccess",
        "approveApp",
        "makeMainApp",
        "removeMainApp",
        "accessReview",
        "completeAccessReview",
        "accessLog",
        "notices",
        "createGuardianInvitation",
        "acceptGuardianInvitation",
        "guardians",
      ],
    },
  },
  {
    slug: "host/connection-coaching",
    title: "HostConnection: shared data and coaching",
    sidebarTitle: "Shared data and coaching",
    description: "The HostConnection methods a coach or app uses to read shared records and workouts, and to add notes, plans, and records.",
    keywords: ["HostConnection", "coach", "shared records", "workouts", "coaching notes"],
    intro: `
These \`HostConnection\` methods are for a coach or an app that the athlete shared data with. Each one returns or changes only what the grant allows.
`,
    members: [],
    parts: {
      of: "HostConnection",
      members: [
        "myAccess",
        "freshness",
        "setConnectionStatus",
        "roster",
        "sharedRecords",
        "sharedRecord",
        "sharedRecording",
        "addSharedRecord",
        "changeSharedRecord",
        "withdrawSharedRecord",
        "deleteSharedRecord",
        "workouts",
        "workout",
        "recording",
        "problemReports",
        "trainingSetup",
        "addNote",
        "addProgram",
        "addProgramming",
      ],
    },
  },
  {
    slug: "host/athletes-and-records",
    title: "Host athletes and records",
    sidebarTitle: "Athletes and records",
    description: "The shapes HostConnection uses for athletes, records, exports, changes, attachments, and large writes on a host.",
    keywords: ["host records", "host export", "staged write", "host attachments", "HostCapabilities"],
    intro: `
These are the request and reply shapes of the \`HostConnection\` methods that manage athletes, their records, exports, and attachments.
`,
    members: [
      "HostCapabilities",
      "HostConnectorCapabilities",
      "HostMe",
      "HostAthlete",
      "HostAthleteSummary",
      "HostCreatedAthlete",
      "HostExport",
      "HostChange",
      "HostChanges",
      "HostMergeResult",
      "HostNewRecord",
      "HostUpload",
      "HostAttachment",
      "HostStagedRecord",
      "HostStagedWrite",
      "HostReadingsPiece",
    ],
  },
  {
    slug: "host/grants",
    title: "Host grants and permissions",
    sidebarTitle: "Grants and permissions",
    description: "The shapes HostConnection uses for permissions, data categories, grant offers, grants, and service grants on a host.",
    keywords: ["host grants", "permissions", "data categories", "grant offer", "service grant"],
    intro: `
These are the shapes of the \`HostConnection\` methods that share a record. A grant gives a coach, an app, or a service access to some data categories. A data category is a named group of record data, such as workout summaries. The [data categories](/reference/format/data-categories) page lists every category.
`,
    members: [
      "HostPermission",
      "HostDetailLevel",
      "HostOperation",
      "HostCategoryPermission",
      "HostGrantOfferRequest",
      "HostGrantOffer",
      "HostGrant",
      "HostServiceGrantRequest",
    ],
  },
  {
    slug: "host/apps-and-access",
    title: "Host apps, guardians, and access reviews",
    sidebarTitle: "Apps and access reviews",
    description: "The shapes HostConnection uses for connected apps, guardians, access reviews, the access log, and notices on a host.",
    keywords: ["host apps", "main app", "guardian", "access review", "access log"],
    intro: `
These are the shapes of the \`HostConnection\` methods that show and control who can reach an athlete's record: the apps connected to it, guardians, the yearly access review, the access log, and notices.
`,
    members: ["HostApp", "HostAccessReview", "HostAccessLog", "HostNotice", "HostGuardian"],
  },
  {
    slug: "host/shared-data",
    title: "Host shared data and coaching",
    sidebarTitle: "Shared data and coaching",
    description: "The shapes HostConnection uses when a coach or app reads shared records and workouts, or adds notes and programming.",
    keywords: ["coach", "shared records", "workout summaries", "coaching notes", "programming"],
    intro: `
These are the shapes of the \`HostConnection\` methods a coach or an app uses after the athlete shares data: reading shared records and workouts, and adding notes and training plans.
`,
    members: [
      "HostMyAccess",
      "HostFreshness",
      "HostRosterEntry",
      "HostSharedRecordList",
      "HostSharedRecord",
      "HostWorkoutSummary",
      "HostWorkoutPage",
      "HostWorkoutDetail",
      "HostRecordingSummary",
      "HostRecordingReadings",
      "HostNoteRequest",
      "HostProgramRequest",
      "HostProgrammingRequest",
    ],
  },
];

const DATABASE_PAGES = [
  {
    slug: "database/open-and-close",
    title: "Open and close a database",
    sidebarTitle: "Open and close",
    description: "Create, open, inspect, and close an Athletic Standard SQLite database file from JavaScript with athleticstandard/database.",
    keywords: ["openDatabase", "createDatabase", "AthleticDatabase", "athlete.ath.sqlite", "SQLite"],
    intro: `
Every other function in \`athleticstandard/database\` takes the \`AthleticDatabase\` handle these functions return. The handle names a local SQLite file, such as \`athlete.ath.sqlite\`. Each call runs the native \`ath\` program, which opens and checks the file again.
`,
    members: [
      "createDatabase",
      "openDatabase",
      "inspectDatabase",
      "releaseLocalDatabase",
      "markSkipWalCheckpointOnRelease",
      "readDatabaseMetadata",
      "makeTemporaryDirectory",
      "removeTemporaryDirectory",
      "AthleticDatabase",
      "OpenDatabaseOptions",
      "DatabaseMetadata",
      "MigrationRequiredError",
      "SQL_SCHEMA_VERSION",
      "SQLITE_APPLICATION_ID",
      "SQLITE_APPLICATION_MARKER",
    ],
  },
  {
    slug: "database/migrate-and-back-up",
    title: "Migrate and back up a database",
    sidebarTitle: "Migrate and back up",
    description: "Preview and apply the upgrade of an older Athletic Standard database file, with a checked backup made first.",
    keywords: ["migrate database", "database upgrade", "backup", "MigrationPreview", "ath migrate"],
    intro: `
A database made by an older version must be upgraded before it can be written. These functions preview the upgrade, make a checked backup, and apply it. The [\`ath migrate\`](/cli/migrate) command runs the same code.
`,
    members: [
      "databaseNeedsMigration",
      "buildMigrationPreview",
      "executeConfirmedDatabaseMigration",
      "applyPendingDatabaseMigrations",
      "migrateDatabase",
      "defaultMigrationBackupPath",
      "formatMigrationBackupTimestamp",
      "createVerifiedSqliteBackup",
      "sqlite3BackupDotCommand",
      "MigrationPreview",
      "MigrationStepPreview",
      "ConfirmedMigrationResult",
    ],
  },
  {
    slug: "database/write-records",
    title: "Write and change records",
    sidebarTitle: "Write records",
    description: "Add records, correct them, and delete them in an Athletic Standard database, with checks that nothing changed underneath.",
    keywords: ["writeRecords", "correctRecord", "deleteRecord", "record revision", "UUIDv7"],
    intro: `
These functions add new records and change existing ones. A new record starts at revision 1. A correction keeps the record's ID and saves the next revision, so the earlier versions stay. Each call that writes raises the database revision by one, however many records it writes.
`,
    members: [
      "writeRecords",
      "writeRecord",
      "writeRecordChanges",
      "correctRecord",
      "deleteRecord",
      "createUuidV7",
      "WriteRecordInput",
      "WriteRecordsOptions",
      "WriteRecordChangesInput",
      "CorrectRecordInput",
      "DeleteRecordInput",
      "ExpectedCurrentRevision",
    ],
  },
  {
    slug: "database/read-records",
    title: "Read records",
    description: "Read one record, list records by type, and read a record's saved revisions and links in an Athletic Standard database.",
    keywords: ["readRecord", "listRecords", "record revisions", "record links", "getRecord"],
    intro: `
These functions read records without changing the database. A record you read is its current revision; \`readRecordRevisions\` returns every saved revision.
`,
    members: [
      "readRecord",
      "getRecord",
      "listRecords",
      "readRecordRevisions",
      "readRecordLinks",
      "renderRecord",
      "renderRecordList",
      "ListRecordOptions",
      "RecordLink",
    ],
  },
  {
    slug: "database/query",
    title: "Query measurements, series, and sessions",
    sidebarTitle: "Query",
    description: "Find measurements, sample series, and sleep and workout sessions by time range and source, or as they stood at a past time.",
    keywords: ["queryMeasurements", "querySeries", "querySessions", "as of", "time range"],
    intro: `
These functions find records by time, quantity, and source. They only read. \`readSeriesView\` can show many samples as one summary per calendar day, or return the samples themselves.
`,
    members: [
      "queryMeasurements",
      "querySeries",
      "querySessions",
      "queryRecordsAsOf",
      "readSeriesView",
      "renderSeriesView",
      "resolveCalendarRange",
      "resolveAsOfTime",
      "calendarDateInZone",
      "TimeRange",
      "MeasurementQuery",
      "SeriesQuery",
      "SessionQuery",
      "AsOfQuery",
      "SeriesViewOptions",
      "SeriesView",
      "SeriesDay",
    ],
  },
  {
    slug: "database/check-and-repair",
    title: "Check, count, and repair a database",
    sidebarTitle: "Check and repair",
    description: "Check an Athletic Standard database for problems, count what it holds, and repair records that older imports saved wrongly.",
    keywords: ["checkDatabase", "databaseStats", "repair", "ath check", "ath stats"],
    intro: `
These functions check a database, count its records, and repair two kinds of stored problem: provider records that version 1.0.0 of this package saved in the wrong form, and table columns that no longer match a record's current revision. The [\`ath check\`](/cli/check), [\`ath stats\`](/cli/stats), and [\`ath repair\`](/cli/repair) commands run the same code.
`,
    members: [
      "checkDatabase",
      "databaseStats",
      "renderDatabaseStats",
      "countProviderEncodingRepairCandidates",
      "countRevisionAlignRepairCandidates",
      "listRevisionAlignRepairRecordIds",
      "repairProviderEncoding",
      "executeConfirmedProviderEncodingRepair",
      "DatabaseCheckResult",
      "DatabaseCheckIssue",
      "DatabaseStats",
      "SourceStats",
      "BaselineStats",
      "SeriesCoverageStats",
      "ProviderEncodingRepairResult",
      "ConfirmedProviderRepairResult",
    ],
  },
  {
    slug: "database/calculate",
    title: "Calculate",
    description: "Run the built-in calculations, such as a baseline, trend, or source comparison, over the records in an Athletic Standard database.",
    keywords: ["calculate", "baseline", "trend", "CalculationResult", "ath calculate"],
    intro: `
\`calculate\` runs one of the built-in calculations over a time range and returns the result with the records it used. It only reads the database. The [\`ath calculate\`](/cli/calculate) command runs the same code.
`,
    members: [
      "calculate",
      "renderCalculation",
      "CalculateOptions",
      "CalculationResult",
      "CalculationOperation",
      "CalculationRecordKind",
      "CalculationGroup",
      "ProviderPeriodType",
      "CALCULATION_OPERATIONS",
      "CALCULATION_RECORD_KINDS",
    ],
  },
  {
    slug: "database/log-and-attach",
    title: "Log entries and attachments",
    sidebarTitle: "Log and attach files",
    description: "Turn a short text note into planned records, add photos or files to it, and save them in an Athletic Standard database.",
    keywords: ["planLogEntry", "applyLogPlan", "attachments", "ath log", "athlete report"],
    intro: `
A log entry is something the athlete tells you in words, such as a workout result or how they slept. \`planLogEntry\` turns it into planned records without saving anything. \`applyLogPlan\` saves the plan. The [\`ath log\`](/cli/log) command runs the same code.
`,
    members: [
      "planLogEntry",
      "applyLogPlan",
      "prepareAttachments",
      "addAttachmentsToLogPlan",
      "withPreparedAttachmentFiles",
      "LogPlan",
      "StructuredLogInput",
      "PreparedAttachment",
      "MAX_ATTACHMENT_BYTES",
    ],
  },
  {
    slug: "database/predictions",
    title: "Predictions, evidence, and backtests",
    sidebarTitle: "Predictions",
    description: "Gather the evidence for a benchmark prediction, grade a prediction against its result, and replay past results with a model.",
    keywords: ["prediction", "grade prediction", "backtest", "evidence", "benchmark"],
    intro: `
A prediction is a forecast of a benchmark result, such as a time for Fran, a well-known CrossFit workout. These functions gather the records a forecast may use, grade a forecast once the result is in, and replay past results. The [\`ath predict\`](/cli/predict), [\`ath grade\`](/cli/grade), and [\`ath backtest\`](/cli/backtest) commands run the same code.
`,
    members: [
      "buildEvidence",
      "resolveEvidenceReference",
      "planPredictionGrade",
      "gradePrediction",
      "runV1Backtest",
      "writeV1BacktestReport",
      "PredictionEvidence",
      "EvidenceReferenceResolution",
      "PredictionGradePlan",
      "V1BacktestReport",
      "BacktestReplay",
    ],
  },
  {
    slug: "database/export-and-import",
    title: "Export and import packages",
    sidebarTitle: "Export and import",
    description: "Export a complete Athletic Standard database as a JSON package, and preview and import a package into a database.",
    keywords: ["export", "import package", "athlete.ath.json", "ath export", "ath import"],
    intro: `
A package is a folder that holds a complete copy of a record as JSON files, with \`athlete.ath.json\` as its main file. Export writes one. Import first previews what a package would change, then writes it. The [\`ath export\`](/cli/export) command, and [\`ath import\`](/cli/import) for a package, run the same code.
`,
    members: [
      "exportRecords",
      "deterministicJson",
      "loadAthleticStandardPackage",
      "readImportedPackageRecord",
      "previewPackageImport",
      "importRecords",
      "ExportDatabaseOptions",
      "ExportDatabaseResult",
      "LoadedPackage",
      "PackageImportPreview",
      "PackageImportConflict",
      "PackageImportResolution",
      "PackageRepresentationError",
    ],
  },
  {
    slug: "database/import-conflicts",
    title: "Settle import conflicts",
    sidebarTitle: "Import conflicts",
    description: "Save the conflicts a package import found, choose which version of each record to keep, and import with those choices.",
    keywords: ["import conflicts", "conflict set", "resolve conflict", "ath conflicts"],
    intro: `
A conflict is a record that the package and the database both changed in different ways. These functions save the conflicts beside the database, record a choice for each one, and give the choices back to \`importRecords\`. The [\`ath conflicts\`](/cli/conflicts) command runs the same code.
`,
    members: [
      "savePackageConflictSet",
      "readPackageConflictSet",
      "assertPackageConflictSetCurrent",
      "previewConflict",
      "resolvePackageConflict",
      "resolveConflict",
      "conflictResolutions",
      "clearPackageConflictSet",
      "packageConflictSetPath",
      "PackageConflictSet",
    ],
  },
  {
    slug: "database/provider-imports",
    title: "Import provider exports",
    sidebarTitle: "Provider imports",
    description: "Preview and import an Apple Health, WHOOP, or Oura export file into an Athletic Standard database from JavaScript.",
    keywords: ["Apple Health import", "WHOOP import", "Oura import", "previewProviderImport", "importProviderRecords"],
    intro: `
A provider is a company whose device or app measured the data, such as Apple Health, WHOOP, or Oura. These functions read a provider's export file, preview the records it would add or change, and then save them.
`,
    members: ["previewProviderImport", "importProviderRecords", "ProviderImportPreview", "ProviderImportConflict"],
  },
  {
    slug: "database/erase",
    title: "Erase records",
    description: "Preview and permanently erase a record, the records that depend on it, and their attachments from an Athletic Standard database.",
    keywords: ["erase record", "privacy erasure", "delete permanently", "ath erase"],
    intro: `
Erasing removes a record's values for good, with every saved revision and every record that depends on it. It cannot be undone. Preview the erasure first, then pass the preview to \`eraseRecord\`. The [\`ath erase\`](/cli/erase) command runs the same code.
`,
    members: ["previewRecordErasure", "eraseRecord", "ErasurePreview", "ErasureRecord", "ErasureAttachment", "EraseRecordInput"],
  },
];

const SCHEMA_PAGES = [
  {
    slug: "schema/versions-and-ids",
    title: "Versions, IDs, and times",
    sidebarTitle: "Versions and IDs",
    description: "The format version constants and the Zod schemas for record IDs, timestamps, record types, and evidence references.",
    keywords: ["athleticstandard/schema", "Zod", "record ID", "UTC timestamp", "format version"],
    intro: `
\`athleticstandard/schema\` holds Zod schemas for the Athletic Standard format. Zod is a JavaScript library that checks a value against a schema and returns a typed result. Each schema here has a TypeScript type of the parsed value, named with a \`T\` at the end where the package exports one. The native \`ath\` program does the full check on every write; these schemas let your own code check values early. The field-by-field format is on the [record types](/reference/format/record-types) page.
`,
    members: [
      "ATHLETIC_STANDARD_VERSION",
      "ACCEPTED_RECORD_VERSIONS",
      "IMPORTABLE_PACKAGE_VERSIONS",
      "RecordFormatVersion",
      "UtcTimestamp",
      "CalendarDate",
      "Semver",
      "RecordId",
      "RecordIdT",
      "DatabaseId",
      "Sha256",
      "RecordRevisionNumber",
      "RecordType",
      "RecordTypeT",
      "EvidenceReference",
      "EvidenceReferenceT",
    ],
  },
  {
    slug: "schema/actors-and-authors",
    title: "Actors and authors",
    description: "The Zod schemas that say who changed a record and who wrote authored work: the athlete, a coach, an agent, or a tool.",
    keywords: ["RecordActor", "author", "authorship", "agent", "coach"],
    intro: `
An actor is whoever made a change: the athlete, a coach, an AI agent, or a tool. An author is whoever wrote a piece of authored work, such as a plan or a prediction. These schemas check both.
`,
    members: [
      "AthleteActor",
      "AgentActor",
      "ToolActor",
      "RecordActor",
      "RecordActorT",
      "AgentAuthor",
      "ToolAuthor",
      "AuthoredRecordAuthor",
      "AuthoredRecordAuthorT",
      "AuthoredRecordStatus",
      "AuthoredRecordMetadata",
    ],
  },
  {
    slug: "schema/time-and-source-fields",
    title: "Timestamps and source fields",
    sidebarTitle: "Time and source fields",
    description: "The Zod schemas for how a source gave a time, a provider's reporting period, values as the provider sent them, and field basis.",
    keywords: ["timestamp receipt", "time zone", "reporting period", "field basis", "source value"],
    intro: `
These schemas describe what a record keeps about where its values came from: how a device or provider gave each time, which period a provider's summary covers, and the values as the provider sent them.
`,
    members: [
      "MissingReason",
      "InputTimestampBasis",
      "UtcOffsetMeaning",
      "SourceTimeZoneMeaning",
      "InputTimestampReceipt",
      "InputTimestampReceiptT",
      "ReceivedAtBasis",
      "BecameKnownAtBasis",
      "ProviderReportingPeriodType",
      "ProviderReportingPeriod",
      "ProviderReportingPeriodT",
      "SourceValue",
      "SourceReportedSummary",
      "SuppliedFields",
      "FieldBasis",
      "FieldBasisT",
      "ValueBasis",
      "ActivityTypeBasis",
    ],
  },
  {
    slug: "schema/training-shapes",
    title: "Shared training shapes",
    sidebarTitle: "Training shapes",
    description: "The Zod schemas for the shapes many record types share: sport, machine, environment, intensity, sets, samples, and route points.",
    keywords: ["Sport", "StrengthSet", "HeartRateSample", "RoutePoint", "intensity"],
    intro: `
These shapes appear inside several record types, such as workouts, plans, and events. Each one is checked the same way wherever it appears.
`,
    members: [
      "Sport",
      "Machine",
      "MachineDetails",
      "Environment",
      "After",
      "IntensityQuantity",
      "HeartRateSample",
      "StrengthSet",
      "RoutePoint",
      "SleepStageMinutes",
      "Score",
    ],
  },
  {
    slug: "schema/profile-sources-measurements",
    title: "Profile, sources, and measurements",
    sidebarTitle: "Profile and measurements",
    description: "The Zod schemas for the athlete profile, data sources and devices, point measurements, and measurement samples.",
    keywords: ["athlete profile", "source", "point measurement", "measurement sample", "units"],
    intro: `
These schemas check the \`data\` of the athlete profile and of the records that say where measured data came from, and of single measurements and dense samples. Measured records must name their source record in \`source_id\`. This is the two-tier wall: measured data and the athlete's own reports stay apart.

The schema for each record type comes first. The smaller schemas and constants they use follow, in the same order.
`,
    members: [
      "AthleteProfileData",
      "SourceData",
      "SourceDeviceData",
      "PointMeasurementData",
      "MeasurementSampleData",
      "EquipmentPlace",
      "EquipmentItem",
      "Weekday",
      "TrainingSchedule",
      "NutritionNeeds",
      "SourceType",
      "POINT_MEASUREMENT_UNITS",
      "PointMeasurementType",
      "PointMeasurementTypeSchema",
      "PointMeasurementCalculation",
      "SERIES_QUANTITY_UNITS",
      "SeriesQuantity",
      "SeriesQuantitySchema",
    ],
  },
  {
    slug: "schema/sessions-and-results",
    title: "Sessions, results, and recordings",
    sidebarTitle: "Sessions and results",
    description: "The Zod schemas for sleep and workout sessions, benchmark results, provider summaries and scores, and device recordings.",
    keywords: ["sleep session", "workout session", "benchmark result", "provider score", "device recording"],
    intro: `
These schemas check the \`data\` of the measured records that cover a span of time, such as a night of sleep or a workout, and the scores and summaries a provider calculates.
`,
    members: [
      "SleepSessionData",
      "WorkoutSessionSegment",
      "WorkoutSessionData",
      "BenchmarkResultSegment",
      "BenchmarkResultData",
      "ProviderSummaryData",
      "ProviderScoreData",
      "RecordingBlockRef",
      "DeviceRecordingData",
    ],
  },
  {
    slug: "schema/athlete-reports",
    title: "Athlete reports, nutrition, and attachments",
    sidebarTitle: "Athlete reports",
    description: "The Zod schemas for what the athlete reports: notes, how they feel, injuries, food and drink, and attached files.",
    keywords: ["athlete report", "nutrition entry", "attachment", "soreness", "RPE"],
    intro: `
These schemas check the \`data\` of the records the athlete reports in their own words. An athlete report can never name a source, because no device measured it.
`,
    members: [
      "AthleteReportType",
      "AthleteReportData",
      "ReportedNutrient",
      "ReportedNutritionItem",
      "NutritionEntryData",
      "AttachmentData",
    ],
  },
  {
    slug: "schema/benchmarks-and-predictions",
    title: "Benchmarks, predictions, and calculation results",
    sidebarTitle: "Benchmarks and predictions",
    description: "The Zod schemas for benchmark definitions, predictions, their links, grades, and error analyses, and saved calculation results.",
    keywords: ["benchmark definition", "prediction", "prediction grade", "calculation result"],
    intro: `
These schemas check the \`data\` of authored work about benchmarks: what a benchmark is, a forecast of its result, the grade once the result is in, and a saved calculation.
`,
    members: [
      "BenchmarkDefinitionData",
      "Confidence",
      "PredictionData",
      "PredictionResultLinkData",
      "PredictionGradeData",
      "PredictionErrorCause",
      "PredictionErrorAnalysisData",
      "CalculationResultData",
    ],
  },
  {
    slug: "schema/plans-and-coaching",
    title: "Plans, coaching, goals, and events",
    sidebarTitle: "Plans and coaching",
    description: "The Zod schemas for training plans, planned sessions, coaching notes, reviews, goals, intensity references, events, and approvals.",
    keywords: ["training plan", "planned session", "coaching note", "goal", "event"],
    intro: `
These schemas check the \`data\` of authored work about training: plans and the sessions in them, notes and reviews, goals, the references that set training intensity, events such as races, and approvals.
`,
    members: [
      "TrainingPlanData",
      "PlannedTarget",
      "PlannedLeafBlock",
      "PlannedChildBlock",
      "PlannedSessionBlock",
      "PlannedSessionData",
      "CoachingNoteData",
      "SavedTrainingReviewData",
      "GoalData",
      "NutritionModelInterpretationData",
      "IntensityBasis",
      "IntensityReferenceData",
      "EventSegment",
      "KeyEffort",
      "EventData",
      "ApprovalData",
      "NutritionTargetData",
    ],
  },
  {
    slug: "schema/records",
    title: "Current records",
    description: "The Zod schemas for a current record of each record type, and the unions that accept any record.",
    keywords: ["CurrentRecord", "record envelope", "record types", "NonSampleRecord"],
    intro: `
A current record is the latest revision of a record, with its ID, type, revision number, and \`data\`. There is one schema for each record type. \`CurrentRecord\` accepts a record of any type and checks it against the schema its \`record_type\` names.
`,
    members: [
      "CurrentRecord",
      "CurrentRecordT",
      "NonSampleRecord",
      "NonSampleRecordT",
      "AthleteProfileRecord",
      "SourceRecord",
      "SourceDeviceRecord",
      "PointMeasurementRecord",
      "MeasurementSampleRecord",
      "SleepSessionRecord",
      "WorkoutSessionRecord",
      "BenchmarkResultRecord",
      "ProviderSummaryRecord",
      "ProviderScoreRecord",
      "AthleteReportRecord",
      "NutritionEntryRecord",
      "AttachmentRecord",
      "BenchmarkDefinitionRecord",
      "PredictionRecord",
      "PredictionResultLinkRecord",
      "PredictionGradeRecord",
      "PredictionErrorAnalysisRecord",
      "TrainingPlanRecord",
      "PlannedSessionRecord",
      "CoachingNoteRecord",
      "SavedTrainingReviewRecord",
      "GoalRecord",
      "NutritionModelInterpretationRecord",
      "IntensityReferenceRecord",
      "EventRecord",
      "ApprovalRecord",
      "CalculationResultRecord",
      "DeviceRecordingRecord",
      "NutritionTargetRecord",
    ],
  },
  {
    slug: "schema/revisions",
    title: "Revisions, deletions, and erasure markers",
    sidebarTitle: "Revisions and deletions",
    description: "The Zod schemas for saved record revisions, deletions, erasure markers, and the import keys that match provider data.",
    keywords: ["RecordRevision", "record history", "deletion", "erasure marker", "import key"],
    intro: `
Every change to a record saves a revision, so a record keeps its history. There is one revision schema for each record type. A deletion hides a record and keeps its history; an erasure marker is what remains after a record's values are erased for good.
`,
    members: [
      "RecordRevision",
      "RecordRevisionT",
      "NonSampleRecordRevision",
      "AthleteProfileRevision",
      "SourceRevision",
      "SourceDeviceRevision",
      "PointMeasurementRevision",
      "MeasurementSampleRevision",
      "SleepSessionRevision",
      "WorkoutSessionRevision",
      "BenchmarkResultRevision",
      "ProviderSummaryRevision",
      "ProviderScoreRevision",
      "AthleteReportRevision",
      "NutritionEntryRevision",
      "AttachmentRevision",
      "BenchmarkDefinitionRevision",
      "PredictionRevision",
      "PredictionResultLinkRevision",
      "PredictionGradeRevision",
      "PredictionErrorAnalysisRevision",
      "TrainingPlanRevision",
      "PlannedSessionRevision",
      "CoachingNoteRevision",
      "SavedTrainingReviewRevision",
      "GoalRevision",
      "NutritionModelInterpretationRevision",
      "IntensityReferenceRevision",
      "EventRevision",
      "ApprovalRevision",
      "CalculationResultRevision",
      "DeviceRecordingRevision",
      "NutritionTargetRevision",
      "RecordDeletion",
      "RecordDeletionT",
      "ErasureReasonCode",
      "RecordErasureMarker",
      "RecordErasureMarkerT",
      "RecordImportKey",
      "RecordImportKeyT",
    ],
  },
  {
    slug: "schema/packages",
    title: "Packages and manifests",
    description: "The Zod schemas for an exported package: the main athlete.ath.json document, measurement-series files, and the export manifest.",
    keywords: ["AthleticStandardPackage", "athlete.ath.json", "export manifest", "measurement series file"],
    intro: `
A package is the folder an export writes: \`athlete.ath.json\`, the measurement-series files in \`series/\`, and \`export-manifest.json\`. These schemas check each file. The same shapes are published as JSON Schema files; see [files in the package](${SITE_PATH}/files).
`,
    members: [
      "AthleticStandardPackage",
      "AthleticStandardPackageT",
      "PackageRelativePath",
      "MeasurementSeriesFileReference",
      "MeasurementSeriesFile",
      "MeasurementSeriesFileT",
      "ExportManifest",
      "ExportManifestT",
      "ManifestFile",
      "ManifestRecordCount",
    ],
  },
];

const CORE_PAGES = [
  {
    slug: "core",
    title: "athleticstandard/core",
    sidebarTitle: "WebAssembly core",
    description: "Load the WebAssembly build of the Athletic Standard record core to check records where the ath program cannot run, such as an edge function.",
    keywords: ["athleticstandard/core", "WebAssembly", "loadCore", "edge function", "record checks"],
    intro: `
\`athleticstandard/core\` loads the record core as WebAssembly, a compact program format that runs inside JavaScript engines. The core checks records and works out the database changes a save needs, with no file, database, or network access. Use it where the native \`ath\` program cannot run, such as an edge function.
`,
    members: ["loadCore", "Core", "CoreAnswer", "CORE_MODULE_URL"],
  },
];

/**
 * The TypeScript entry points. `module` is the name TypeDoc gives the entry
 * file. The first entry point to export a name owns it, so `schema` comes
 * before the package root, which re-exports it.
 */
export const ENTRY_POINTS = [
  { subpath: "./schema", module: "schema", source: "src/schema.ts", summary: "Zod schemas and TypeScript types for every record, revision, and package file.", pages: SCHEMA_PAGES },
  { subpath: "./database", module: "database", source: "src/database.ts", summary: "Open a local record file, then read, write, query, calculate, export, and import.", pages: DATABASE_PAGES },
  { subpath: "./core", module: "core", source: "src/core.ts", summary: "Load the record core as WebAssembly, for places the `ath` program cannot run.", pages: CORE_PAGES },
  {
    subpath: ".",
    module: "index",
    source: "src/index.ts",
    summary: "The host client and the package version. Also re-exports `athleticstandard/schema`, and `athleticstandard/database` as `database`.",
    pages: ROOT_PAGES,
    // The `database` namespace repeats athleticstandard/database, which has its own pages.
    omit: ["database"],
  },
];
