/**
 * Zod schemas for Athletic Standard records, revisions, and JSON packages.
 *
 * Use them to check a record, a revision, or a package file in JavaScript.
 * SQLite and the JSON package store the same records, so one set of schemas
 * covers both. Settings kept only in a database, and data a host program keeps
 * about its users, are not described here.
 *
 * The Rust model is the source of truth. These schemas follow it, and the test
 * test/zod-native-vectors.test.ts requires both to give the same verdicts.
 * Design record changes in the Rust model, not here. The `ath` program writes
 * records without calling this file.
 *
 * The file began as the 2.1.0 schemas. It adds the 2.1.2 optional fields:
 * `session_effort`, `athlete_report.workout_session_id`, and the strength-set
 * movement and load basis (D238, D239). It adds the 2.1.3 coach author with
 * its rules (D255), and the record types and fields of 3.0.0 and later.
 */
import { z } from "zod";
import { RecordExtensions, validateExtensionsForRecordType } from "./extensions.js";

/**
 * The record format version that new records, packages, and databases declare in
 * `athleticstandard_version`. It names the data format, not the version of this npm package. A
 * patch release of the software leaves it unchanged.
 */
export const ATHLETIC_STANDARD_VERSION = "3.3.0";

/**
 * The record format versions these schemas accept in `athleticstandard_version`, from `1.0.0` to
 * {@link ATHLETIC_STANDARD_VERSION}. New writes declare {@link ATHLETIC_STANDARD_VERSION}.
 */
export const ACCEPTED_RECORD_VERSIONS = ["1.0.0", "2.0.0", "2.1.0", "2.1.1", "2.1.2", "2.1.3", "3.0.0", "3.1.0", "3.2.0", "3.3.0"] as const;

/**
 * The package versions that `ath import` restores, from `2.0.0` to
 * {@link ATHLETIC_STANDARD_VERSION}. Each later version keeps the packages of the earlier versions
 * in this list valid.
 */
export const IMPORTABLE_PACKAGE_VERSIONS = ["2.0.0", "2.1.0", "2.1.1", "2.1.2", "2.1.3", "3.0.0", "3.1.0", "3.2.0", ATHLETIC_STANDARD_VERSION] as const;

/**
 * Checks a record format version in `athleticstandard_version`, such as `3.3.0`. It accepts each
 * version in {@link ACCEPTED_RECORD_VERSIONS}.
 */
export const RecordFormatVersion = z.enum(ACCEPTED_RECORD_VERSIONS);

/**
 * Checks a UTC time in the stored form, such as `2026-01-02T03:04:05.678Z`. It needs exactly three
 * digits after the seconds and a final `Z`. A time with an offset such as `+01:00` fails.
 */
export const UtcTimestamp = z.iso
  .datetime({ offset: false, local: false, precision: 3 })
  .describe("Normalized ISO 8601 timestamp in UTC with millisecond precision");

/**
 * Checks a calendar day written `YYYY-MM-DD`, such as `2026-12-08`. It must be a real day, so
 * `2026-02-30` fails.
 */
export const CalendarDate = z.iso.date().describe("ISO 8601 calendar date");

/**
 * Checks a semantic version such as `1.2.3`, with an optional `-` pre-release part and an optional
 * `+` build part. Agent and tool versions use it.
 */
export const Semver = z
  .string()
  .regex(/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/, "semantic version");

/**
 * Checks a record ID: a lowercase UUIDv7, an ID that starts with its creation time. A record keeps
 * the same ID through every revision.
 */
export const RecordId = z
  .string()
  .regex(
    /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    "lowercase UUIDv7",
  )
  .describe("Stable UUIDv7 record ID");

/**
 * Checks a database ID: a lowercase UUIDv7, in the same form as a record ID. A package names the
 * database it came from with this ID.
 */
export const DatabaseId = RecordId.describe("Stable UUIDv7 database ID");

/**
 * Checks a SHA-256 hash written as 64 lowercase hexadecimal digits. Files, attachments, and
 * recording blocks use it to fingerprint their bytes.
 */
export const Sha256 = z
  .string()
  .regex(/^[a-f0-9]{64}$/, "lowercase SHA-256 hex digest");

/**
 * Checks a revision number: a whole number from 1 up. Each correction to a record adds the next
 * number.
 */
export const RecordRevisionNumber = z.number().int().positive();

/**
 * Checks a record type name, such as `workout_session` or `athlete_report`. The record type selects
 * the shape of a record's `data`. There are 29 record types.
 */
export const RecordType = z.enum([
  "athlete_profile",
  "source",
  "source_device",
  "point_measurement",
  "measurement_sample",
  "sleep_session",
  "workout_session",
  "benchmark_result",
  "provider_summary",
  "provider_score",
  "athlete_report",
  "nutrition_entry",
  "attachment",
  "benchmark_definition",
  "prediction",
  "prediction_result_link",
  "prediction_grade",
  "prediction_error_analysis",
  "training_plan",
  "planned_session",
  "coaching_note",
  "saved_training_review",
  "goal",
  "nutrition_model_interpretation",
  "intensity_reference",
  "event",
  "approval",
  "calculation_result",
  "device_recording",
  "nutrition_target",
]);

/**
 * The TypeScript type of a value parsed by {@link RecordType}: a record type name such as
 * `"workout_session"`.
 */
export type RecordTypeT = z.infer<typeof RecordType>;

/**
 * Checks a reference to one exact revision of a record, as `record_id` and `revision`. Authored
 * records use it to list the revisions they relied on.
 */
export const EvidenceReference = z.strictObject({
  record_id: RecordId,
  revision: RecordRevisionNumber,
});

/**
 * Checks the athlete as an actor or author: an object whose `author_type` is `athlete`, with no
 * other fields.
 */
export const AthleteActor = z.strictObject({
  author_type: z.literal("athlete"),
});

/**
 * Checks an agent as an actor: its name in `agent` and, when given, its semantic version in
 * `agent_version`. {@link AgentAuthor} adds the model for an agent that authors a record.
 */
export const AgentActor = z.strictObject({
  author_type: z.literal("agent"),
  agent: z.string().min(1),
  agent_version: Semver.optional(),
});

/**
 * Checks a tool as an actor: its name in `tool`, such as `ath`, and its semantic version in
 * `tool_version`. {@link ToolAuthor} adds the calculation for a tool that authors a record.
 */
export const ToolActor = z.strictObject({
  author_type: z.literal("tool"),
  tool: z.string().min(1),
  tool_version: Semver,
});

/** The ID a host program gave a coach: a lowercase UUID. It grants no access (D255). */
const CoachId = z
  .string()
  .regex(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/, "lowercase UUID");

/** A human coach, as an actor and as an author. New in 2.1.3 (D255). */
const CoachActor = z.strictObject({
  author_type: z.literal("coach"),
  coach: z.string().min(1),
  coach_id: CoachId,
});

/**
 * Checks who made a change: the athlete, an agent, a tool, or a coach, chosen by `author_type`. A
 * coach has a name in `coach` and an ID in `coach_id`: a lowercase UUID from the host program that
 * accepted the change. Revisions use it in `changed_by`, deletions in `deleted_by`, and prediction
 * result links in `created_by`.
 */
export const RecordActor = z.discriminatedUnion("author_type", [
  AthleteActor,
  AgentActor,
  ToolActor,
  CoachActor,
]);

/**
 * Checks an agent as the author of a record: an {@link AgentActor} plus the name of the model it
 * used in `model`. `model_version` is optional.
 */
export const AgentAuthor = AgentActor.extend({
  model: z.string().min(1),
  model_version: z.string().min(1).optional(),
});

/**
 * Checks a tool as the author of a record: a {@link ToolActor} plus `calculation_version`. That
 * field names the calculation the tool ran and its version, such as `prediction-grade-v1`.
 */
export const ToolAuthor = ToolActor.extend({
  calculation_version: z.string().min(1),
});

/**
 * Checks who wrote an authored record: the athlete, an agent with its model, a tool with its
 * calculation, or a coach. `author_type` selects the shape. Authored records hold it in
 * `authorship.author`.
 */
export const AuthoredRecordAuthor = z.discriminatedUnion("author_type", [
  AthleteActor,
  AgentAuthor,
  ToolAuthor,
  CoachActor,
]);

/** The record types a coach may author and change (D255, 3.0.0 spec section 4.12). */
const COACH_RECORD_TYPES: readonly string[] = [
  "coaching_note",
  "training_plan",
  "planned_session",
  "approval",
  "intensity_reference",
  "event",
  "nutrition_target",
];

/** Where a record, revision, or deletion names an actor or author. */
const ACTOR_PATHS: ReadonlyArray<readonly string[]> = [
  ["changed_by"],
  ["deleted_by"],
  ["data", "authorship", "author"],
  ["data", "created_by"],
];

/** The actor paths of `value` that name a coach. */
function coachPaths(value: unknown): Array<readonly string[]> {
  return ACTOR_PATHS.filter((path) => {
    let current: unknown = value;
    for (const key of path) {
      if (typeof current !== "object" || current === null) {
        return false;
      }
      current = (current as Record<string, unknown>)[key];
    }
    return (
      typeof current === "object" &&
      current !== null &&
      (current as { author_type?: unknown }).author_type === "coach"
    );
  });
}

/** A coach may write only the record types in `COACH_RECORD_TYPES`. */
function addCoachRecordTypeIssues(recordType: string, value: unknown, context: z.RefinementCtx): void {
  if (COACH_RECORD_TYPES.includes(recordType)) {
    return;
  }
  for (const path of coachPaths(value)) {
    context.addIssue({
      code: "custom",
      path: [...path],
      message: `A coach may write only coaching_note, training_plan, planned_session, approval, intensity_reference, event, and nutrition_target records, not ${recordType}`,
    });
  }
}

/**
 * Where an authored record stands: `draft`, `active`, `completed`, `superseded`, or `cancelled`. A
 * `draft` is still being decided, and `superseded` means a newer version replaces it.
 */
export const AuthoredRecordStatus = z.enum([
  "draft",
  "active",
  "completed",
  "superseded",
  "cancelled",
]);

/**
 * Checks the `authorship` of an authored record: who wrote it, when, which record revisions it
 * used, its content version, and its status. Every authored record type has it except
 * `prediction_result_link`, which uses `created_by`.
 */
export const AuthoredRecordMetadata = z.strictObject({
  author: AuthoredRecordAuthor,
  authored_at: UtcTimestamp,
  evidence: z.array(EvidenceReference),
  content_version: z.number().int().positive(),
  status: AuthoredRecordStatus,
});

/**
 * Why a value the source could have given is absent: `not_provided_by_source`,
 * `not_exposed_by_route`, or `not_applicable`. `not_exposed_by_route` means the import route does
 * not carry the value, though the source may have it.
 */
export const MissingReason = z.enum([
  "not_provided_by_source",
  "not_exposed_by_route",
  "not_applicable",
]);

/**
 * How the time text a source wrote was read as an instant. `source_instant` is an exact instant,
 * and `source_offset_timestamp` is a time with a UTC offset.
 * `source_local_timestamp_with_documented_offset` is a local time placed by a documented offset,
 * and `reconstructed_from_series_start` is worked out from the series start time.
 */
export const InputTimestampBasis = z.enum([
  "source_instant",
  "source_offset_timestamp",
  "source_local_timestamp_with_documented_offset",
  "reconstructed_from_series_start",
]);

/**
 * What a UTC offset written by a source means. It is the documented recording offset, a provider
 * cycle's offset, the offset the import route printed the time in, or `meaning_not_documented`.
 */
export const UtcOffsetMeaning = z.enum([
  "documented_recording_offset",
  "provider_cycle_offset",
  "route_rendering_offset",
  "meaning_not_documented",
]);

/**
 * What a time zone name written by a source means. The only value,
 * `apple_health_object_creation_time_zone`, is Apple Health's `HKTimeZone`: the user's time zone
 * when the object was created.
 */
export const SourceTimeZoneMeaning = z.enum([
  "apple_health_object_creation_time_zone",
]);

/**
 * Checks the time text a source wrote, and how it was read. Give the time text or a reason it is
 * missing, never both, and the same for the UTC offset. Time text needs `timestamp_basis`, offset
 * text needs `utc_offset_meaning`, and `source_time_zone` needs its meaning.
 */
export const InputTimestampReceipt = z
  .strictObject({
    timestamp_text: z.string().min(1).optional(),
    utc_offset_text: z.string().min(1).optional(),
    utc_offset_meaning: UtcOffsetMeaning.optional(),
    source_time_zone: z.string().min(1).optional(),
    source_time_zone_meaning: SourceTimeZoneMeaning.optional(),
    timestamp_basis: InputTimestampBasis.optional(),
    timestamp_missing_reason: MissingReason.optional(),
    utc_offset_missing_reason: MissingReason.optional(),
  })
  .superRefine((value, context) => {
    if (value.timestamp_text === undefined && value.timestamp_missing_reason === undefined) {
      context.addIssue({
        code: "custom",
        path: ["timestamp_missing_reason"],
        message: "A missing input timestamp needs a reason",
      });
    }
    if (value.timestamp_text !== undefined && value.timestamp_missing_reason !== undefined) {
      context.addIssue({
        code: "custom",
        path: ["timestamp_missing_reason"],
        message: "An available input timestamp cannot also be marked missing",
      });
    }
    if (value.timestamp_text !== undefined && value.timestamp_basis === undefined) {
      context.addIssue({
        code: "custom",
        path: ["timestamp_basis"],
        message: "An input timestamp needs its documented basis",
      });
    }
    if (value.utc_offset_text === undefined && value.utc_offset_missing_reason === undefined) {
      context.addIssue({
        code: "custom",
        path: ["utc_offset_missing_reason"],
        message: "A missing input UTC offset needs a reason",
      });
    }
    if (value.utc_offset_text !== undefined && value.utc_offset_missing_reason !== undefined) {
      context.addIssue({
        code: "custom",
        path: ["utc_offset_missing_reason"],
        message: "An available input UTC offset cannot also be marked missing",
      });
    }
    if (value.utc_offset_text !== undefined && value.utc_offset_meaning === undefined) {
      context.addIssue({
        code: "custom",
        path: ["utc_offset_meaning"],
        message: "An input UTC offset needs its documented meaning",
      });
    }
    if (value.utc_offset_text === undefined && value.utc_offset_meaning !== undefined) {
      context.addIssue({
        code: "custom",
        path: ["utc_offset_meaning"],
        message: "UTC offset meaning requires UTC offset text",
      });
    }
    if (
      (value.source_time_zone === undefined) !==
      (value.source_time_zone_meaning === undefined)
    ) {
      context.addIssue({
        code: "custom",
        path: ["source_time_zone_meaning"],
        message:
          "A source timezone and its documented meaning must be provided together",
      });
    }
  });

/**
 * Which time a measured record's `received_at` holds, such as the provider's own time or the import
 * time. The values are `provider_supplied`, `connector_received_time`, `file_modified_time`,
 * `import_time`, and `local_write_time`.
 */
export const ReceivedAtBasis = z.enum([
  "provider_supplied",
  "connector_received_time",
  "file_modified_time",
  "import_time",
  "local_write_time",
]);

/**
 * A kind of period a provider assigns values to, such as a WHOOP physiological cycle or an Oura
 * sleep day. These periods are kept apart from calendar days.
 */
export const ProviderReportingPeriodType = z.enum([
  "whoop_physiological_cycle",
  "oura_activity_day",
  "oura_sleep_day",
  "oura_calendar_day",
  "oura_day_unspecified",
  "apple_activity_summary_day",
]);

/**
 * Checks a period a provider assigned a value to, such as a WHOOP cycle or an Oura day. It needs a
 * provider period ID, a provider date, or a start time, and it cannot end before it starts. Offset
 * text needs its meaning.
 */
export const ProviderReportingPeriod = z
  .strictObject({
    period_type: ProviderReportingPeriodType,
    provider_period_id: z.string().min(1).optional(),
    provider_date: CalendarDate.optional(),
    start_at: UtcTimestamp.optional(),
    end_at: UtcTimestamp.optional(),
    input_start_timestamp: InputTimestampReceipt.optional(),
    input_end_timestamp: InputTimestampReceipt.optional(),
    timezone_offset_text: z.string().min(1).optional(),
    timezone_offset_meaning: UtcOffsetMeaning.optional(),
    timezone_offset_missing_reason: MissingReason.optional(),
  })
  .superRefine((value, context) => {
    if (
      value.provider_period_id === undefined &&
      value.provider_date === undefined &&
      value.start_at === undefined
    ) {
      context.addIssue({
        code: "custom",
        message: "A provider reporting period needs an ID, date, or start instant",
      });
    }
    if (
      value.start_at !== undefined &&
      value.end_at !== undefined &&
      Date.parse(value.end_at) < Date.parse(value.start_at)
    ) {
      context.addIssue({
        code: "custom",
        path: ["end_at"],
        message: "Provider reporting period end cannot precede its start",
      });
    }
    if (
      value.timezone_offset_text !== undefined &&
      value.timezone_offset_meaning === undefined
    ) {
      context.addIssue({
        code: "custom",
        path: ["timezone_offset_meaning"],
        message: "A provider UTC offset needs its documented meaning",
      });
    }
    if (
      value.timezone_offset_text !== undefined &&
      value.timezone_offset_missing_reason !== undefined
    ) {
      context.addIssue({
        code: "custom",
        path: ["timezone_offset_missing_reason"],
        message: "An available provider UTC offset cannot also be marked missing",
      });
    }
  });

const sourceValueFields = {
  standard_value: z.number(),
  standard_unit: z.string().min(1),
  input_value: z.number().optional(),
  input_unit: z.string().min(1).optional(),
  input_value_missing_reason: MissingReason.optional(),
  input_unit_missing_reason: MissingReason.optional(),
} as const;

function validateSourceValue(
  value: {
    input_value?: number | undefined;
    input_unit?: string | undefined;
    input_value_missing_reason?: z.infer<typeof MissingReason> | undefined;
    input_unit_missing_reason?: z.infer<typeof MissingReason> | undefined;
  },
  context: z.RefinementCtx,
): void {
  if ((value.input_value === undefined) === (value.input_value_missing_reason === undefined)) {
    context.addIssue({
      code: "custom",
      path: ["input_value_missing_reason"],
      message: "Provide the input value or one missing reason",
    });
  }
  if ((value.input_unit === undefined) === (value.input_unit_missing_reason === undefined)) {
    context.addIssue({
      code: "custom",
      path: ["input_unit_missing_reason"],
      message: "Provide the input unit or one missing reason",
    });
  }
}

/**
 * Checks a measured value in its standard unit, with the value and unit the source wrote. Give
 * `input_value` or `input_value_missing_reason`, exactly one, and the same for `input_unit`.
 */
export const SourceValue = z
  .strictObject(sourceValueFields)
  .superRefine((value, context) => {
    validateSourceValue(value, context);
  });

/**
 * Checks a total a source reported, such as a workout's distance or average power, named in
 * `summary_type`. It has the fields and rules of {@link SourceValue}.
 */
export const SourceReportedSummary = z
  .strictObject({
    ...sourceValueFields,
    summary_type: z.string().min(1),
  })
  .superRefine((value, context) => {
    validateSourceValue(value, context);
  });

/**
 * Checks the values a source sent that have no typed field, kept under the names they arrived with.
 * Each name is text that is not empty, and each value is any JSON value.
 */
export const SuppliedFields = z.record(z.string().min(1), z.json());

/**
 * How a measured record's value was stored, such as the provider's own number, calculated on
 * import, or entered by hand. Records hold it in `field_basis.value`. `hrv_mean_rmssd` and
 * `provider_documented_rmssd` mark a heart rate variability value documented as RMSSD
 * (D185, D187, D192).
 */
export const ValueBasis = z.enum([
  "provider_or_aggregator",
  "provider",
  "hrv_mean_rmssd",
  "provider_documented_rmssd",
  "calculated_on_import",
  "entered_by_hand",
]);

// ---- 3.0.0: shared training shapes (spec section 4.1, D295, D296) --------

/**
 * What the body is doing, such as `running` or `rowing`. `functional_fitness` is mixed training
 * such as high-intensity interval training, and a ski erg workout is `cross_country_skiing`.
 * Workouts, planned sessions and blocks, intensity references, event segments, and athlete
 * preferences use it.
 */
export const Sport = z.enum([
  "running",
  "walking",
  "cycling",
  "swimming",
  "rowing",
  "cross_country_skiing",
  "strength",
  "functional_fitness",
  "other",
]);

/**
 * The machine that produced the numbers, such as `treadmill` or `rowing_machine`. `none` means no
 * machine, and `unknown` means the source did not say, so it never matches a threshold
 * automatically. Wherever a `sport` is present, `machine` is required.
 */
export const Machine = z.enum([
  "none",
  "treadmill",
  "stationary_bike",
  "air_bike",
  "rowing_machine",
  "ski_erg",
  "other",
  "unknown",
]);

/**
 * Checks who made a machine and which model it is, in `manufacturer` and `model`. At least one of
 * the two is required.
 */
export const MachineDetails = z
  .strictObject({
    manufacturer: z.string().min(1).optional(),
    model: z.string().min(1).optional(),
  })
  .refine((value) => value.manufacturer !== undefined || value.model !== undefined, {
    message: "machine_details needs a manufacturer, a model, or both",
  });

/**
 * Checks the surroundings: altitude, temperature, humidity, and whether it was indoors. At least
 * one field is required. It says nothing about the athlete.
 */
export const Environment = z
  .strictObject({
    altitude_m: z.number().optional(),
    temperature_c: z.number().optional(),
    humidity_pct: z.number().min(0).max(100).optional(),
    indoor: z.boolean().optional(),
  })
  .refine((value) => Object.keys(value).length > 0, {
    message: "environment needs at least one of altitude_m, temperature_c, humidity_pct, or indoor",
  });

/**
 * Checks how much was already done since the start of a session or event: time, distance, work, or
 * work above a threshold. At least one amount is required, and `work_above_threshold_kj` needs
 * `threshold_reference`. Intensity references, planned blocks, and an event's key efforts use it.
 */
export const After = z
  .strictObject({
    time_s: z.number().nonnegative().optional(),
    distance_m: z.number().nonnegative().optional(),
    work_kj: z.number().nonnegative().optional(),
    work_above_threshold_kj: z.number().nonnegative().optional(),
    threshold_reference: EvidenceReference.optional(),
  })
  .superRefine((value, context) => {
    const measured = [value.time_s, value.distance_m, value.work_kj, value.work_above_threshold_kj];
    if (measured.every((item) => item === undefined)) {
      context.addIssue({
        code: "custom",
        message: "after needs at least one of time_s, distance_m, work_kj, or work_above_threshold_kj",
      });
    }
    if (value.work_above_threshold_kj !== undefined && value.threshold_reference === undefined) {
      context.addIssue({
        code: "custom",
        path: ["threshold_reference"],
        message: "work_above_threshold_kj needs threshold_reference, the threshold the work is counted above",
      });
    }
    if (value.threshold_reference !== undefined && value.work_above_threshold_kj === undefined) {
      context.addIssue({
        code: "custom",
        path: ["threshold_reference"],
        message: "threshold_reference is used only with work_above_threshold_kj",
      });
    }
  });

function addSportNeedsMachineIssues(
  value: { sport?: unknown; machine?: unknown; machine_details?: unknown },
  context: z.RefinementCtx,
): void {
  if (value.sport !== undefined && value.machine === undefined) {
    context.addIssue({
      code: "custom",
      path: ["machine"],
      message: "machine is required wherever sport is present; use unknown when the source did not say",
    });
  }
  if (value.machine_details !== undefined && value.machine === undefined) {
    context.addIssue({ code: "custom", path: ["machine"], message: "machine_details needs machine" });
  }
}

const INTENSITY_UNITS = {
  threshold_power: "W",
  threshold_heart_rate: "bpm",
  threshold_speed: "m/s",
  maximum_heart_rate: "bpm",
  one_rep_max: "kg",
  work_capacity_above_threshold: "kJ",
  peak_power: "W",
  time_to_exhaustion: "s",
  aerobic_threshold_heart_rate: "bpm",
  aerobic_threshold_power: "W",
  aerobic_threshold_speed: "m/s",
  distance_capacity_above_threshold: "m",
} as const;

/**
 * What an intensity reference holds, such as `threshold_power`, `maximum_heart_rate`, or
 * `one_rep_max`. Each quantity has one unit, such as `W`, `bpm`, or `kg`. A percent target in
 * {@link PlannedTarget} names one in `relative_to`.
 */
export const IntensityQuantity = z.enum(
  Object.keys(INTENSITY_UNITS) as [keyof typeof INTENSITY_UNITS, ...Array<keyof typeof INTENSITY_UNITS>],
);

/**
 * Where a workout's `activity_type` came from. `aggregator_normalized` means a service that passed
 * the data on chose the word, and `provider_label` means the writer named it (D185, D187, D192).
 */
export const ActivityTypeBasis = z.enum(["aggregator_normalized", "provider_label"]);

/**
 * Checks how the software stored some values of a measured record: its activity type, value, route
 * summaries, or machine. The software writes it, and the source never sends it (D185, D187).
 */
export const FieldBasis = z.strictObject({
  activity_type: ActivityTypeBasis.optional(),
  value: ValueBasis.optional(),
  route_summaries: z.literal("calculated_on_import").optional(),
  /** How a workout's machine was filled. New in 3.0.0 (D297). */
  machine: z.enum(["source", "athlete", "preference_default", "assumed"]).optional(),
});

/** The TypeScript type of a value parsed by {@link FieldBasis}. */
export type FieldBasisT = z.infer<typeof FieldBasis>;

const measuredRecordFields = {
  source_id: RecordId,
  provider_record_id: z.string().min(1).optional(),
  provider_reporting_periods: z.array(ProviderReportingPeriod).optional(),
  received_at: UtcTimestamp,
  received_at_basis: ReceivedAtBasis,
  supplied_fields: SuppliedFields.optional(),
  field_basis: FieldBasis.optional(),
} as const;

/**
 * Checks one heart rate reading during a workout: `bpm`, timed by `offset_ms`, the milliseconds
 * since the workout's `start_at`. {@link WorkoutSessionData} lists them in `heart_rate_samples`.
 */
export const HeartRateSample = z.strictObject({
  offset_ms: z.number().int().nonnegative(),
  bpm: z.number().positive(),
});

/**
 * Checks one set of a strength exercise: the repetitions and the load, with the load's unit as
 * written. With `load_basis` set to `per_implement`, `weight` is each implement's load and
 * `implement_count` is required. {@link WorkoutSessionData} lists sets in `sets`.
 */
export const StrengthSet = z
  .strictObject({
    reps: z.number().positive(),
    weight: z.number().positive(),
    weight_unit: z.string().min(1),
    /** The exercise, such as `back squat`. */
    movement: z.string().min(1).optional(),
    /** What `weight` measures: the whole load, or each implement's load (D239). */
    load_basis: z.enum(["total", "per_implement"]).optional(),
    /** How many implements carried `weight` each. Only with `per_implement`. */
    implement_count: z.number().int().positive().optional(),
  })
  .superRefine((value, context) => {
    const perImplement = value.load_basis === "per_implement";
    if (perImplement && value.implement_count === undefined) {
      context.addIssue({
        code: "custom",
        path: ["implement_count"],
        message: "A per-implement load needs implement_count",
      });
    }
    if (!perImplement && value.implement_count !== undefined) {
      context.addIssue({
        code: "custom",
        path: ["implement_count"],
        message: "implement_count is used only with a per_implement load_basis",
      });
    }
  });

/**
 * Checks one point on a workout's route: a latitude, a longitude, and the UTC time the athlete was
 * there. {@link WorkoutSessionData} lists them in `route`.
 */
export const RoutePoint = z.strictObject({
  recorded_at: UtcTimestamp,
  latitude_deg: z.number().gte(-90).lte(90),
  longitude_deg: z.number().gte(-180).lte(180),
  /** The time the source wrote, including its UTC offset. `recorded_at` is that instant in UTC. */
  input_timestamp: InputTimestampReceipt.optional(),
  supplied_fields: SuppliedFields.optional(),
});

/**
 * Checks the minutes in each sleep stage, keyed by stage name, such as `light`, `deep`, or `rem`.
 * Each value is zero or more.
 */
export const SleepStageMinutes = z.record(z.string().min(1), z.number().nonnegative());

function isIanaTimeZone(value: string): boolean {
  try {
    new Intl.DateTimeFormat("en-US", { timeZone: value }).format();
    return true;
  } catch {
    return false;
  }
}

/** A list of nonempty text in which each item appears once (D371). */
function onceEachList(field: string) {
  return z
    .array(z.string().min(1))
    .superRefine((items, context) => {
      if (items.length === 0) {
        context.addIssue({ code: "custom", message: `${field} needs at least one item when present` });
      }
      const seen = new Set<string>();
      for (const item of items) {
        if (seen.has(item)) {
          context.addIssue({ code: "custom", message: `${field} names ${item} twice` });
        }
        seen.add(item);
      }
    })
    .optional();
}

/** Where the athlete can use a piece of equipment: `home`, `gym`, `work`, or `outdoors`. New in 3.3.0. */
export const EquipmentPlace = z.enum(["home", "gym", "work", "outdoors"]);

/** Checks one piece of equipment the athlete has or can use. New in 3.3.0 (D371). */
export const EquipmentItem = z.strictObject({
  name: z.string().min(1),
  detail: z.string().min(1).optional(),
  place: EquipmentPlace.optional(),
});

/** A day of the week, from `monday` to `sunday`. New in 3.3.0. */
export const Weekday = z.enum(["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]);

/**
 * Checks when the athlete can train: days a week (1 to 7), how long a session can last in seconds,
 * preferred days, and a note. It needs at least one of them. New in 3.3.0 (D371).
 */
export const TrainingSchedule = z
  .strictObject({
    days_per_week: z.number().int().min(1).max(7).optional(),
    session_duration_s: z.number().positive().optional(),
    preferred_days: z.array(Weekday).optional(),
    note: z.string().min(1).optional(),
  })
  .superRefine((value, context) => {
    if (Object.keys(value).length === 0) {
      context.addIssue({
        code: "custom",
        message: "training_schedule needs at least one of days_per_week, session_duration_s, preferred_days, or note",
      });
    }
    const days = value.preferred_days;
    if (days !== undefined) {
      if (days.length === 0) {
        context.addIssue({ code: "custom", path: ["preferred_days"], message: "preferred_days needs at least one item when present" });
      }
      const seen = new Set<string>();
      for (const day of days) {
        if (seen.has(day)) {
          context.addIssue({ code: "custom", path: ["preferred_days"], message: `preferred_days names ${day} twice` });
        }
        seen.add(day);
      }
    }
  });

/**
 * Checks what the athlete eats and the foods they must or want to avoid: diets, food allergies,
 * food intolerances, and foods avoided. Each is a list of nonempty text, each item once. It needs at
 * least one of them. New in 3.3.0 (D371).
 */
export const NutritionNeeds = z
  .strictObject({
    diets: onceEachList("diets"),
    food_allergies: onceEachList("food_allergies"),
    food_intolerances: onceEachList("food_intolerances"),
    foods_avoided: onceEachList("foods_avoided"),
  })
  .superRefine((value, context) => {
    if (Object.keys(value).length === 0) {
      context.addIssue({
        code: "custom",
        message: "nutrition needs at least one of diets, food_allergies, food_intolerances, or foods_avoided",
      });
    }
  });

/**
 * Checks the `data` of an `athlete_profile` record: the athlete's name, birth year, sex, display
 * units, time zone, preferences, equipment, training schedule, and food needs. Every field is
 * optional. `preferences` needs at least one preference and names each sport once. `equipment`
 * needs at least one item and cannot list the same item at the same place twice.
 */
export const AthleteProfileData = z.strictObject({
  name: z.string().min(1).optional(),
  birth_year: z.number().int().min(1900).max(2100).optional(),
  sex: z.enum(["male", "female"]).optional(),
  display_units: z.enum(["metric", "imperial"]).optional(),
  default_time_zone: z
    .string()
    .min(1)
    .refine(isIanaTimeZone, "IANA timezone")
    .optional()
    .describe("IANA timezone for calendar calculations"),
  /** The athlete's own preferences. New in 3.0.0 (D297). */
  preferences: z
    .strictObject({
      main_sports: z.array(Sport).optional(),
      machine_defaults: z
        .array(z.strictObject({ sport: Sport, machine: Machine, machine_details: MachineDetails.optional() }))
        .optional(),
      follow_up_questions: z.enum(["ask_all", "ask_required_only", "ask_none"]).optional(),
      communication: z.string().min(1).optional(),
    })
    .superRefine((value, context) => {
      if (Object.keys(value).length === 0) {
        context.addIssue({ code: "custom", message: "preferences needs at least one preference" });
      }
      const defaults = new Set<string>();
      for (const item of value.machine_defaults ?? []) {
        if (defaults.has(item.sport)) {
          context.addIssue({
            code: "custom",
            path: ["machine_defaults"],
            message: `machine_defaults names ${item.sport} twice`,
          });
        }
        defaults.add(item.sport);
      }
      const sports = new Set<string>();
      for (const sport of value.main_sports ?? []) {
        if (sports.has(sport)) {
          context.addIssue({ code: "custom", path: ["main_sports"], message: `main_sports names ${sport} twice` });
        }
        sports.add(sport);
      }
    })
    .optional(),
  /** The equipment the athlete has or can use. New in 3.3.0 (D371). */
  equipment: z
    .array(EquipmentItem)
    .superRefine((items, context) => {
      if (items.length === 0) {
        context.addIssue({ code: "custom", message: "equipment needs at least one item when present" });
      }
      const seen = new Set<string>();
      for (const item of items) {
        const key = `${item.name}\u0000${item.place ?? ""}`;
        if (seen.has(key)) {
          const at = item.place === undefined ? "" : ` at ${item.place}`;
          context.addIssue({ code: "custom", message: `equipment names ${item.name}${at} twice` });
        }
        seen.add(key);
      }
    })
    .optional(),
  /** When the athlete can train. New in 3.3.0 (D371). */
  training_schedule: TrainingSchedule.optional(),
  /** What the athlete eats, and the foods they must or want to avoid. New in 3.3.0 (D371). */
  nutrition: NutritionNeeds.optional(),
});

/**
 * The kind of route a source's data came by: `wearable`, `export_file`, `connector`, or `manual`. A
 * `manual` source holds values a person typed in, and it does not claim that a device measured
 * them.
 */
export const SourceType = z.enum(["wearable", "export_file", "connector", "manual"]);

/**
 * Checks the `data` of a `source` record: where measured records came from, as the writer in
 * `data_writer` and the route in `data_route`. Every measured record names its source record in
 * `source_id`.
 */
export const SourceData = z.strictObject({
  source_type: SourceType,
  data_writer: z.string().min(1),
  data_route: z.string().min(1),
  vendor: z.string().min(1).optional(),
  sensor_type: z.string().min(1).optional(),
  detail: z.string().min(1).optional(),
  supplied_fields: SuppliedFields.optional(),
});

/**
 * Checks the `data` of a `source_device` record: a device behind a source's data, with its name,
 * maker, and model as the source gave them. `source_id` names the source the device wrote data
 * under.
 */
export const SourceDeviceData = z.strictObject({
  source_id: RecordId,
  name: z.string().min(1).optional(),
  manufacturer: z.string().min(1).optional(),
  model: z.string().min(1).optional(),
  hardware: z.string().min(1).optional(),
  serial_number: z.string().min(1).optional(),
  coverage_start_date: CalendarDate.optional(),
  coverage_end_date: CalendarDate.optional(),
  accepted_record_count: z.number().int().nonnegative().optional(),
});

/**
 * The standard unit of each point measurement quantity, such as `ms` for `hrv_rmssd` and `kg` for
 * `body_weight`. A `point_measurement` value must use this unit in `standard_unit`. `hrv_rmssd` and
 * `hrv_sdnn` are different statistics, so they are never compared or combined.
 */
export const POINT_MEASUREMENT_UNITS = {
  hrv_rmssd: "ms",
  hrv_sdnn: "ms",
  resting_heart_rate: "bpm",
  body_weight: "kg",
  respiratory_rate: "brpm",
  vo2_max: "ml/kg/min",
  hr_recovery: "bpm",
  walking_heart_rate: "bpm",
  oxygen_saturation: "%",
  body_temperature: "°C",
  skin_temperature: "°C",
  wrist_temperature_sleeping: "°C",
  temperature_deviation: "°C",
  height: "cm",
  lean_body_mass: "kg",
  body_fat_percentage: "%",
  blood_pressure_systolic: "mmHg",
  blood_pressure_diastolic: "mmHg",
} as const;

/**
 * The name of a point measurement quantity, such as `"resting_heart_rate"`: a key of
 * {@link POINT_MEASUREMENT_UNITS}.
 */
export type PointMeasurementType = keyof typeof POINT_MEASUREMENT_UNITS;

/**
 * Checks a point measurement quantity name, such as `resting_heart_rate` or `hrv_rmssd`. The names
 * are the keys of {@link POINT_MEASUREMENT_UNITS}.
 */
export const PointMeasurementTypeSchema = z.enum(
  Object.keys(POINT_MEASUREMENT_UNITS) as [PointMeasurementType, ...PointMeasurementType[]],
);

/**
 * The standard unit of each measurement sample quantity, such as `bpm` for `heart_rate` and `m` for
 * `distance_cycling`. A `measurement_sample` value must use this unit in `standard_unit`.
 */
export const SERIES_QUANTITY_UNITS = {
  heart_rate: "bpm",
  hrv_beats: "ms",
  ecg_beats: "ms",
  hrv_sdnn: "ms",
  respiratory_rate: "brpm",
  oxygen_saturation: "%",
  steps: "count",
  active_energy: "kcal",
  distance_walking_running: "m",
  distance_cycling: "m",
  distance_swimming: "m",
  running_speed: "m/s",
  running_power: "W",
  running_stride_length: "m",
  running_vertical_oscillation: "cm",
  running_ground_contact_time: "ms",
  physical_effort: "MET",
  basal_energy: "kcal",
  exercise_time: "min",
  flights_climbed: "count",
  walking_speed: "m/s",
  walking_step_length: "m",
  walking_asymmetry_percentage: "%",
  time_in_daylight: "min",
} as const;

/**
 * The name of a measurement sample quantity, such as `"heart_rate"`: a key of
 * {@link SERIES_QUANTITY_UNITS}.
 */
export type SeriesQuantity = keyof typeof SERIES_QUANTITY_UNITS;

/**
 * Checks a measurement sample quantity name, such as `heart_rate` or `steps`. The names are the
 * keys of {@link SERIES_QUANTITY_UNITS}.
 */
export const SeriesQuantitySchema = z.enum(
  Object.keys(SERIES_QUANTITY_UNITS) as [SeriesQuantity, ...SeriesQuantity[]],
);

/**
 * Checks how the software calculated a point measurement from other data, such as RMSSD from the
 * time between heartbeats. {@link PointMeasurementData} lists these in `calculations`.
 */
export const PointMeasurementCalculation = z.strictObject({
  from_quantity: z.string().min(1),
  method: z.string().min(1),
  calculation_version: z.string().min(1),
  window_s: z.number().positive().optional(),
  usable_sample_count: z.number().int().positive().optional(),
  dropped_sample_count: z.number().int().nonnegative().optional(),
  signal_quality: z.number().nonnegative().optional(),
  input_records: z.array(EvidenceReference),
});

/**
 * Checks the `data` of a `point_measurement` record: one measured value, such as resting heart rate
 * or body weight. It is measured data, so it must name its source in `source_id`. Its unit must
 * match {@link POINT_MEASUREMENT_UNITS}, and only `temperature_deviation` may be zero or below.
 */
export const PointMeasurementData = z
  .strictObject({
    ...measuredRecordFields,
    quantity: PointMeasurementTypeSchema,
    recorded_at: UtcTimestamp.optional(),
    input_timestamp: InputTimestampReceipt,
    value: SourceValue,
    calculations: z.array(PointMeasurementCalculation).optional(),
  })
  .superRefine((value, context) => {
    const expectedUnit = POINT_MEASUREMENT_UNITS[value.quantity];
    if (value.value.standard_unit !== expectedUnit) {
      context.addIssue({
        code: "custom",
        path: ["value", "standard_unit"],
        message: `${value.quantity} uses ${expectedUnit}`,
      });
    }
    if (value.quantity !== "temperature_deviation" && value.value.standard_value <= 0) {
      context.addIssue({
        code: "custom",
        path: ["value", "standard_value"],
        message: `${value.quantity} must be positive`,
      });
    }
  });

/**
 * Checks the `data` of a `measurement_sample` record: one reading in a dense series, such as one
 * heart rate reading. It is measured data, so it must name its source in `source_id`. Its unit must
 * match {@link SERIES_QUANTITY_UNITS}.
 */
export const MeasurementSampleData = z
  .strictObject({
    ...measuredRecordFields,
    quantity: SeriesQuantitySchema,
    recorded_at: UtcTimestamp,
    input_timestamp: InputTimestampReceipt,
    value: SourceValue,
    duration_ms: z.number().int().nonnegative().optional(),
    timestamp_base_text: z.string().min(1).optional(),
    timestamp_reconstruction_method: z.string().min(1).optional(),
  })
  .superRefine((value, context) => {
    const expectedUnit = SERIES_QUANTITY_UNITS[value.quantity];
    if (value.value.standard_unit !== expectedUnit) {
      context.addIssue({
        code: "custom",
        path: ["value", "standard_unit"],
        message: `${value.quantity} uses ${expectedUnit}`,
      });
    }
    const reconstructed =
      value.input_timestamp.timestamp_basis === "reconstructed_from_series_start";
    if (
      reconstructed !==
      (value.timestamp_base_text !== undefined &&
        value.timestamp_reconstruction_method !== undefined)
    ) {
      context.addIssue({
        code: "custom",
        path: ["timestamp_reconstruction_method"],
        message:
          "A reconstructed timestamp needs its base and method, and other timestamps cannot claim them",
      });
    }
  });

/**
 * Checks the `data` of a `sleep_session` record: one sleep, with its start, end, and the totals the
 * source reported. It is measured data, so it must name its source in `source_id`. `end_at` cannot
 * be before `start_at`.
 */
export const SleepSessionData = z
  .strictObject({
    ...measuredRecordFields,
    start_at: UtcTimestamp,
    end_at: UtcTimestamp,
    input_start_timestamp: InputTimestampReceipt,
    input_end_timestamp: InputTimestampReceipt,
    source_reported_summaries: z.array(SourceReportedSummary),
    asleep_seconds: z.number().nonnegative().optional(),
    in_bed_seconds: z.number().nonnegative().optional(),
    interruptions: z.number().int().nonnegative().optional(),
    stage_minutes: SleepStageMinutes.optional(),
  })
  .refine((value) => Date.parse(value.end_at) >= Date.parse(value.start_at), {
    path: ["end_at"],
    message: "Sleep session end cannot precede its start",
  });

/**
 * Checks one part of a workout, such as a lap, with its own totals. {@link WorkoutSessionData}
 * lists them in `segments`.
 */
export const WorkoutSessionSegment = z.strictObject({
  label: z.string().min(1),
  start_offset_ms: z.number().int().nonnegative().optional(),
  end_offset_ms: z.number().int().nonnegative().optional(),
  source_reported_summaries: z.array(SourceReportedSummary),
});

/**
 * Checks the `data` of a `workout_session` record: one workout, with its start, end, and the totals
 * the source reported. It is measured data, so it must name its source in `source_id`. `machine` is
 * required with `sport`, and device totals such as `average_power` must use their standard units.
 */
export const WorkoutSessionData = z
  .strictObject({
    ...measuredRecordFields,
    start_at: UtcTimestamp,
    end_at: UtcTimestamp,
    input_start_timestamp: InputTimestampReceipt,
    input_end_timestamp: InputTimestampReceipt,
    activity_type: z.string().min(1).optional(),
    name: z.string().min(1).optional(),
    description: z.string().min(1).optional(),
    text_result: z.string().min(1).optional(),
    maximum_heart_rate_bpm: z.number().positive().optional(),
    resting_heart_rate_bpm: z.number().positive().optional(),
    heart_rate_samples: z.array(HeartRateSample).optional(),
    sets: z.array(StrengthSet).optional(),
    route: z.array(RoutePoint).optional(),
    source_reported_summaries: z.array(SourceReportedSummary),
    segments: z.array(WorkoutSessionSegment).optional(),
    /** What the body was doing, such as running or rowing. New in 3.0.0 (D295, D296, D307). */
    sport: Sport.optional(),
    machine: Machine.optional(),
    machine_details: MachineDetails.optional(),
    environment: Environment.optional(),
    original_file: z
      .strictObject({
        sha256: Sha256,
        format: z.enum(["fit", "gpx", "tcx", "apple_health_export", "other"]),
        byte_count: z.number().int().positive(),
        file_name: z.string().min(1).optional(),
        entry: z.string().min(1).optional(),
        scope: z.enum(["workout", "account_export"]),
      })
      .optional(),
  })
  .superRefine((value, context) => {
    if (Date.parse(value.end_at) < Date.parse(value.start_at)) {
      context.addIssue({ code: "custom", path: ["end_at"], message: "Workout session end cannot precede its start" });
    }
    addSportNeedsMachineIssues(value, context);
    if (value.field_basis?.machine !== undefined && value.machine === undefined) {
      context.addIssue({
        code: "custom",
        path: ["field_basis", "machine"],
        message: "field_basis.machine says how machine was filled, so it needs machine",
      });
    }
    addDeviceTotalIssues(value.source_reported_summaries, value.sport, ["source_reported_summaries"], context);
    (value.segments ?? []).forEach((segment, index) =>
      addDeviceTotalIssues(segment.source_reported_summaries, value.sport, ["segments", index, "source_reported_summaries"], context),
    );
  });

/** Standard names for device totals and their units (D304). */
const CADENCE_UNITS = ["rpm", "steps/min", "strokes/min"];
const DEVICE_TOTAL_UNITS: Record<string, readonly string[]> = {
  average_power: ["W"],
  max_power: ["W"],
  work: ["kJ"],
  average_cadence: CADENCE_UNITS,
  max_cadence: CADENCE_UNITS,
  average_speed: ["m/s"],
  max_speed: ["m/s"],
};

function cadenceUnit(sport: string | undefined): string | undefined {
  switch (sport) {
    case "cycling":
      return "rpm";
    case "running":
    case "walking":
      return "steps/min";
    case "rowing":
    case "swimming":
    case "cross_country_skiing":
      return "strokes/min";
    default:
      return undefined;
  }
}

function addDeviceTotalIssues(
  summaries: ReadonlyArray<{ summary_type: string; standard_unit: string }>,
  sport: string | undefined,
  path: Array<string | number>,
  context: z.RefinementCtx,
): void {
  summaries.forEach((summary, index) => {
    const units = DEVICE_TOTAL_UNITS[summary.summary_type];
    if (units === undefined) {
      return;
    }
    const at = [...path, index, "standard_unit"];
    if (!units.includes(summary.standard_unit)) {
      context.addIssue({ code: "custom", path: at, message: `${summary.summary_type} is written in ${units.join(" or ")}` });
    } else if (summary.summary_type.endsWith("_cadence")) {
      const expected = cadenceUnit(sport);
      if (expected !== undefined && summary.standard_unit !== expected) {
        context.addIssue({
          code: "custom",
          path: at,
          message: `${summary.summary_type} for ${sport} is written in ${expected}`,
        });
      }
    }
  });
}

/**
 * Checks a benchmark score: a time, repetitions, a load, mean power, a distance, or energy. At
 * least one field is required, and each value must be above zero.
 */
export const Score = z
  .strictObject({
    duration_s: z.number().positive().optional(),
    reps: z.number().int().positive().optional(),
    weight_kg: z.number().positive().optional(),
    power_w: z.number().positive().optional(),
    distance_m: z.number().positive().optional(),
    energy_kcal: z.number().positive().optional(),
  })
  .refine(
    (value) =>
      value.duration_s !== undefined ||
      value.reps !== undefined ||
      value.weight_kg !== undefined ||
      value.power_w !== undefined ||
      value.distance_m !== undefined ||
      value.energy_kcal !== undefined,
    { message: "A score needs duration_s, reps, weight_kg, power_w, distance_m, or energy_kcal" },
  );

/**
 * Checks one part of a benchmark result, such as one round, with its own score.
 * {@link BenchmarkResultData} lists them in `segments`.
 */
export const BenchmarkResultSegment = z.strictObject({
  label: z.string().min(1),
  score: Score.optional(),
});

/**
 * Checks the `data` of a `benchmark_result` record: the measured score of one attempt at a
 * benchmark. It is measured data, so it must name its source in `source_id`. A result the athlete
 * typed in uses a `manual` source.
 */
export const BenchmarkResultData = z.strictObject({
  ...measuredRecordFields,
  benchmark_definition_id: RecordId,
  recorded_at: UtcTimestamp,
  input_timestamp: InputTimestampReceipt,
  score: Score,
  input_score_text: z.string().min(1).optional(),
  scaling: z.enum(["rx", "scaled"]).optional(),
  workout_session_id: RecordId.optional(),
  segments: z.array(BenchmarkResultSegment).optional(),
});

/**
 * Checks the `data` of a `provider_summary` record: a total or duration a source reported, such as
 * Apple active energy. It is measured data, so it must name its source in `source_id`. It needs
 * `recorded_at` or at least one provider reporting period.
 */
export const ProviderSummaryData = z
  .strictObject({
    ...measuredRecordFields,
    summary_type: z.string().min(1),
    value: SourceValue,
    recorded_at: UtcTimestamp.optional(),
    input_timestamp: InputTimestampReceipt,
  })
  .refine(
    (value) =>
      value.recorded_at !== undefined ||
      (value.provider_reporting_periods !== undefined &&
        value.provider_reporting_periods.length > 0),
    {
      path: ["provider_reporting_periods"],
      message: "A provider summary needs an instant or a provider reporting period",
    },
  );

/**
 * Checks the `data` of a `provider_score` record: a composite score from a provider, such as
 * recovery, strain, or readiness. It is measured data, so it must name its source in `source_id`.
 * It needs `recorded_at` or at least one provider reporting period.
 */
export const ProviderScoreData = z
  .strictObject({
    ...measuredRecordFields,
    metric: z.string().min(1),
    value: SourceValue,
    scale: z.string().min(1),
    recorded_at: UtcTimestamp.optional(),
    input_timestamp: InputTimestampReceipt,
  })
  .refine(
    (value) =>
      value.recorded_at !== undefined ||
      (value.provider_reporting_periods !== undefined &&
        value.provider_reporting_periods.length > 0),
    {
      path: ["provider_reporting_periods"],
      message: "A provider score needs an instant or a provider reporting period",
    },
  );

/**
 * What an athlete report is about, such as `soreness`, `session_effort`, or `injury`. An `injury`
 * or `illness` report records what the athlete said, not a diagnosis.
 */
export const AthleteReportType = z.enum([
  "sleep_quality",
  "soreness",
  "stress",
  "mood",
  "energy",
  "note",
  "session_effort",
  "injury",
  "illness",
]);

/**
 * Checks the `data` of an `athlete_report` record: what the athlete said, such as sleep quality,
 * soreness, effort, or an injury. It is an athlete report, so it cannot name a source. A `rating`
 * needs `rating_scale`, and the injury fields are allowed only on `injury` or `illness` reports.
 */
export const AthleteReportData = z
  .strictObject({
    report_type: AthleteReportType,
    reported_at: UtcTimestamp,
    input_reported_at: InputTimestampReceipt,
    reported_via: z.enum(["text", "voice", "photo"]),
    rating: z.number().optional(),
    rating_scale: z.string().min(1).optional(),
    body_region: z.string().min(1).optional(),
    note: z.string().min(1).optional(),
    duration_seconds: z.number().positive().optional(),
    attachment_ids: z.array(RecordId).optional(),
    /** The workout this report describes (D238). */
    workout_session_id: RecordId.optional(),
    /** The fields from `side` to `first_report_id` hold injury and illness details. New in 3.0.0 (D310). */
    side: z.enum(["left", "right", "both"]).optional(),
    onset: z.enum(["sudden", "gradual"]).optional(),
    onset_date: CalendarDate.optional(),
    problem_status: z.enum(["new", "ongoing", "resolved"]).optional(),
    training_impact: z.enum(["full", "reduced", "none"]).optional(),
    first_report_id: RecordId.optional(),
  })
  .superRefine((value, context) => {
    if (value.rating !== undefined && value.rating_scale === undefined) {
      context.addIssue({ code: "custom", path: ["rating_scale"], message: "A rating needs its scale" });
    }
    if (value.report_type === "session_effort" && value.rating === undefined) {
      context.addIssue({ code: "custom", path: ["rating"], message: "A session effort report needs a rating" });
    }
    const problem = value.report_type === "injury" || value.report_type === "illness";
    for (const field of ["side", "onset", "onset_date", "problem_status", "training_impact", "first_report_id"] as const) {
      if (value[field] !== undefined && !problem) {
        context.addIssue({ code: "custom", path: [field], message: `${field} is used only on an injury or illness report` });
      }
    }
    if (value.report_type === "illness" && value.side !== undefined) {
      context.addIssue({ code: "custom", path: ["side"], message: "side is used only on an injury report" });
    }
  });

/** Checks one nutrient amount in a food or drink, such as its protein, with the amount's unit. */
export const ReportedNutrient = z.strictObject({
  nutrient_name: z.string().min(1),
  amount: z.number(),
  unit: z.string().min(1),
});

/**
 * Checks one food or drink, with any amount and nutrients given for it. Nutrition entries and
 * nutrition model interpretations list these.
 */
export const ReportedNutritionItem = z.strictObject({
  food_description: z.string().min(1),
  amount: z.number().optional(),
  amount_unit: z.string().min(1).optional(),
  nutrients: z.array(ReportedNutrient).optional(),
});

/**
 * Checks the `data` of a `nutrition_entry` record: what the athlete said they ate or drank, in
 * their own words. It is an athlete report, so it cannot name a source.
 */
export const NutritionEntryData = z.strictObject({
  reported_at: UtcTimestamp,
  input_reported_at: InputTimestampReceipt,
  reported_via: z.enum(["text", "voice", "photo"]),
  athlete_description: z.string().min(1),
  reported_items: z.array(ReportedNutritionItem),
  attachment_ids: z.array(RecordId).optional(),
});

/**
 * Checks the `data` of an `attachment` record: a file the athlete attached, such as a photo. It
 * holds the file's name, media type, size, and SHA-256 hash, and the bytes are kept outside the
 * data. It is an athlete report, so it cannot name a source.
 */
export const AttachmentData = z.strictObject({
  file_name: z.string().min(1),
  media_type: z.string().min(1),
  byte_count: z.number().int().nonnegative(),
  sha256: Sha256,
  description: z.string().min(1).optional(),
});

const authoredRecordFields = {
  authorship: AuthoredRecordMetadata,
} as const;

/**
 * Checks the `data` of a `benchmark_definition` record: a named test, and how its score is
 * measured. It is authored work. A `power`, `distance`, or `energy` score type needs
 * `score_duration_s`, and other score types cannot have it.
 */
export const BenchmarkDefinitionData = z
  .strictObject({
    ...authoredRecordFields,
    benchmark_key: z
      .string()
      .regex(/^[a-z0-9][a-z0-9_-]*$/, "lowercase key with hyphens or underscores"),
    benchmark_type: z.enum(["named_wod", "run", "hyrox", "lift", "custom"]),
    score_type: z.enum(["time", "reps", "load", "power", "distance", "energy"]),
    definition: z.string().min(1),
    tags: z.array(z.string().min(1)).optional(),
    /** How long a power, distance, or energy test lasts, in seconds. New in 3.0.0 (D304). */
    score_duration_s: z.number().positive().optional(),
  })
  .superRefine((value, context) => {
    const needs = value.score_type === "power" || value.score_type === "distance" || value.score_type === "energy";
    if (needs && value.score_duration_s === undefined) {
      context.addIssue({
        code: "custom",
        path: ["score_duration_s"],
        message: `A ${value.score_type} benchmark says how long it lasts in score_duration_s`,
      });
    }
    if (!needs && value.score_duration_s !== undefined) {
      context.addIssue({
        code: "custom",
        path: ["score_duration_s"],
        message: "score_duration_s is used only with power, distance, and energy",
      });
    }
  });

/** How sure the author of a prediction is: `low`, `moderate`, or `high`. */
export const Confidence = z.enum(["low", "moderate", "high"]);

/**
 * Checks the `data` of a `prediction` record: a predicted score for a benchmark, with a confidence
 * and the reasoning. It is authored work.
 */
export const PredictionData = z.strictObject({
  ...authoredRecordFields,
  benchmark_definition_id: RecordId,
  predicted_score: Score,
  predicted_range: z.strictObject({ low: Score, high: Score }).optional(),
  confidence: Confidence,
  reasoning: z.string().min(1),
});

/**
 * Checks the `data` of a `prediction_result_link` record: a link from an exact prediction revision
 * to an exact benchmark result revision. It is authored work, with its author in `created_by`
 * instead of `authorship`.
 */
export const PredictionResultLinkData = z.strictObject({
  prediction: EvidenceReference,
  benchmark_result: EvidenceReference,
  created_by: RecordActor,
  linked_at: UtcTimestamp,
  content_version: z.number().int().positive(),
  status: AuthoredRecordStatus,
});

/**
 * Checks the `data` of a `prediction_grade` record: a tool's grade of a prediction against its
 * actual result. It is authored work. It holds the signed error, the error as a percentage, and
 * copies of both scores.
 */
export const PredictionGradeData = z.strictObject({
  ...authoredRecordFields,
  prediction_result_link: EvidenceReference,
  signed_error: z.number(),
  absolute_error_percentage: z.number().nonnegative(),
  result_in_predicted_range: z.boolean(),
  predicted_score: Score,
  actual_score: Score,
});

/**
 * Checks one recorded reason that may explain why a prediction missed, with the record revision
 * that supports it. {@link PredictionErrorAnalysisData} lists them in `causes`.
 */
export const PredictionErrorCause = z.strictObject({
  evidence: EvidenceReference,
  explanation: z.string().min(1),
});

/**
 * Checks the `data` of a `prediction_error_analysis` record: why a graded prediction missed, with
 * evidence for each cause. It is authored work. With no causes, `unexplained` must be `true`.
 */
export const PredictionErrorAnalysisData = z
  .strictObject({
    ...authoredRecordFields,
    prediction_grade: EvidenceReference,
    error_direction: z.enum(["faster", "slower", "higher", "lower"]),
    error_severity: z.enum(["minor", "significant", "severe"]),
    causes: z.array(PredictionErrorCause),
    unexplained: z.boolean(),
    lesson: z.string().min(1).optional(),
  })
  .refine((value) => value.unexplained || value.causes.length > 0, {
    path: ["unexplained"],
    message: "An analysis without causes must mark the error unexplained",
  });

/**
 * Checks the `data` of a `training_plan` record: a training plan with a title, an objective, and
 * dates. It is authored work that a coach may write.
 */
export const TrainingPlanData = z.strictObject({
  ...authoredRecordFields,
  title: z.string().min(1),
  objective: z.string().min(1).optional(),
  start_date: CalendarDate.optional(),
  end_date: CalendarDate.optional(),
  /** The record ID of the event the plan prepares for. New in 3.0.0 (D299). */
  event_id: RecordId.optional(),
});

/** Which intensity reference quantities a percent target may name (D300). */
const TARGET_RELATIVE: Record<string, readonly string[]> = {
  power: ["threshold_power", "aerobic_threshold_power", "peak_power"],
  heart_rate: ["threshold_heart_rate", "maximum_heart_rate", "aerobic_threshold_heart_rate"],
  speed: ["threshold_speed", "aerobic_threshold_speed"],
  load: ["one_rep_max"],
  work_capacity_used: ["work_capacity_above_threshold"],
  cadence: [],
  effort: [],
};
const TARGET_FIXED_UNITS: Record<string, readonly string[]> = {
  power: ["W"],
  heart_rate: ["bpm"],
  speed: ["m/s"],
  cadence: CADENCE_UNITS,
  work_capacity_used: ["kJ"],
  load: [],
  effort: [],
};

/**
 * Checks a range a planned block asks for, such as a power or heart rate range. It is a fixed range
 * in the quantity's own unit, or a percent of an intensity reference with `unit` `%` and
 * `relative_to`. One value is written as the same number in `low` and `high`.
 */
export const PlannedTarget = z
  .strictObject({
    quantity: z.enum(["power", "heart_rate", "speed", "cadence", "load", "effort", "work_capacity_used"]),
    low: z.number(),
    high: z.number(),
    unit: z.string().min(1),
    relative_to: IntensityQuantity.optional(),
    relative_to_record: EvidenceReference.optional(),
    method: z.string().min(1).optional(),
  })
  .superRefine((value, context) => {
    if (value.low > value.high) {
      context.addIssue({ code: "custom", path: ["high"], message: "A target's high cannot be below its low" });
    }
    if (value.low < 0) {
      context.addIssue({ code: "custom", path: ["low"], message: "A target cannot be below zero" });
    }
    if (value.unit === "%") {
      if (value.relative_to === undefined) {
        context.addIssue({
          code: "custom",
          path: ["relative_to"],
          message: "A percent target names the intensity reference it is a percent of",
        });
      } else if (!TARGET_RELATIVE[value.quantity]!.includes(value.relative_to)) {
        context.addIssue({
          code: "custom",
          path: ["relative_to"],
          message: `A ${value.quantity} target cannot be a percent of ${value.relative_to}`,
        });
      }
    } else {
      if (value.relative_to !== undefined || value.relative_to_record !== undefined) {
        context.addIssue({
          code: "custom",
          path: ["unit"],
          message: "A target relative to an intensity reference is written in %",
        });
      }
      if (value.quantity === "load") {
        context.addIssue({
          code: "custom",
          path: ["unit"],
          message: "A load target is a percent of one_rep_max; a fixed load is planned_weight_kg",
        });
      } else if (value.quantity !== "effort" && !TARGET_FIXED_UNITS[value.quantity]!.includes(value.unit)) {
        context.addIssue({
          code: "custom",
          path: ["unit"],
          message: `A ${value.quantity} target is written in ${TARGET_FIXED_UNITS[value.quantity]!.join(", ")} or %`,
        });
      }
    }
    if (value.quantity === "work_capacity_used" && value.method === undefined) {
      context.addIssue({
        code: "custom",
        path: ["method"],
        message: "A work_capacity_used target names the method that works it out",
      });
    }
  });

const plannedBlockFields = {
  block_type: z.string().min(1),
  title: z.string().min(1),
  instructions: z.string().min(1).optional(),
  planned_duration_s: z.number().positive().optional(),
  planned_distance_m: z.number().positive().optional(),
  planned_reps: z.number().int().positive().optional(),
  planned_weight_kg: z.number().positive().optional(),
} as const;

const plannedBlockAdditions = {
  group_format: z.enum(["rounds", "amrap", "emom", "for_time"]).optional(),
  round_count: z.number().int().positive().optional(),
  time_cap_s: z.number().positive().optional(),
  round_interval_s: z.number().positive().optional(),
  block_role: z.enum(["warm_up", "work", "recovery", "rest", "cool_down"]).optional(),
  movement: z.string().min(1).optional(),
  sport: Sport.optional(),
  machine: Machine.optional(),
  machine_details: MachineDetails.optional(),
  reps_by_round: z.array(z.number().int().positive()).optional(),
  planned_energy_kcal: z.number().positive().optional(),
  ends_by: z.enum(["time", "distance", "reps", "energy", "open"]).optional(),
  targets: z.array(PlannedTarget).optional(),
  after: After.optional(),
} as const;

type BlockShape = {
  blocks?: unknown[] | undefined;
  group_format?: string | undefined;
  round_count?: number | undefined;
  time_cap_s?: number | undefined;
  round_interval_s?: number | undefined;
  reps_by_round?: number[] | undefined;
  targets?: unknown[] | undefined;
  sport?: string | undefined;
  machine?: string | undefined;
  machine_details?: unknown;
};

function addBlockIssues(value: BlockShape, context: z.RefinementCtx): void {
  addSportNeedsMachineIssues(value, context);
  const children = value.blocks?.length ?? 0;
  const format = value.group_format;
  if (value.blocks !== undefined && children === 0) {
    context.addIssue({ code: "custom", path: ["blocks"], message: "A group holds at least one block" });
  }
  if (children > 0 && format === undefined) {
    context.addIssue({
      code: "custom",
      path: ["group_format"],
      message: "A group of blocks says how it runs: rounds, amrap, emom, or for_time",
    });
  }
  if (format !== undefined && children === 0) {
    context.addIssue({ code: "custom", path: ["blocks"], message: "group_format needs the blocks it runs" });
  }
  for (const key of ["round_count", "time_cap_s", "round_interval_s"] as const) {
    if (value[key] !== undefined && format === undefined) {
      context.addIssue({ code: "custom", path: [key], message: `${key} is used only with group_format` });
    }
  }
  if (format === "rounds" && value.round_count === undefined) {
    context.addIssue({ code: "custom", path: ["round_count"], message: "A rounds group needs round_count" });
  } else if (format === "amrap" && value.time_cap_s === undefined) {
    context.addIssue({ code: "custom", path: ["time_cap_s"], message: "An amrap group needs time_cap_s" });
  } else if (format === "amrap" && value.round_count !== undefined) {
    context.addIssue({
      code: "custom",
      path: ["round_count"],
      message: "An amrap group counts rounds as its result, not as its plan",
    });
  } else if (format === "emom" && value.round_interval_s === undefined) {
    context.addIssue({ code: "custom", path: ["round_interval_s"], message: "An emom group needs round_interval_s" });
  } else if (format !== undefined && format !== "emom" && value.round_interval_s !== undefined) {
    context.addIssue({ code: "custom", path: ["round_interval_s"], message: "round_interval_s is used only with emom" });
  }
  if (value.round_count !== undefined && value.reps_by_round !== undefined && value.reps_by_round.length !== value.round_count) {
    context.addIssue({ code: "custom", path: ["reps_by_round"], message: "reps_by_round lists one number for each round" });
  }
  if (value.targets !== undefined && value.targets.length === 0) {
    context.addIssue({ code: "custom", path: ["targets"], message: "targets, when present, holds at least one target" });
  }
}

/**
 * Checks a planned block at the deepest level, which holds no child blocks. A session's blocks may
 * hold child blocks, and child blocks may hold these leaf blocks (D300).
 */
export const PlannedLeafBlock = z
  .strictObject({ ...plannedBlockFields, ...plannedBlockAdditions })
  .superRefine(addBlockIssues);

/**
 * Checks a planned block inside a top-level block. It may hold {@link PlannedLeafBlock} items as a
 * group, run as `group_format` says.
 */
export const PlannedChildBlock = z
  .strictObject({ ...plannedBlockFields, blocks: z.array(PlannedLeafBlock).optional(), ...plannedBlockAdditions })
  .superRefine(addBlockIssues);

/**
 * Checks a top-level block of a planned session, such as a warm-up or the main work. It may hold
 * {@link PlannedChildBlock} items as a group that runs as `rounds`, `amrap`, `emom`, or `for_time`.
 * `amrap` is as many rounds as possible in `time_cap_s`, and `emom` starts a new round every
 * `round_interval_s`.
 */
export const PlannedSessionBlock = z
  .strictObject({ ...plannedBlockFields, blocks: z.array(PlannedChildBlock).optional(), ...plannedBlockAdditions })
  .superRefine(addBlockIssues);

const SPORT_QUANTITIES: readonly string[] = ["maximum_heart_rate", "one_rep_max"];

function addThresholdTargetIssues(
  block: {
    targets?: Array<{ relative_to?: string | undefined }> | undefined;
    blocks?: unknown[] | undefined;
    sport?: string | undefined;
  },
  inherited: boolean,
  path: Array<string | number>,
  context: z.RefinementCtx,
): void {
  const hasSport = inherited || block.sport !== undefined;
  (block.targets ?? []).forEach((target, index) => {
    if (target.relative_to !== undefined && !SPORT_QUANTITIES.includes(target.relative_to) && !hasSport) {
      context.addIssue({
        code: "custom",
        path: [...path, "targets", index, "relative_to"],
        message:
          "A target relative to a threshold needs a sport and machine on its block, a parent block, or the session",
      });
    }
  });
  (block.blocks ?? []).forEach((child, index) =>
    addThresholdTargetIssues(child as typeof block, hasSport, [...path, "blocks", index], context),
  );
}

/**
 * Checks the `data` of a `planned_session` record: one planned training session, with its date and
 * blocks. It is authored work that a coach may write. It needs `scheduled_date` or
 * `scheduled_start_at`, and `machine` is required with `sport`.
 */
export const PlannedSessionData = z
  .strictObject({
    ...authoredRecordFields,
    training_plan_id: RecordId.optional(),
    title: z.string().min(1),
    scheduled_date: CalendarDate.optional(),
    scheduled_start_at: UtcTimestamp.optional(),
    activity_type: z.string().min(1).optional(),
    blocks: z.array(PlannedSessionBlock),
    completion_status: z.enum(["planned", "completed", "skipped", "cancelled"]),
    completed_workout_session_id: RecordId.optional(),
    /** The sport and machine of the whole session. New in 3.0.0 (D295). */
    sport: Sport.optional(),
    machine: Machine.optional(),
    machine_details: MachineDetails.optional(),
  })
  .superRefine((value, context) => {
    if (value.scheduled_date === undefined && value.scheduled_start_at === undefined) {
      context.addIssue({
        code: "custom",
        path: ["scheduled_date"],
        message: "A planned session needs a date or start instant",
      });
    }
    addSportNeedsMachineIssues(value, context);
    value.blocks.forEach((block, index) =>
      addThresholdTargetIssues(block, value.sport !== undefined, ["blocks", index], context),
    );
  });

/**
 * Checks the `data` of a `coaching_note` record: a coaching note, which may apply over a range of
 * dates. It is authored work that a coach may write.
 */
export const CoachingNoteData = z.strictObject({
  ...authoredRecordFields,
  title: z.string().min(1).optional(),
  note: z.string().min(1),
  applies_from: CalendarDate.optional(),
  applies_to: CalendarDate.optional(),
});

/**
 * Checks the `data` of a `saved_training_review` record: a review of training over a range of
 * dates, with a summary. It is authored work.
 */
export const SavedTrainingReviewData = z.strictObject({
  ...authoredRecordFields,
  period_start: CalendarDate,
  period_end: CalendarDate,
  summary: z.string().min(1),
  recommendations: z.array(z.string().min(1)).optional(),
});

/**
 * Checks the `data` of a `goal` record: a goal, with an optional target date, target score, or
 * event. It is authored work. A goal with `event_id` takes its date from the event, so it cannot
 * have `target_date`.
 */
export const GoalData = z.strictObject({
  ...authoredRecordFields,
  title: z.string().min(1),
  description: z.string().min(1).optional(),
  target_date: CalendarDate.optional(),
  target_benchmark_definition_id: RecordId.optional(),
  target_score: Score.optional(),
  /** The record ID of the event this goal is for. New in 3.0.0 (D299). */
  event_id: RecordId.optional(),
}).refine((value) => value.event_id === undefined || value.target_date === undefined, {
  path: ["target_date"],
  message: "A goal with an event takes its date from the event, so it has no target_date",
});

/**
 * Checks the `data` of a `nutrition_model_interpretation` record: an authored reading of a
 * nutrition entry as foods and nutrients. `confidence` is a number from 0 to 1.
 */
export const NutritionModelInterpretationData = z.strictObject({
  ...authoredRecordFields,
  nutrition_entry_id: RecordId,
  confidence: z.number().min(0).max(1),
  interpreted_items: z.array(ReportedNutritionItem),
  explanation: z.string().min(1).optional(),
});

// ---- 3.0.0: intensity_reference (spec section 4.3, D294, D318, D319) -----

/**
 * How an intensity reference was found: `test`, `model`, `device`, `set`, or `recorded`. `set`
 * means a person chose the value, and `device` is a setting a device holds. `test` and `recorded`
 * need evidence: the records the value came from.
 */
export const IntensityBasis = z.enum(["test", "model", "device", "set", "recorded"]);

/**
 * Checks the `data` of an `intensity_reference` record: one dated value that training intensity is
 * set against, such as threshold power. It is authored work that a coach may write. `unit` must be
 * the one unit `quantity` allows, and every quantity except `maximum_heart_rate` and `one_rep_max`
 * needs `sport`.
 */
export const IntensityReferenceData = z
  .strictObject({
    ...authoredRecordFields,
    quantity: IntensityQuantity,
    value: z.number().positive(),
    unit: z.string().min(1),
    sport: Sport.optional(),
    machine: Machine.optional(),
    machine_details: MachineDetails.optional(),
    movement: z.string().min(1).optional(),
    effective_date: CalendarDate,
    basis: IntensityBasis,
    method: z.string().min(1),
    environment: Environment.optional(),
    after: After.optional(),
    note: z.string().min(1).optional(),
  })
  .superRefine((value, context) => {
    const unit = INTENSITY_UNITS[value.quantity];
    if (value.unit !== unit) {
      context.addIssue({ code: "custom", path: ["unit"], message: `${value.quantity} is written in ${unit}` });
    }
    const needsSport = value.quantity !== "maximum_heart_rate" && value.quantity !== "one_rep_max";
    if (needsSport && value.sport === undefined) {
      context.addIssue({ code: "custom", path: ["sport"], message: `${value.quantity} needs sport and machine` });
    }
    if (value.quantity === "one_rep_max" && value.movement === undefined) {
      context.addIssue({
        code: "custom",
        path: ["movement"],
        message: "one_rep_max needs the movement, in the same words as strength sets",
      });
    }
    if (value.quantity !== "one_rep_max" && value.movement !== undefined) {
      context.addIssue({ code: "custom", path: ["movement"], message: "movement is used only with one_rep_max" });
    }
    addSportNeedsMachineIssues(value, context);
    if ((value.basis === "test" || value.basis === "recorded") && value.authorship.evidence.length === 0) {
      context.addIssue({
        code: "custom",
        path: ["authorship", "evidence"],
        message: `basis ${value.basis} needs evidence: the records the value came from`,
      });
    }
  });

// ---- 3.0.0: event (spec section 4.4, D299) --------------------------------

/**
 * Checks one piece of an event, such as a run or a rowing section, with its sport and machine.
 * {@link EventData} lists them in `segments`.
 */
export const EventSegment = z.strictObject({
  label: z.string().min(1),
  sport: Sport,
  machine: Machine,
  machine_details: MachineDetails.optional(),
  distance_m: z.number().positive().optional(),
  expected_duration_s: z.number().positive().optional(),
});

/**
 * Checks a part of an event that matters, and how far into the event it comes. {@link EventData}
 * lists them in `key_efforts`.
 */
export const KeyEffort = z.strictObject({
  description: z.string().min(1),
  after: After.optional(),
  expected_duration_s: z.number().positive().optional(),
});

/**
 * Checks the `data` of an `event` record: a race or competition. It is authored work that a coach
 * may write. It needs at least one segment, cannot end before it starts, and lists each result
 * record once.
 */
export const EventData = z
  .strictObject({
    ...authoredRecordFields,
    title: z.string().min(1),
    completion_status: z.enum(["planned", "completed", "skipped", "did_not_finish", "cancelled"]),
    start_date: CalendarDate,
    end_date: CalendarDate.optional(),
    start_at: UtcTimestamp.optional(),
    priority: z.enum(["A", "B", "C"]).optional(),
    event_type: z.string().min(1).optional(),
    segments: z.array(EventSegment),
    expected_environment: Environment.optional(),
    key_efforts: z.array(KeyEffort).optional(),
    description: z.string().min(1).optional(),
    result_record_ids: z.array(RecordId).optional(),
  })
  .superRefine((value, context) => {
    if (value.segments.length === 0) {
      context.addIssue({ code: "custom", path: ["segments"], message: "An event needs at least one segment" });
    }
    if (value.end_date !== undefined && value.end_date < value.start_date) {
      context.addIssue({ code: "custom", path: ["end_date"], message: "An event cannot end before it starts" });
    }
    const seen = new Set<string>();
    for (const id of value.result_record_ids ?? []) {
      if (seen.has(id)) {
        context.addIssue({ code: "custom", path: ["result_record_ids"], message: `${id} is listed twice` });
      }
      seen.add(id);
    }
  });

// ---- 3.0.0: approval (spec section 4.2, D293) -----------------------------

/**
 * Checks the `data` of an `approval` record: the exact record versions a coach or the athlete
 * approved. Its author must be a coach or the athlete, and its status `active` or `cancelled`. To
 * withdraw it, save a new revision with status `cancelled`.
 */
export const ApprovalData = z
  .strictObject({
    ...authoredRecordFields,
    subjects: z.array(EvidenceReference),
    note: z.string().min(1).optional(),
  })
  .superRefine((value, context) => {
    if (value.subjects.length === 0) {
      context.addIssue({ code: "custom", path: ["subjects"], message: "An approval names at least one record version" });
    }
    const seen = new Set<string>();
    for (const subject of value.subjects) {
      const key = `${subject.record_id}@${subject.revision}`;
      if (seen.has(key)) {
        context.addIssue({ code: "custom", path: ["subjects"], message: "An approval names each record version once" });
      }
      seen.add(key);
    }
    const author = value.authorship.author.author_type;
    if (author !== "athlete" && author !== "coach") {
      context.addIssue({
        code: "custom",
        path: ["authorship", "author"],
        message: `An approval is authored by a coach or the athlete, not by an ${author}`,
      });
    }
    const status = value.authorship.status;
    if (status !== "active" && status !== "cancelled") {
      context.addIssue({
        code: "custom",
        path: ["authorship", "status"],
        message: `An approval is active or cancelled, not ${status}; withdrawing saves a new revision with cancelled`,
      });
    }
  });

// ---- 3.0.0: calculation_result (spec section 4.8, D308) -------------------

/**
 * Checks the `data` of a `calculation_result` record: one saved calculation result, with the record
 * revisions it read. It is authored work. It needs at least one result, and `authorship.evidence`
 * lists every record revision it read, so it cannot be empty.
 */
export const CalculationResultData = z
  .strictObject({
    ...authoredRecordFields,
    calculation: z.string().min(1),
    method: z.string().min(1),
    method_file_sha256: Sha256.optional(),
    parameters: z.array(z.strictObject({ name: z.string().min(1), value: z.json() })),
    period_start: CalendarDate.optional(),
    period_end: CalendarDate.optional(),
    results: z.array(z.strictObject({ name: z.string().min(1), value: z.number(), unit: z.string().min(1) })),
    note: z.string().min(1).optional(),
  })
  .superRefine((value, context) => {
    if (value.results.length === 0) {
      context.addIssue({ code: "custom", path: ["results"], message: "A calculation result holds at least one value" });
    }
    if (value.authorship.evidence.length === 0) {
      context.addIssue({
        code: "custom",
        path: ["authorship", "evidence"],
        message: "A calculation result lists every record and revision it read",
      });
    }
    if (value.period_start !== undefined && value.period_end !== undefined && value.period_end < value.period_start) {
      context.addIssue({ code: "custom", path: ["period_end"], message: "A period cannot end before it starts" });
    }
    const seen = new Set<string>();
    for (const parameter of value.parameters) {
      if (seen.has(parameter.name)) {
        context.addIssue({
          code: "custom",
          path: ["parameters"],
          message: `The parameter ${parameter.name} is listed twice`,
        });
      }
      seen.add(parameter.name);
    }
  });

// ---- 3.3.0: nutrition_target (D372) ---------------------------------------

/**
 * Checks the `data` of a `nutrition_target` record: one daily amount of one nutrient that the
 * athlete aims for, from a date. The athlete or a coach sets it; an agent or a tool cannot. New in
 * 3.3.0.
 */
export const NutritionTargetData = z
  .strictObject({
    ...authoredRecordFields,
    nutrient_name: z.string().min(1),
    amount: z.number().positive(),
    unit: z.string().min(1),
    effective_date: CalendarDate,
    note: z.string().min(1).optional(),
  })
  .superRefine((value, context) => {
    const author = value.authorship.author.author_type;
    if (author !== "athlete" && author !== "coach") {
      context.addIssue({
        code: "custom",
        path: ["authorship", "author"],
        message: `A nutrition target is set by the athlete or a coach, not by ${/^[aeiou]/.test(author) ? "an" : "a"} ${author}`,
      });
    }
  });

// ---- 3.0.0: device_recording (spec section 4.7, D305) -------------------

const RECORDING_UNITS: Record<string, readonly string[]> = {
  heart_rate: ["bpm"],
  power: ["W"],
  cadence: ["rpm", "steps/min", "strokes/min"],
  speed: ["m/s"],
  distance: ["m"],
  altitude: ["m"],
  temperature: ["°C"],
  position: ["deg"],
};

/**
 * Checks one block of a device recording. It names the window and part it covers, the revision that
 * wrote it, its reading count, and the SHA-256 hash of its readings. {@link DeviceRecordingData}
 * lists blocks in `blocks`.
 */
export const RecordingBlockRef = z.strictObject({
  window_index: z.number().int().nonnegative(),
  part: z.number().int().nonnegative(),
  version: z.number().int().positive(),
  reading_count: z.number().int().positive(),
  first_offset_ms: z.number().int().nonnegative(),
  last_offset_ms: z.number().int().nonnegative(),
  sha256: Sha256,
});

/**
 * Checks the `data` of a `device_recording` record: one device's recording of one quantity, such as
 * a power meter's power or a GPS route as `position`. It is measured data, so it must name its
 * source in `source_id`. `reading_count` must equal the sum of the blocks' reading counts.
 */
export const DeviceRecordingData = z
  .strictObject({
    ...measuredRecordFields,
    quantity: z.enum(["heart_rate", "power", "cadence", "speed", "distance", "altitude", "temperature", "position"]),
    unit: z.string().min(1),
    reading_kind: z.enum(["instant", "interval_total", "interval_held", "counter"]),
    start_at: UtcTimestamp,
    end_at: UtcTimestamp,
    input_start_timestamp: InputTimestampReceipt,
    window_ms: z.number().int().min(1).max(3_600_000),
    reading_count: z.number().int().nonnegative(),
    workout_session_id: RecordId.optional(),
    source_device_id: RecordId.optional(),
    computed_by_source: z.boolean().optional(),
    pauses: z
      .array(z.strictObject({ start_offset_ms: z.number().int().nonnegative(), end_offset_ms: z.number().int().nonnegative() }))
      .optional(),
    blocks: z.array(RecordingBlockRef),
  })
  .superRefine((value, context) => {
    const units = RECORDING_UNITS[value.quantity]!;
    if (!units.includes(value.unit)) {
      context.addIssue({ code: "custom", path: ["unit"], message: `${value.quantity} is written in ${units.join(" or ")}` });
    }
    if (value.start_at > value.end_at) {
      context.addIssue({ code: "custom", path: ["end_at"], message: "A recording cannot end before it starts" });
    }
    let total = 0;
    let previous: [number, number] | undefined;
    value.blocks.forEach((block, index) => {
      if (previous !== undefined && (previous[0] > block.window_index || (previous[0] === block.window_index && previous[1] >= block.part))) {
        context.addIssue({ code: "custom", path: ["blocks", index], message: "blocks are listed once each, in window and part order" });
      }
      previous = [block.window_index, block.part];
      total += block.reading_count;
      if (block.first_offset_ms > block.last_offset_ms) {
        context.addIssue({
          code: "custom",
          path: ["blocks", index, "last_offset_ms"],
          message: "A block's last reading cannot come before its first",
        });
      }
      const start = block.window_index * value.window_ms;
      if (block.first_offset_ms < start || block.last_offset_ms >= start + value.window_ms) {
        context.addIssue({ code: "custom", path: ["blocks", index], message: "A block's readings lie inside its window" });
      }
    });
    if (total !== value.reading_count) {
      context.addIssue({
        code: "custom",
        path: ["reading_count"],
        message: "reading_count is the sum of the blocks' reading counts",
      });
    }
    (value.pauses ?? []).forEach((pause, index) => {
      if (pause.start_offset_ms > pause.end_offset_ms) {
        context.addIssue({ code: "custom", path: ["pauses", index, "end_offset_ms"], message: "A pause cannot end before it starts" });
      }
    });
  });

const currentRecordFields = {
  record_id: RecordId,
  created_at: UtcTimestamp,
  current_revision: RecordRevisionNumber,
  is_deleted: z.boolean(),
  extensions: RecordExtensions.optional(),
} as const;

function currentRecordVariant<const T extends RecordTypeT, S extends z.ZodType>(
  recordType: T,
  data: S,
) {
  return z
    .strictObject({
      ...currentRecordFields,
      record_type: z.literal(recordType),
      data,
    })
    .superRefine((value, context) => {
      try {
        validateExtensionsForRecordType(recordType, value.extensions);
      } catch (error) {
        context.addIssue({
          code: "custom",
          path: ["extensions"],
          message: (error as Error).message,
        });
      }
      addCoachRecordTypeIssues(recordType, value, context);
    });
}

/**
 * Checks a current `athlete_profile` record: the shared record fields, `record_type`
 * `athlete_profile`, and {@link AthleteProfileData} as `data`.
 */
export const AthleteProfileRecord = currentRecordVariant("athlete_profile", AthleteProfileData);

/**
 * Checks a current `source` record: the shared record fields, `record_type` `source`, and
 * {@link SourceData} as `data`.
 */
export const SourceRecord = currentRecordVariant("source", SourceData);

/**
 * Checks a current `source_device` record: the shared record fields, `record_type` `source_device`,
 * and {@link SourceDeviceData} as `data`.
 */
export const SourceDeviceRecord = currentRecordVariant("source_device", SourceDeviceData);

/**
 * Checks a current `point_measurement` record: the shared record fields, `record_type`
 * `point_measurement`, and {@link PointMeasurementData} as `data`.
 */
export const PointMeasurementRecord = currentRecordVariant(
  "point_measurement",
  PointMeasurementData,
);

/**
 * Checks a current `measurement_sample` record: the shared record fields, `record_type`
 * `measurement_sample`, and {@link MeasurementSampleData} as `data`.
 */
export const MeasurementSampleRecord = currentRecordVariant(
  "measurement_sample",
  MeasurementSampleData,
);

/**
 * Checks a current `sleep_session` record: the shared record fields, `record_type` `sleep_session`,
 * and {@link SleepSessionData} as `data`.
 */
export const SleepSessionRecord = currentRecordVariant("sleep_session", SleepSessionData);

/**
 * Checks a current `workout_session` record: the shared record fields, `record_type`
 * `workout_session`, and {@link WorkoutSessionData} as `data`.
 */
export const WorkoutSessionRecord = currentRecordVariant("workout_session", WorkoutSessionData);

/**
 * Checks a current `benchmark_result` record: the shared record fields, `record_type`
 * `benchmark_result`, and {@link BenchmarkResultData} as `data`.
 */
export const BenchmarkResultRecord = currentRecordVariant(
  "benchmark_result",
  BenchmarkResultData,
);

/**
 * Checks a current `provider_summary` record: the shared record fields, `record_type`
 * `provider_summary`, and {@link ProviderSummaryData} as `data`.
 */
export const ProviderSummaryRecord = currentRecordVariant(
  "provider_summary",
  ProviderSummaryData,
);

/**
 * Checks a current `provider_score` record: the shared record fields, `record_type`
 * `provider_score`, and {@link ProviderScoreData} as `data`.
 */
export const ProviderScoreRecord = currentRecordVariant("provider_score", ProviderScoreData);

/**
 * Checks a current `athlete_report` record: the shared record fields, `record_type`
 * `athlete_report`, and {@link AthleteReportData} as `data`.
 */
export const AthleteReportRecord = currentRecordVariant("athlete_report", AthleteReportData);

/**
 * Checks a current `nutrition_entry` record: the shared record fields, `record_type`
 * `nutrition_entry`, and {@link NutritionEntryData} as `data`.
 */
export const NutritionEntryRecord = currentRecordVariant("nutrition_entry", NutritionEntryData);

/**
 * Checks a current `attachment` record: the shared record fields, `record_type` `attachment`, and
 * {@link AttachmentData} as `data`.
 */
export const AttachmentRecord = currentRecordVariant("attachment", AttachmentData);

/**
 * Checks a current `benchmark_definition` record: the shared record fields, `record_type`
 * `benchmark_definition`, and {@link BenchmarkDefinitionData} as `data`. A coach cannot author it.
 */
export const BenchmarkDefinitionRecord = currentRecordVariant(
  "benchmark_definition",
  BenchmarkDefinitionData,
);

/**
 * Checks a current `prediction` record: the shared record fields, `record_type` `prediction`, and
 * {@link PredictionData} as `data`. A coach cannot author it.
 */
export const PredictionRecord = currentRecordVariant("prediction", PredictionData);

/**
 * Checks a current `prediction_result_link` record: the shared record fields, `record_type`
 * `prediction_result_link`, and {@link PredictionResultLinkData} as `data`. A coach cannot create
 * it.
 */
export const PredictionResultLinkRecord = currentRecordVariant(
  "prediction_result_link",
  PredictionResultLinkData,
);

/**
 * Checks a current `prediction_grade` record: the shared record fields, `record_type`
 * `prediction_grade`, and {@link PredictionGradeData} as `data`. A coach cannot author it.
 */
export const PredictionGradeRecord = currentRecordVariant(
  "prediction_grade",
  PredictionGradeData,
);

/**
 * Checks a current `prediction_error_analysis` record: the shared record fields, `record_type`
 * `prediction_error_analysis`, and {@link PredictionErrorAnalysisData} as `data`. A coach cannot
 * author it.
 */
export const PredictionErrorAnalysisRecord = currentRecordVariant(
  "prediction_error_analysis",
  PredictionErrorAnalysisData,
);

/**
 * Checks a current `training_plan` record: the shared record fields, `record_type` `training_plan`,
 * and {@link TrainingPlanData} as `data`. A coach may author it.
 */
export const TrainingPlanRecord = currentRecordVariant("training_plan", TrainingPlanData);

/**
 * Checks a current `planned_session` record: the shared record fields, `record_type`
 * `planned_session`, and {@link PlannedSessionData} as `data`. A coach may author it.
 */
export const PlannedSessionRecord = currentRecordVariant("planned_session", PlannedSessionData);

/**
 * Checks a current `coaching_note` record: the shared record fields, `record_type` `coaching_note`,
 * and {@link CoachingNoteData} as `data`. A coach may author it.
 */
export const CoachingNoteRecord = currentRecordVariant("coaching_note", CoachingNoteData);

/**
 * Checks a current `saved_training_review` record: the shared record fields, `record_type`
 * `saved_training_review`, and {@link SavedTrainingReviewData} as `data`. A coach cannot author it.
 */
export const SavedTrainingReviewRecord = currentRecordVariant(
  "saved_training_review",
  SavedTrainingReviewData,
);

/**
 * Checks a current `goal` record: the shared record fields, `record_type` `goal`, and
 * {@link GoalData} as `data`. A coach cannot author it.
 */
export const GoalRecord = currentRecordVariant("goal", GoalData);

/**
 * Checks a current `nutrition_model_interpretation` record: the shared record fields, `record_type`
 * `nutrition_model_interpretation`, and {@link NutritionModelInterpretationData} as `data`. A coach
 * cannot author it.
 */
export const NutritionModelInterpretationRecord = currentRecordVariant(
  "nutrition_model_interpretation",
  NutritionModelInterpretationData,
);

/**
 * Checks a current `intensity_reference` record: the shared record fields, `record_type`
 * `intensity_reference`, and {@link IntensityReferenceData} as `data`. A coach may author it.
 */
export const IntensityReferenceRecord = currentRecordVariant("intensity_reference", IntensityReferenceData);

/**
 * Checks a current `event` record: the shared record fields, `record_type` `event`, and
 * {@link EventData} as `data`. A coach may author it.
 */
export const EventRecord = currentRecordVariant("event", EventData);

/**
 * Checks a current `approval` record: the shared record fields, `record_type` `approval`, and
 * {@link ApprovalData} as `data`. A coach may author it.
 */
export const ApprovalRecord = currentRecordVariant("approval", ApprovalData);

/**
 * Checks a current `calculation_result` record: the shared record fields, `record_type`
 * `calculation_result`, and {@link CalculationResultData} as `data`. A coach cannot author it.
 */
export const CalculationResultRecord = currentRecordVariant("calculation_result", CalculationResultData);

/**
 * Checks a current `device_recording` record: the shared record fields, `record_type`
 * `device_recording`, and {@link DeviceRecordingData} as `data`.
 */
export const DeviceRecordingRecord = currentRecordVariant("device_recording", DeviceRecordingData);

/**
 * Checks a current `nutrition_target` record: the shared record fields, `record_type`
 * `nutrition_target`, and {@link NutritionTargetData} as `data`. A coach may author it.
 */
export const NutritionTargetRecord = currentRecordVariant("nutrition_target", NutritionTargetData);

const nonSampleRecordSchemas = [
  AthleteProfileRecord,
  SourceRecord,
  SourceDeviceRecord,
  PointMeasurementRecord,
  SleepSessionRecord,
  WorkoutSessionRecord,
  BenchmarkResultRecord,
  ProviderSummaryRecord,
  ProviderScoreRecord,
  AthleteReportRecord,
  NutritionEntryRecord,
  AttachmentRecord,
  BenchmarkDefinitionRecord,
  PredictionRecord,
  PredictionResultLinkRecord,
  PredictionGradeRecord,
  PredictionErrorAnalysisRecord,
  TrainingPlanRecord,
  PlannedSessionRecord,
  CoachingNoteRecord,
  SavedTrainingReviewRecord,
  GoalRecord,
  NutritionModelInterpretationRecord,
  IntensityReferenceRecord,
  EventRecord,
  ApprovalRecord,
  CalculationResultRecord,
  DeviceRecordingRecord,
  NutritionTargetRecord,
] as const;

/**
 * Checks a current record of any type except `measurement_sample`, chosen by `record_type`. The
 * main package document holds these records. Samples are kept in measurement series files.
 */
export const NonSampleRecord = z.discriminatedUnion("record_type", nonSampleRecordSchemas);

/**
 * Checks a current record of any of the 29 record types, chosen by `record_type`. Every record has
 * `record_id`, `created_at`, `current_revision`, `is_deleted`, `record_type`, `data`, and optional
 * `extensions`. It also checks `extensions` for the record type and refuses a coach author on types
 * a coach cannot write.
 */
export const CurrentRecord = z.discriminatedUnion("record_type", [
  ...nonSampleRecordSchemas,
  MeasurementSampleRecord,
]);

/**
 * How a revision became known to the database: `local_write`, `provider_import`, `package_restore`,
 * or `package_merge`. `package_merge` marks a revision written to settle a conflict while a package
 * was merged.
 */
export const BecameKnownAtBasis = z.enum([
  "local_write",
  "provider_import",
  "package_restore",
  "package_merge",
]);

const recordRevisionFields = {
  record_id: RecordId,
  revision: RecordRevisionNumber,
  previous_revision: RecordRevisionNumber.nullable(),
  became_known_at: UtcTimestamp,
  became_known_at_basis: BecameKnownAtBasis,
  changed_by: RecordActor,
} as const;

function recordRevisionVariant<const T extends RecordTypeT, S extends z.ZodType>(
  recordType: T,
  data: S,
) {
  return z
    .strictObject({
      ...recordRevisionFields,
      record_type: z.literal(recordType),
      data,
      extensions: RecordExtensions.optional(),
    })
    .refine(
      (value) =>
        value.revision === 1
          ? value.previous_revision === null
          : value.previous_revision === value.revision - 1,
      {
        path: ["previous_revision"],
        message: "previous_revision must be null for revision 1 or the prior revision number",
      },
    )
    .superRefine((value, context) => {
      try {
        validateExtensionsForRecordType(recordType, value.extensions);
      } catch (error) {
        context.addIssue({
          code: "custom",
          path: ["extensions"],
          message: (error as Error).message,
        });
      }
      addCoachRecordTypeIssues(recordType, value, context);
    });
}

/**
 * Checks one saved revision of an `athlete_profile` record: the shared revision fields,
 * `record_type` `athlete_profile`, and {@link AthleteProfileData} as `data`. A coach cannot change
 * it.
 */
export const AthleteProfileRevision = recordRevisionVariant(
  "athlete_profile",
  AthleteProfileData,
);

/**
 * Checks one saved revision of a `source` record: the shared revision fields, `record_type`
 * `source`, and {@link SourceData} as `data`. A coach cannot change it.
 */
export const SourceRevision = recordRevisionVariant("source", SourceData);

/**
 * Checks one saved revision of a `source_device` record: the shared revision fields, `record_type`
 * `source_device`, and {@link SourceDeviceData} as `data`. A coach cannot change it.
 */
export const SourceDeviceRevision = recordRevisionVariant("source_device", SourceDeviceData);

/**
 * Checks one saved revision of a `point_measurement` record: the shared revision fields,
 * `record_type` `point_measurement`, and {@link PointMeasurementData} as `data`. A coach cannot
 * change it.
 */
export const PointMeasurementRevision = recordRevisionVariant(
  "point_measurement",
  PointMeasurementData,
);

/**
 * Checks one saved revision of a `measurement_sample` record: the shared revision fields,
 * `record_type` `measurement_sample`, and {@link MeasurementSampleData} as `data`. A coach cannot
 * change it.
 */
export const MeasurementSampleRevision = recordRevisionVariant(
  "measurement_sample",
  MeasurementSampleData,
);

/**
 * Checks one saved revision of a `sleep_session` record: the shared revision fields, `record_type`
 * `sleep_session`, and {@link SleepSessionData} as `data`. A coach cannot change it.
 */
export const SleepSessionRevision = recordRevisionVariant("sleep_session", SleepSessionData);

/**
 * Checks one saved revision of a `workout_session` record: the shared revision fields,
 * `record_type` `workout_session`, and {@link WorkoutSessionData} as `data`. A coach cannot change
 * it.
 */
export const WorkoutSessionRevision = recordRevisionVariant(
  "workout_session",
  WorkoutSessionData,
);

/**
 * Checks one saved revision of a `benchmark_result` record: the shared revision fields,
 * `record_type` `benchmark_result`, and {@link BenchmarkResultData} as `data`. A coach cannot
 * change it.
 */
export const BenchmarkResultRevision = recordRevisionVariant(
  "benchmark_result",
  BenchmarkResultData,
);

/**
 * Checks one saved revision of a `provider_summary` record: the shared revision fields,
 * `record_type` `provider_summary`, and {@link ProviderSummaryData} as `data`. A coach cannot
 * change it.
 */
export const ProviderSummaryRevision = recordRevisionVariant(
  "provider_summary",
  ProviderSummaryData,
);

/**
 * Checks one saved revision of a `provider_score` record: the shared revision fields, `record_type`
 * `provider_score`, and {@link ProviderScoreData} as `data`. A coach cannot change it.
 */
export const ProviderScoreRevision = recordRevisionVariant("provider_score", ProviderScoreData);

/**
 * Checks one saved revision of an `athlete_report` record: the shared revision fields,
 * `record_type` `athlete_report`, and {@link AthleteReportData} as `data`. A coach cannot change
 * it.
 */
export const AthleteReportRevision = recordRevisionVariant("athlete_report", AthleteReportData);

/**
 * Checks one saved revision of a `nutrition_entry` record: the shared revision fields,
 * `record_type` `nutrition_entry`, and {@link NutritionEntryData} as `data`. A coach cannot change
 * it.
 */
export const NutritionEntryRevision = recordRevisionVariant(
  "nutrition_entry",
  NutritionEntryData,
);

/**
 * Checks one saved revision of an `attachment` record: the shared revision fields, `record_type`
 * `attachment`, and {@link AttachmentData} as `data`. A coach cannot change it.
 */
export const AttachmentRevision = recordRevisionVariant("attachment", AttachmentData);

/**
 * Checks one saved revision of a `benchmark_definition` record: the shared revision fields,
 * `record_type` `benchmark_definition`, and {@link BenchmarkDefinitionData} as `data`. A coach
 * cannot change it.
 */
export const BenchmarkDefinitionRevision = recordRevisionVariant(
  "benchmark_definition",
  BenchmarkDefinitionData,
);

/**
 * Checks one saved revision of a `prediction` record: the shared revision fields, `record_type`
 * `prediction`, and {@link PredictionData} as `data`. A coach cannot change it.
 */
export const PredictionRevision = recordRevisionVariant("prediction", PredictionData);

/**
 * Checks one saved revision of a `prediction_result_link` record: the shared revision fields,
 * `record_type` `prediction_result_link`, and {@link PredictionResultLinkData} as `data`. A coach
 * cannot change it.
 */
export const PredictionResultLinkRevision = recordRevisionVariant(
  "prediction_result_link",
  PredictionResultLinkData,
);

/**
 * Checks one saved revision of a `prediction_grade` record: the shared revision fields,
 * `record_type` `prediction_grade`, and {@link PredictionGradeData} as `data`. A coach cannot
 * change it.
 */
export const PredictionGradeRevision = recordRevisionVariant(
  "prediction_grade",
  PredictionGradeData,
);

/**
 * Checks one saved revision of a `prediction_error_analysis` record: the shared revision fields,
 * `record_type` `prediction_error_analysis`, and {@link PredictionErrorAnalysisData} as `data`. A
 * coach cannot change it.
 */
export const PredictionErrorAnalysisRevision = recordRevisionVariant(
  "prediction_error_analysis",
  PredictionErrorAnalysisData,
);

/**
 * Checks one saved revision of a `training_plan` record: the shared revision fields, `record_type`
 * `training_plan`, and {@link TrainingPlanData} as `data`. A coach may change it.
 */
export const TrainingPlanRevision = recordRevisionVariant("training_plan", TrainingPlanData);

/**
 * Checks one saved revision of a `planned_session` record: the shared revision fields,
 * `record_type` `planned_session`, and {@link PlannedSessionData} as `data`. A coach may change it.
 */
export const PlannedSessionRevision = recordRevisionVariant(
  "planned_session",
  PlannedSessionData,
);

/**
 * Checks one saved revision of a `coaching_note` record: the shared revision fields, `record_type`
 * `coaching_note`, and {@link CoachingNoteData} as `data`. A coach may change it.
 */
export const CoachingNoteRevision = recordRevisionVariant("coaching_note", CoachingNoteData);

/**
 * Checks one saved revision of a `saved_training_review` record: the shared revision fields,
 * `record_type` `saved_training_review`, and {@link SavedTrainingReviewData} as `data`. A coach
 * cannot change it.
 */
export const SavedTrainingReviewRevision = recordRevisionVariant(
  "saved_training_review",
  SavedTrainingReviewData,
);

/**
 * Checks one saved revision of a `goal` record: the shared revision fields, `record_type` `goal`,
 * and {@link GoalData} as `data`. A coach cannot change it.
 */
export const GoalRevision = recordRevisionVariant("goal", GoalData);

/**
 * Checks one saved revision of a `nutrition_model_interpretation` record: the shared revision
 * fields, `record_type` `nutrition_model_interpretation`, and
 * {@link NutritionModelInterpretationData} as `data`. A coach cannot change it.
 */
export const NutritionModelInterpretationRevision = recordRevisionVariant(
  "nutrition_model_interpretation",
  NutritionModelInterpretationData,
);

/**
 * Checks one saved revision of an `intensity_reference` record: the shared revision fields,
 * `record_type` `intensity_reference`, and {@link IntensityReferenceData} as `data`. A coach may
 * change it.
 */
export const IntensityReferenceRevision = recordRevisionVariant("intensity_reference", IntensityReferenceData);

/**
 * Checks one saved revision of an `event` record: the shared revision fields, `record_type`
 * `event`, and {@link EventData} as `data`. A coach may change it.
 */
export const EventRevision = recordRevisionVariant("event", EventData);

/**
 * Checks one saved revision of an `approval` record: the shared revision fields, `record_type`
 * `approval`, and {@link ApprovalData} as `data`. A coach may change it.
 */
export const ApprovalRevision = recordRevisionVariant("approval", ApprovalData);

/**
 * Checks one saved revision of a `calculation_result` record: the shared revision fields,
 * `record_type` `calculation_result`, and {@link CalculationResultData} as `data`. A coach cannot
 * change it.
 */
export const CalculationResultRevision = recordRevisionVariant("calculation_result", CalculationResultData);

/**
 * Checks one saved revision of a `device_recording` record: the shared revision fields,
 * `record_type` `device_recording`, and {@link DeviceRecordingData} as `data`. A coach cannot
 * change it.
 */
export const DeviceRecordingRevision = recordRevisionVariant("device_recording", DeviceRecordingData);

/**
 * Checks one saved revision of a `nutrition_target` record: the shared revision fields,
 * `record_type` `nutrition_target`, and {@link NutritionTargetData} as `data`. A coach may change it.
 */
export const NutritionTargetRevision = recordRevisionVariant("nutrition_target", NutritionTargetData);

const nonSampleRevisionSchemas = [
  AthleteProfileRevision,
  SourceRevision,
  SourceDeviceRevision,
  PointMeasurementRevision,
  SleepSessionRevision,
  WorkoutSessionRevision,
  BenchmarkResultRevision,
  ProviderSummaryRevision,
  ProviderScoreRevision,
  AthleteReportRevision,
  NutritionEntryRevision,
  AttachmentRevision,
  BenchmarkDefinitionRevision,
  PredictionRevision,
  PredictionResultLinkRevision,
  PredictionGradeRevision,
  PredictionErrorAnalysisRevision,
  TrainingPlanRevision,
  PlannedSessionRevision,
  CoachingNoteRevision,
  SavedTrainingReviewRevision,
  GoalRevision,
  NutritionModelInterpretationRevision,
  IntensityReferenceRevision,
  EventRevision,
  ApprovalRevision,
  CalculationResultRevision,
  DeviceRecordingRevision,
  NutritionTargetRevision,
] as const;

/**
 * Checks one saved revision of any record type except `measurement_sample`. The main package
 * document holds these revisions. It is a plain union, so Zod tries each record type in turn.
 */
export const NonSampleRecordRevision = z.union(nonSampleRevisionSchemas);

/**
 * Checks one saved revision of a record of any type. A correction adds a revision, and earlier
 * revisions stay. Revision 1 has `previous_revision` set to `null`, and each later revision names
 * the number before it.
 */
export const RecordRevision = z.union([
  ...nonSampleRevisionSchemas,
  MeasurementSampleRevision,
]);

/**
 * Checks a normal deletion: the record ID, the revision current when it was deleted, the deletion
 * time, and who deleted it. The record and its history stay, but the record is hidden. A coach
 * cannot delete a record.
 */
export const RecordDeletion = z
  .strictObject({
    record_id: RecordId,
    record_revision: RecordRevisionNumber,
    deleted_at: UtcTimestamp,
    deleted_by: RecordActor,
  })
  .superRefine((value, context) => {
    if (value.deleted_by.author_type === "coach") {
      context.addIssue({ code: "custom", path: ["deleted_by"], message: "A coach cannot delete a record" });
    }
  });

/**
 * Why a record was erased for privacy: `athlete_request`, `legal_requirement`, `recorded_in_error`,
 * or `other`.
 */
export const ErasureReasonCode = z.enum([
  "athlete_request",
  "legal_requirement",
  "recorded_in_error",
  "other",
]);

/**
 * Checks the trace a privacy erasure leaves behind: the erased record's ID, the erasure time, and a
 * reason code. It holds no record type, health value, or free text.
 */
export const RecordErasureMarker = z.strictObject({
  record_id: RecordId,
  erased_at: UtcTimestamp,
  reason_code: ErasureReasonCode,
});

/**
 * Checks a provider import key, which lets a later import find the record an earlier import made.
 * `match_key_method` names the import recipe and its version, such as `apple_health/v1`. The key is
 * separate from the record ID.
 */
export const RecordImportKey = z.strictObject({
  record_id: RecordId,
  match_key_method: z.string().min(1),
  match_key: z.string().min(1),
  imported_at: UtcTimestamp,
});

/**
 * Checks a file path inside a package. It cannot be empty, start with `/`, hold a backslash, or
 * include a `..` folder.
 */
export const PackageRelativePath = z
  .string()
  .min(1)
  .regex(
    /^(?!\/)(?!.*\\)(?!.*(?:^|\/)\.\.(?:\/|$)).+$/,
    "Package path must be relative and cannot traverse parent directories",
  );

/**
 * Checks the main package document's entry for one measurement series file. It gives the file's
 * path, SHA-256 hash, source, quantity, time bounds, and item counts. A series file holds the
 * samples of one source and quantity.
 */
export const MeasurementSeriesFileReference = z.strictObject({
  file: PackageRelativePath,
  sha256: Sha256,
  source_id: RecordId,
  quantity: SeriesQuantitySchema,
  start_at: UtcTimestamp,
  end_at: UtcTimestamp,
  sample_count: z.number().int().nonnegative(),
  revision_count: z.number().int().nonnegative(),
  deletion_count: z.number().int().nonnegative(),
  import_key_count: z.number().int().nonnegative(),
});

type CurrentHistoryRecord = {
  record_id: string;
  record_type: string;
  current_revision: number;
  is_deleted: boolean;
  data: unknown;
};

type HistoryRevision = {
  record_id: string;
  record_type: string;
  revision: number;
  previous_revision: number | null;
  data: unknown;
};

type HistoryDeletion = {
  record_id: string;
  record_revision: number;
};

type HistoryImportKey = {
  record_id: string;
  match_key_method: string;
  match_key: string;
};

function validateCompleteRecordHistory(
  records: readonly CurrentHistoryRecord[],
  revisions: readonly HistoryRevision[],
  deletions: readonly HistoryDeletion[],
  importKeys: readonly HistoryImportKey[],
  context: z.RefinementCtx,
): void {
  const recordsById = new Map<string, { record: CurrentHistoryRecord; index: number }>();
  records.forEach((record, index) => {
    if (recordsById.has(record.record_id)) {
      context.addIssue({
        code: "custom",
        path: ["records", index, "record_id"],
        message: "A package cannot contain the same current record twice",
      });
      return;
    }
    recordsById.set(record.record_id, { record, index });
  });

  const revisionsByRecord = new Map<string, HistoryRevision[]>();
  const revisionKeys = new Set<string>();
  revisions.forEach((revision, index) => {
    const key = `${revision.record_id}:${revision.revision}`;
    if (revisionKeys.has(key)) {
      context.addIssue({
        code: "custom",
        path: ["record_revisions", index],
        message: "A package cannot contain the same record revision twice",
      });
    }
    revisionKeys.add(key);
    const owner = recordsById.get(revision.record_id);
    if (owner === undefined) {
      context.addIssue({
        code: "custom",
        path: ["record_revisions", index, "record_id"],
        message: "A retained revision needs its current record",
      });
    } else if (owner.record.record_type !== revision.record_type) {
      context.addIssue({
        code: "custom",
        path: ["record_revisions", index, "record_type"],
        message: "A revision must keep its record type",
      });
    }
    const group = revisionsByRecord.get(revision.record_id) ?? [];
    group.push(revision);
    revisionsByRecord.set(revision.record_id, group);
  });

  const deletionByRecord = new Map<string, HistoryDeletion>();
  deletions.forEach((deletion, index) => {
    const owner = recordsById.get(deletion.record_id);
    if (owner === undefined) {
      context.addIssue({
        code: "custom",
        path: ["record_deletions", index, "record_id"],
        message: "A deletion record needs its retained current record",
      });
    }
    if (deletionByRecord.has(deletion.record_id)) {
      context.addIssue({
        code: "custom",
        path: ["record_deletions", index, "record_id"],
        message: "A record can have only one current deletion record",
      });
    }
    deletionByRecord.set(deletion.record_id, deletion);
  });

  recordsById.forEach(({ record, index }) => {
    const recordRevisions = (revisionsByRecord.get(record.record_id) ?? []).sort(
      (left, right) => left.revision - right.revision,
    );
    if (recordRevisions.length !== record.current_revision) {
      context.addIssue({
        code: "custom",
        path: ["records", index, "current_revision"],
        message: "A complete package needs every revision through current_revision",
      });
    }
    recordRevisions.forEach((revision, revisionIndex) => {
      const expected = revisionIndex + 1;
      if (revision.revision !== expected) {
        context.addIssue({
          code: "custom",
          path: ["records", index, "current_revision"],
          message: "Record revision numbers must be complete and consecutive",
        });
      }
    });
    const latestRevision = recordRevisions.at(-1);
    if (
      latestRevision !== undefined &&
      (latestRevision.revision !== record.current_revision ||
        JSON.stringify(latestRevision.data) !== JSON.stringify(record.data))
    ) {
      context.addIssue({
        code: "custom",
        path: ["records", index, "data"],
        message: "The current record must equal its current retained revision",
      });
    }

    const deletion = deletionByRecord.get(record.record_id);
    if (record.is_deleted && deletion === undefined) {
      context.addIssue({
        code: "custom",
        path: ["records", index, "is_deleted"],
        message: "A deleted current record needs its deletion record",
      });
    }
    if (!record.is_deleted && deletion !== undefined) {
      context.addIssue({
        code: "custom",
        path: ["records", index, "is_deleted"],
        message: "A current deletion record requires is_deleted",
      });
    }
    if (deletion !== undefined && deletion.record_revision !== record.current_revision) {
      context.addIssue({
        code: "custom",
        path: ["records", index, "current_revision"],
        message: "A deletion record must name the current retained revision",
      });
    }
  });

  const importKeyOwners = new Map<string, string>();
  importKeys.forEach((importKey, index) => {
    if (!recordsById.has(importKey.record_id)) {
      context.addIssue({
        code: "custom",
        path: ["record_import_keys", index, "record_id"],
        message: "A provider import key needs its current record",
      });
    }
    const key = `${importKey.match_key_method}\u0000${importKey.match_key}`;
    const existingOwner = importKeyOwners.get(key);
    if (existingOwner !== undefined && existingOwner !== importKey.record_id) {
      context.addIssue({
        code: "custom",
        path: ["record_import_keys", index, "match_key"],
        message: "One provider import key cannot identify two records",
      });
    }
    importKeyOwners.set(key, importKey.record_id);
  });
}

/**
 * Checks one measurement series file of a package: the `measurement_sample` records of one source
 * and quantity, with their full history. Each current sample must match the file's source and
 * quantity and fall inside its time bounds.
 */
export const MeasurementSeriesFile = z
  .strictObject({
    athleticstandard_version: RecordFormatVersion,
    source_id: RecordId,
    quantity: SeriesQuantitySchema,
    start_at: UtcTimestamp,
    end_at: UtcTimestamp,
    records: z.array(MeasurementSampleRecord),
    record_revisions: z.array(MeasurementSampleRevision),
    record_deletions: z.array(RecordDeletion),
    record_import_keys: z.array(RecordImportKey),
  })
  .superRefine((value, context) => {
    validateCompleteRecordHistory(
      value.records,
      value.record_revisions,
      value.record_deletions,
      value.record_import_keys,
      context,
    );
    if (Date.parse(value.end_at) < Date.parse(value.start_at)) {
      context.addIssue({
        code: "custom",
        path: ["end_at"],
        message: "Series file end cannot precede its start",
      });
    }
    value.records.forEach((record, index) => {
      if (record.data.source_id !== value.source_id || record.data.quantity !== value.quantity) {
        context.addIssue({
          code: "custom",
          path: ["records", index],
          message: "Every sample must match the series source and quantity",
        });
      }
      const recordedAt = Date.parse(record.data.recorded_at);
      if (recordedAt < Date.parse(value.start_at) || recordedAt > Date.parse(value.end_at)) {
        context.addIssue({
          code: "custom",
          path: ["records", index, "data", "recorded_at"],
          message: "Every current sample must fall inside the series time bounds",
        });
      }
    });
  });

/**
 * Checks the main document of a JSON package, `athlete.ath.json`: every current record except
 * samples, with all revisions, deletions, erasure markers, and import keys. Each record needs every
 * revision through `current_revision`, and its data must equal its latest revision. Samples are in
 * the series files that `measurement_series_files` lists.
 */
export const AthleticStandardPackage = z
  .strictObject({
    athleticstandard_version: RecordFormatVersion,
    database_id: DatabaseId,
    database_revision: z.number().int().nonnegative(),
    records: z.array(NonSampleRecord),
    record_revisions: z.array(NonSampleRecordRevision),
    record_deletions: z.array(RecordDeletion),
    record_erasure_markers: z.array(RecordErasureMarker),
    record_import_keys: z.array(RecordImportKey),
    measurement_series_files: z.array(MeasurementSeriesFileReference),
  })
  .superRefine((value, context) => {
    validateCompleteRecordHistory(
      value.records,
      value.record_revisions,
      value.record_deletions,
      value.record_import_keys,
      context,
    );

    const seriesFiles = new Set<string>();
    value.measurement_series_files.forEach((file, index) => {
      if (seriesFiles.has(file.file)) {
        context.addIssue({
          code: "custom",
          path: ["measurement_series_files", index, "file"],
          message: "A package cannot reference the same measurement-series file twice",
        });
      }
      seriesFiles.add(file.file);
    });

    const recordIds = new Set(value.records.map((record) => record.record_id));
    value.record_erasure_markers.forEach((marker, index) => {
      if (recordIds.has(marker.record_id)) {
        context.addIssue({
          code: "custom",
          path: ["record_erasure_markers", index, "record_id"],
          message: "An erased record cannot remain in current package records",
        });
      }
    });

    // A coach author first appears in 2.1.3 (D255).
    const declared = value.athleticstandard_version;
    if (ACCEPTED_RECORD_VERSIONS.indexOf(declared) < ACCEPTED_RECORD_VERSIONS.indexOf("2.1.3")) {
      const message = `A coach author needs Athletic Standard 2.1.3 or later; this package declares ${declared}`;
      for (const list of ["records", "record_revisions", "record_deletions"] as const) {
        (value[list] as readonly unknown[]).forEach((item, index) => {
          for (const path of coachPaths(item)) {
            context.addIssue({ code: "custom", path: [list, index, ...path], message });
          }
        });
      }
    }
    // The record types 3.0.0 adds (D290).
    if (ACCEPTED_RECORD_VERSIONS.indexOf(declared) < ACCEPTED_RECORD_VERSIONS.indexOf("3.0.0")) {
      for (const list of ["records", "record_revisions"] as const) {
        (value[list] as ReadonlyArray<{ record_type?: unknown }>).forEach((item, index) => {
          const recordType = item.record_type;
          if (typeof recordType === "string" && RECORD_TYPES_FROM_3_0_0.includes(recordType)) {
            context.addIssue({
              code: "custom",
              path: [list, index, "record_type"],
              message: `A ${recordType} record needs Athletic Standard 3.0.0 or later; this package declares ${declared}`,
            });
          }
        });
      }
    }
    // The record type and profile fields 3.3.0 adds (D370, D371, D372).
    if (ACCEPTED_RECORD_VERSIONS.indexOf(declared) < ACCEPTED_RECORD_VERSIONS.indexOf("3.3.0")) {
      for (const list of ["records", "record_revisions"] as const) {
        (value[list] as ReadonlyArray<{ record_type?: unknown; data?: unknown }>).forEach((item, index) => {
          const recordType = item.record_type;
          if (typeof recordType === "string" && RECORD_TYPES_FROM_3_3_0.includes(recordType)) {
            context.addIssue({
              code: "custom",
              path: [list, index, "record_type"],
              message: `A ${recordType} record needs Athletic Standard 3.3.0 or later; this package declares ${declared}`,
            });
            return;
          }
          if (recordType !== "athlete_profile" || typeof item.data !== "object" || item.data === null) {
            return;
          }
          for (const field of PROFILE_FIELDS_FROM_3_3_0) {
            if (field in item.data) {
              context.addIssue({
                code: "custom",
                path: [list, index, "data", field],
                message: `${field} needs Athletic Standard 3.3.0 or later; this package declares ${declared}`,
              });
            }
          }
        });
      }
    }
  });

/** The record types that first appear in 3.3.0. */
const RECORD_TYPES_FROM_3_3_0: readonly string[] = ["nutrition_target"];

/** The athlete profile fields that first appear in 3.3.0. */
const PROFILE_FIELDS_FROM_3_3_0: readonly string[] = ["equipment", "training_schedule", "nutrition"];

/** The record types that first appear in 3.0.0. */
const RECORD_TYPES_FROM_3_0_0: readonly string[] = [
  "intensity_reference",
  "event",
  "approval",
  "calculation_result",
  "device_recording",
];

/**
 * Checks one file the export manifest lists: its path inside the package, its SHA-256 hash, and its
 * size in bytes.
 */
export const ManifestFile = z.strictObject({
  file: PackageRelativePath,
  sha256: Sha256,
  byte_count: z.number().int().nonnegative(),
});

/**
 * Checks the counts for one record type in an export manifest: current records, revisions,
 * deletions, and import keys. The current record count includes deleted records.
 */
export const ManifestRecordCount = z.strictObject({
  record_type: RecordType,
  current_record_count: z.number().int().nonnegative(),
  revision_count: z.number().int().nonnegative(),
  deletion_count: z.number().int().nonnegative(),
  import_key_count: z.number().int().nonnegative(),
});

/**
 * Checks the export manifest, `export-manifest.json`, which lists every other package file with its
 * hash and size. It also counts each record type and the erasure markers. The export writes it
 * last.
 */
export const ExportManifest = z.strictObject({
  athleticstandard_version: RecordFormatVersion,
  source_database_id: DatabaseId,
  database_revision: z.number().int().nonnegative(),
  exported_at: UtcTimestamp.optional(),
  files: z.array(ManifestFile),
  record_counts: z.array(ManifestRecordCount),
  erasure_marker_count: z.number().int().nonnegative(),
});

/** The TypeScript type of a value parsed by {@link RecordId}. */
export type RecordIdT = z.infer<typeof RecordId>;

/** The TypeScript type of a value parsed by {@link EvidenceReference}. */
export type EvidenceReferenceT = z.infer<typeof EvidenceReference>;

/** The TypeScript type of a value parsed by {@link RecordActor}. */
export type RecordActorT = z.infer<typeof RecordActor>;

/** The TypeScript type of a value parsed by {@link AuthoredRecordAuthor}. */
export type AuthoredRecordAuthorT = z.infer<typeof AuthoredRecordAuthor>;

/** The TypeScript type of a value parsed by {@link InputTimestampReceipt}. */
export type InputTimestampReceiptT = z.infer<typeof InputTimestampReceipt>;

/** The TypeScript type of a value parsed by {@link ProviderReportingPeriod}. */
export type ProviderReportingPeriodT = z.infer<typeof ProviderReportingPeriod>;

/**
 * The TypeScript type of a value parsed by {@link CurrentRecord}. Narrow it by `record_type` to
 * reach the fields of `data`.
 */
export type CurrentRecordT = z.infer<typeof CurrentRecord>;

/** The TypeScript type of a value parsed by {@link NonSampleRecord}. */
export type NonSampleRecordT = z.infer<typeof NonSampleRecord>;

/**
 * The TypeScript type of a value parsed by {@link RecordRevision}. Narrow it by `record_type` to
 * reach the fields of `data`.
 */
export type RecordRevisionT = z.infer<typeof RecordRevision>;

/** The TypeScript type of a value parsed by {@link RecordDeletion}. */
export type RecordDeletionT = z.infer<typeof RecordDeletion>;

/** The TypeScript type of a value parsed by {@link RecordErasureMarker}. */
export type RecordErasureMarkerT = z.infer<typeof RecordErasureMarker>;

/** The TypeScript type of a value parsed by {@link RecordImportKey}. */
export type RecordImportKeyT = z.infer<typeof RecordImportKey>;

/** The TypeScript type of a value parsed by {@link MeasurementSeriesFile}. */
export type MeasurementSeriesFileT = z.infer<typeof MeasurementSeriesFile>;

/** The TypeScript type of a value parsed by {@link AthleticStandardPackage}. */
export type AthleticStandardPackageT = z.infer<typeof AthleticStandardPackage>;

/** The TypeScript type of a value parsed by {@link ExportManifest}. */
export type ExportManifestT = z.infer<typeof ExportManifest>;
