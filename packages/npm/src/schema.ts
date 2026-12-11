/**
 * Versioned compatibility code: the published 2.1.x Zod schemas.
 *
 * This file is src/v1/schema.ts from 2.1.0 with the version declarations
 * changed (ATHLETIC_STANDARD_VERSION, ACCEPTED_RECORD_VERSIONS, and
 * IMPORTABLE_PACKAGE_VERSIONS), the 2.1.2 optional fields copied from the
 * Rust model: session_effort, athlete_report.workout_session_id, and the
 * strength-set movement and load basis (D238, D239), and the 2.1.3 coach
 * author with its rules (D255). Do not design record changes here. The native
 * Rust model is the source of truth, and test/zod-native-vectors.test.ts
 * requires the same verdicts from both. Native writes never call this file.
 *
 * Athletic Standard v1 domain and portable-package schemas.
 *
 * These schemas describe athlete-owned records. SQLite and the JSON package are
 * encodings of the same records. Database-only settings and service data do not
 * belong here.
 */
import { z } from "zod";
import { RecordExtensions, validateExtensionsForRecordType } from "./extensions.js";

export const ATHLETIC_STANDARD_VERSION = "3.2.0";

/** Record files this software can read. New writes use ATHLETIC_STANDARD_VERSION. */
export const ACCEPTED_RECORD_VERSIONS = ["1.0.0", "2.0.0", "2.1.0", "2.1.1", "2.1.2", "2.1.3", "3.0.0", "3.1.0", "3.2.0"] as const;

/**
 * Package versions `ath import` restores. A minor version only adds optional
 * fields, so a 2.0.0 package is valid 2.1.0 data.
 */
export const IMPORTABLE_PACKAGE_VERSIONS = ["2.0.0", "2.1.0", "2.1.1", "2.1.2", "2.1.3", "3.0.0", "3.1.0", ATHLETIC_STANDARD_VERSION] as const;

export const RecordFormatVersion = z.enum(ACCEPTED_RECORD_VERSIONS);

export const UtcTimestamp = z.iso
  .datetime({ offset: false, local: false, precision: 3 })
  .describe("Normalized ISO 8601 timestamp in UTC with millisecond precision");

export const CalendarDate = z.iso.date().describe("ISO 8601 calendar date");

export const Semver = z
  .string()
  .regex(/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/, "semantic version");

export const RecordId = z
  .string()
  .regex(
    /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    "lowercase UUIDv7",
  )
  .describe("Stable UUIDv7 record ID");

export const DatabaseId = RecordId.describe("Stable UUIDv7 database ID");

export const Sha256 = z
  .string()
  .regex(/^[a-f0-9]{64}$/, "lowercase SHA-256 hex digest");

export const RecordRevisionNumber = z.number().int().positive();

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
]);

export type RecordTypeT = z.infer<typeof RecordType>;

export const EvidenceReference = z.strictObject({
  record_id: RecordId,
  revision: RecordRevisionNumber,
});

export const AthleteActor = z.strictObject({
  author_type: z.literal("athlete"),
});

export const AgentActor = z.strictObject({
  author_type: z.literal("agent"),
  agent: z.string().min(1),
  agent_version: Semver.optional(),
});

export const ToolActor = z.strictObject({
  author_type: z.literal("tool"),
  tool: z.string().min(1),
  tool_version: Semver,
});

/** The opaque ID a host assigned to a coach (D255): a lowercase UUID. */
const CoachId = z
  .string()
  .regex(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/, "lowercase UUID");

/** A human coach (D255), as an actor and as an author. New in 2.1.3. */
const CoachActor = z.strictObject({
  author_type: z.literal("coach"),
  coach: z.string().min(1),
  coach_id: CoachId,
});

export const RecordActor = z.discriminatedUnion("author_type", [
  AthleteActor,
  AgentActor,
  ToolActor,
  CoachActor,
]);

export const AgentAuthor = AgentActor.extend({
  model: z.string().min(1),
  model_version: z.string().min(1).optional(),
});

export const ToolAuthor = ToolActor.extend({
  calculation_version: z.string().min(1),
});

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

/** A coach may write only coaching notes, training plans, and planned sessions. */
function addCoachRecordTypeIssues(recordType: string, value: unknown, context: z.RefinementCtx): void {
  if (COACH_RECORD_TYPES.includes(recordType)) {
    return;
  }
  for (const path of coachPaths(value)) {
    context.addIssue({
      code: "custom",
      path: [...path],
      message: `A coach may write only coaching_note, training_plan, planned_session, approval, intensity_reference, and event records, not ${recordType}`,
    });
  }
}

export const AuthoredRecordStatus = z.enum([
  "draft",
  "active",
  "completed",
  "superseded",
  "cancelled",
]);

export const AuthoredRecordMetadata = z.strictObject({
  author: AuthoredRecordAuthor,
  authored_at: UtcTimestamp,
  evidence: z.array(EvidenceReference),
  content_version: z.number().int().positive(),
  status: AuthoredRecordStatus,
});

export const MissingReason = z.enum([
  "not_provided_by_source",
  "not_exposed_by_route",
  "not_applicable",
]);

export const InputTimestampBasis = z.enum([
  "source_instant",
  "source_offset_timestamp",
  "source_local_timestamp_with_documented_offset",
  "reconstructed_from_series_start",
]);

export const UtcOffsetMeaning = z.enum([
  "documented_recording_offset",
  "provider_cycle_offset",
  "route_rendering_offset",
  "meaning_not_documented",
]);

export const SourceTimeZoneMeaning = z.enum([
  "apple_health_object_creation_time_zone",
]);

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

export const ReceivedAtBasis = z.enum([
  "provider_supplied",
  "connector_received_time",
  "file_modified_time",
  "import_time",
  "local_write_time",
]);

export const ProviderReportingPeriodType = z.enum([
  "whoop_physiological_cycle",
  "oura_activity_day",
  "oura_sleep_day",
  "oura_calendar_day",
  "oura_day_unspecified",
  "apple_activity_summary_day",
]);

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

export const SourceValue = z
  .strictObject(sourceValueFields)
  .superRefine((value, context) => {
    validateSourceValue(value, context);
  });

export const SourceReportedSummary = z
  .strictObject({
    ...sourceValueFields,
    summary_type: z.string().min(1),
  })
  .superRefine((value, context) => {
    validateSourceValue(value, context);
  });

/** A value kept under the name it arrived with. */
export const SuppliedFields = z.record(z.string().min(1), z.json());

/** Bases for a stored value (D185, D187, D192). */
export const ValueBasis = z.enum([
  "provider_or_aggregator",
  "provider",
  "hrv_mean_rmssd",
  "provider_documented_rmssd",
  "calculated_on_import",
  "entered_by_hand",
]);

// ---- 3.0.0: shared training shapes (spec section 4.1, D295, D296) --------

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

export const MachineDetails = z
  .strictObject({
    manufacturer: z.string().min(1).optional(),
    model: z.string().min(1).optional(),
  })
  .refine((value) => value.manufacturer !== undefined || value.model !== undefined, {
    message: "machine_details needs a manufacturer, a model, or both",
  });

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

export const IntensityQuantity = z.enum(
  Object.keys(INTENSITY_UNITS) as [keyof typeof INTENSITY_UNITS, ...Array<keyof typeof INTENSITY_UNITS>],
);

/** Where a workout's activity type came from (D185, D187, D192). */
export const ActivityTypeBasis = z.enum(["aggregator_normalized", "provider_label"]);

/** The basis this program assigns to a stored value. It is not a supplied field (D185, D187). */
export const FieldBasis = z.strictObject({
  activity_type: ActivityTypeBasis.optional(),
  value: ValueBasis.optional(),
  route_summaries: z.literal("calculated_on_import").optional(),
  /** How a workout's machine was filled (D297). New in 3.0.0. */
  machine: z.enum(["source", "athlete", "preference_default", "assumed"]).optional(),
});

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

export const HeartRateSample = z.strictObject({
  offset_ms: z.number().int().nonnegative(),
  bpm: z.number().positive(),
});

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

export const RoutePoint = z.strictObject({
  recorded_at: UtcTimestamp,
  latitude_deg: z.number().gte(-90).lte(90),
  longitude_deg: z.number().gte(-180).lte(180),
  /** The time the source wrote, including its UTC offset. `recorded_at` is that instant in UTC. */
  input_timestamp: InputTimestampReceipt.optional(),
  supplied_fields: SuppliedFields.optional(),
});

export const SleepStageMinutes = z.record(z.string().min(1), z.number().nonnegative());

function isIanaTimeZone(value: string): boolean {
  try {
    new Intl.DateTimeFormat("en-US", { timeZone: value }).format();
    return true;
  } catch {
    return false;
  }
}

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
  /** The athlete's own preferences (D297). New in 3.0.0. */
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
});

export const SourceType = z.enum(["wearable", "export_file", "connector", "manual"]);

export const SourceData = z.strictObject({
  source_type: SourceType,
  data_writer: z.string().min(1),
  data_route: z.string().min(1),
  vendor: z.string().min(1).optional(),
  sensor_type: z.string().min(1).optional(),
  detail: z.string().min(1).optional(),
  supplied_fields: SuppliedFields.optional(),
});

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

export type PointMeasurementType = keyof typeof POINT_MEASUREMENT_UNITS;

export const PointMeasurementTypeSchema = z.enum(
  Object.keys(POINT_MEASUREMENT_UNITS) as [PointMeasurementType, ...PointMeasurementType[]],
);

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

export type SeriesQuantity = keyof typeof SERIES_QUANTITY_UNITS;

export const SeriesQuantitySchema = z.enum(
  Object.keys(SERIES_QUANTITY_UNITS) as [SeriesQuantity, ...SeriesQuantity[]],
);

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

export const WorkoutSessionSegment = z.strictObject({
  label: z.string().min(1),
  start_offset_ms: z.number().int().nonnegative().optional(),
  end_offset_ms: z.number().int().nonnegative().optional(),
  source_reported_summaries: z.array(SourceReportedSummary),
});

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
    /** New in 3.0.0 (D295, D296, D307). */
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

export const BenchmarkResultSegment = z.strictObject({
  label: z.string().min(1),
  score: Score.optional(),
});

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
    /** Injury and illness details (D310). New in 3.0.0. */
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

export const ReportedNutrient = z.strictObject({
  nutrient_name: z.string().min(1),
  amount: z.number(),
  unit: z.string().min(1),
});

export const ReportedNutritionItem = z.strictObject({
  food_description: z.string().min(1),
  amount: z.number().optional(),
  amount_unit: z.string().min(1).optional(),
  nutrients: z.array(ReportedNutrient).optional(),
});

export const NutritionEntryData = z.strictObject({
  reported_at: UtcTimestamp,
  input_reported_at: InputTimestampReceipt,
  reported_via: z.enum(["text", "voice", "photo"]),
  athlete_description: z.string().min(1),
  reported_items: z.array(ReportedNutritionItem),
  attachment_ids: z.array(RecordId).optional(),
});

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
    /** How long a power, distance, or energy test lasts (D304). New in 3.0.0. */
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

export const Confidence = z.enum(["low", "moderate", "high"]);

export const PredictionData = z.strictObject({
  ...authoredRecordFields,
  benchmark_definition_id: RecordId,
  predicted_score: Score,
  predicted_range: z.strictObject({ low: Score, high: Score }).optional(),
  confidence: Confidence,
  reasoning: z.string().min(1),
});

export const PredictionResultLinkData = z.strictObject({
  prediction: EvidenceReference,
  benchmark_result: EvidenceReference,
  created_by: RecordActor,
  linked_at: UtcTimestamp,
  content_version: z.number().int().positive(),
  status: AuthoredRecordStatus,
});

export const PredictionGradeData = z.strictObject({
  ...authoredRecordFields,
  prediction_result_link: EvidenceReference,
  signed_error: z.number(),
  absolute_error_percentage: z.number().nonnegative(),
  result_in_predicted_range: z.boolean(),
  predicted_score: Score,
  actual_score: Score,
});

export const PredictionErrorCause = z.strictObject({
  evidence: EvidenceReference,
  explanation: z.string().min(1),
});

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

export const TrainingPlanData = z.strictObject({
  ...authoredRecordFields,
  title: z.string().min(1),
  objective: z.string().min(1).optional(),
  start_date: CalendarDate.optional(),
  end_date: CalendarDate.optional(),
  /** The event the plan prepares for (D299). New in 3.0.0. */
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

/** Blocks nest at most two levels deep (D300). */
export const PlannedLeafBlock = z
  .strictObject({ ...plannedBlockFields, ...plannedBlockAdditions })
  .superRefine(addBlockIssues);
export const PlannedChildBlock = z
  .strictObject({ ...plannedBlockFields, blocks: z.array(PlannedLeafBlock).optional(), ...plannedBlockAdditions })
  .superRefine(addBlockIssues);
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
    /** The sport and machine of the whole session (D295). New in 3.0.0. */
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

export const CoachingNoteData = z.strictObject({
  ...authoredRecordFields,
  title: z.string().min(1).optional(),
  note: z.string().min(1),
  applies_from: CalendarDate.optional(),
  applies_to: CalendarDate.optional(),
});

export const SavedTrainingReviewData = z.strictObject({
  ...authoredRecordFields,
  period_start: CalendarDate,
  period_end: CalendarDate,
  summary: z.string().min(1),
  recommendations: z.array(z.string().min(1)).optional(),
});

export const GoalData = z.strictObject({
  ...authoredRecordFields,
  title: z.string().min(1),
  description: z.string().min(1).optional(),
  target_date: CalendarDate.optional(),
  target_benchmark_definition_id: RecordId.optional(),
  target_score: Score.optional(),
  /** The event this goal is for (D299). New in 3.0.0. */
  event_id: RecordId.optional(),
}).refine((value) => value.event_id === undefined || value.target_date === undefined, {
  path: ["target_date"],
  message: "A goal with an event takes its date from the event, so it has no target_date",
});

export const NutritionModelInterpretationData = z.strictObject({
  ...authoredRecordFields,
  nutrition_entry_id: RecordId,
  confidence: z.number().min(0).max(1),
  interpreted_items: z.array(ReportedNutritionItem),
  explanation: z.string().min(1).optional(),
});

// ---- 3.0.0: intensity_reference (spec section 4.3, D294, D318, D319) -----

export const IntensityBasis = z.enum(["test", "model", "device", "set", "recorded"]);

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

export const EventSegment = z.strictObject({
  label: z.string().min(1),
  sport: Sport,
  machine: Machine,
  machine_details: MachineDetails.optional(),
  distance_m: z.number().positive().optional(),
  expected_duration_s: z.number().positive().optional(),
});

export const KeyEffort = z.strictObject({
  description: z.string().min(1),
  after: After.optional(),
  expected_duration_s: z.number().positive().optional(),
});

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

export const RecordingBlockRef = z.strictObject({
  window_index: z.number().int().nonnegative(),
  part: z.number().int().nonnegative(),
  version: z.number().int().positive(),
  reading_count: z.number().int().positive(),
  first_offset_ms: z.number().int().nonnegative(),
  last_offset_ms: z.number().int().nonnegative(),
  sha256: Sha256,
});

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

export const AthleteProfileRecord = currentRecordVariant("athlete_profile", AthleteProfileData);
export const SourceRecord = currentRecordVariant("source", SourceData);
export const SourceDeviceRecord = currentRecordVariant("source_device", SourceDeviceData);
export const PointMeasurementRecord = currentRecordVariant(
  "point_measurement",
  PointMeasurementData,
);
export const MeasurementSampleRecord = currentRecordVariant(
  "measurement_sample",
  MeasurementSampleData,
);
export const SleepSessionRecord = currentRecordVariant("sleep_session", SleepSessionData);
export const WorkoutSessionRecord = currentRecordVariant("workout_session", WorkoutSessionData);
export const BenchmarkResultRecord = currentRecordVariant(
  "benchmark_result",
  BenchmarkResultData,
);
export const ProviderSummaryRecord = currentRecordVariant(
  "provider_summary",
  ProviderSummaryData,
);
export const ProviderScoreRecord = currentRecordVariant("provider_score", ProviderScoreData);
export const AthleteReportRecord = currentRecordVariant("athlete_report", AthleteReportData);
export const NutritionEntryRecord = currentRecordVariant("nutrition_entry", NutritionEntryData);
export const AttachmentRecord = currentRecordVariant("attachment", AttachmentData);
export const BenchmarkDefinitionRecord = currentRecordVariant(
  "benchmark_definition",
  BenchmarkDefinitionData,
);
export const PredictionRecord = currentRecordVariant("prediction", PredictionData);
export const PredictionResultLinkRecord = currentRecordVariant(
  "prediction_result_link",
  PredictionResultLinkData,
);
export const PredictionGradeRecord = currentRecordVariant(
  "prediction_grade",
  PredictionGradeData,
);
export const PredictionErrorAnalysisRecord = currentRecordVariant(
  "prediction_error_analysis",
  PredictionErrorAnalysisData,
);
export const TrainingPlanRecord = currentRecordVariant("training_plan", TrainingPlanData);
export const PlannedSessionRecord = currentRecordVariant("planned_session", PlannedSessionData);
export const CoachingNoteRecord = currentRecordVariant("coaching_note", CoachingNoteData);
export const SavedTrainingReviewRecord = currentRecordVariant(
  "saved_training_review",
  SavedTrainingReviewData,
);
export const GoalRecord = currentRecordVariant("goal", GoalData);
export const NutritionModelInterpretationRecord = currentRecordVariant(
  "nutrition_model_interpretation",
  NutritionModelInterpretationData,
);
export const IntensityReferenceRecord = currentRecordVariant("intensity_reference", IntensityReferenceData);
export const EventRecord = currentRecordVariant("event", EventData);
export const ApprovalRecord = currentRecordVariant("approval", ApprovalData);
export const CalculationResultRecord = currentRecordVariant("calculation_result", CalculationResultData);
export const DeviceRecordingRecord = currentRecordVariant("device_recording", DeviceRecordingData);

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
] as const;

export const NonSampleRecord = z.discriminatedUnion("record_type", nonSampleRecordSchemas);

export const CurrentRecord = z.discriminatedUnion("record_type", [
  ...nonSampleRecordSchemas,
  MeasurementSampleRecord,
]);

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

export const AthleteProfileRevision = recordRevisionVariant(
  "athlete_profile",
  AthleteProfileData,
);
export const SourceRevision = recordRevisionVariant("source", SourceData);
export const SourceDeviceRevision = recordRevisionVariant("source_device", SourceDeviceData);
export const PointMeasurementRevision = recordRevisionVariant(
  "point_measurement",
  PointMeasurementData,
);
export const MeasurementSampleRevision = recordRevisionVariant(
  "measurement_sample",
  MeasurementSampleData,
);
export const SleepSessionRevision = recordRevisionVariant("sleep_session", SleepSessionData);
export const WorkoutSessionRevision = recordRevisionVariant(
  "workout_session",
  WorkoutSessionData,
);
export const BenchmarkResultRevision = recordRevisionVariant(
  "benchmark_result",
  BenchmarkResultData,
);
export const ProviderSummaryRevision = recordRevisionVariant(
  "provider_summary",
  ProviderSummaryData,
);
export const ProviderScoreRevision = recordRevisionVariant("provider_score", ProviderScoreData);
export const AthleteReportRevision = recordRevisionVariant("athlete_report", AthleteReportData);
export const NutritionEntryRevision = recordRevisionVariant(
  "nutrition_entry",
  NutritionEntryData,
);
export const AttachmentRevision = recordRevisionVariant("attachment", AttachmentData);
export const BenchmarkDefinitionRevision = recordRevisionVariant(
  "benchmark_definition",
  BenchmarkDefinitionData,
);
export const PredictionRevision = recordRevisionVariant("prediction", PredictionData);
export const PredictionResultLinkRevision = recordRevisionVariant(
  "prediction_result_link",
  PredictionResultLinkData,
);
export const PredictionGradeRevision = recordRevisionVariant(
  "prediction_grade",
  PredictionGradeData,
);
export const PredictionErrorAnalysisRevision = recordRevisionVariant(
  "prediction_error_analysis",
  PredictionErrorAnalysisData,
);
export const TrainingPlanRevision = recordRevisionVariant("training_plan", TrainingPlanData);
export const PlannedSessionRevision = recordRevisionVariant(
  "planned_session",
  PlannedSessionData,
);
export const CoachingNoteRevision = recordRevisionVariant("coaching_note", CoachingNoteData);
export const SavedTrainingReviewRevision = recordRevisionVariant(
  "saved_training_review",
  SavedTrainingReviewData,
);
export const GoalRevision = recordRevisionVariant("goal", GoalData);
export const NutritionModelInterpretationRevision = recordRevisionVariant(
  "nutrition_model_interpretation",
  NutritionModelInterpretationData,
);
export const IntensityReferenceRevision = recordRevisionVariant("intensity_reference", IntensityReferenceData);
export const EventRevision = recordRevisionVariant("event", EventData);
export const ApprovalRevision = recordRevisionVariant("approval", ApprovalData);
export const CalculationResultRevision = recordRevisionVariant("calculation_result", CalculationResultData);
export const DeviceRecordingRevision = recordRevisionVariant("device_recording", DeviceRecordingData);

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
] as const;

export const NonSampleRecordRevision = z.union(nonSampleRevisionSchemas);

export const RecordRevision = z.union([
  ...nonSampleRevisionSchemas,
  MeasurementSampleRevision,
]);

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

export const ErasureReasonCode = z.enum([
  "athlete_request",
  "legal_requirement",
  "recorded_in_error",
  "other",
]);

export const RecordErasureMarker = z.strictObject({
  record_id: RecordId,
  erased_at: UtcTimestamp,
  reason_code: ErasureReasonCode,
});

export const RecordImportKey = z.strictObject({
  record_id: RecordId,
  match_key_method: z.string().min(1),
  match_key: z.string().min(1),
  imported_at: UtcTimestamp,
});

export const PackageRelativePath = z
  .string()
  .min(1)
  .regex(
    /^(?!\/)(?!.*\\)(?!.*(?:^|\/)\.\.(?:\/|$)).+$/,
    "Package path must be relative and cannot traverse parent directories",
  );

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
  });

/** The record types that first appear in 3.0.0. */
const RECORD_TYPES_FROM_3_0_0: readonly string[] = [
  "intensity_reference",
  "event",
  "approval",
  "calculation_result",
  "device_recording",
];

export const ManifestFile = z.strictObject({
  file: PackageRelativePath,
  sha256: Sha256,
  byte_count: z.number().int().nonnegative(),
});

export const ManifestRecordCount = z.strictObject({
  record_type: RecordType,
  current_record_count: z.number().int().nonnegative(),
  revision_count: z.number().int().nonnegative(),
  deletion_count: z.number().int().nonnegative(),
  import_key_count: z.number().int().nonnegative(),
});

export const ExportManifest = z.strictObject({
  athleticstandard_version: RecordFormatVersion,
  source_database_id: DatabaseId,
  database_revision: z.number().int().nonnegative(),
  exported_at: UtcTimestamp.optional(),
  files: z.array(ManifestFile),
  record_counts: z.array(ManifestRecordCount),
  erasure_marker_count: z.number().int().nonnegative(),
});

export type RecordIdT = z.infer<typeof RecordId>;
export type EvidenceReferenceT = z.infer<typeof EvidenceReference>;
export type RecordActorT = z.infer<typeof RecordActor>;
export type AuthoredRecordAuthorT = z.infer<typeof AuthoredRecordAuthor>;
export type InputTimestampReceiptT = z.infer<typeof InputTimestampReceipt>;
export type ProviderReportingPeriodT = z.infer<typeof ProviderReportingPeriod>;
export type CurrentRecordT = z.infer<typeof CurrentRecord>;
export type NonSampleRecordT = z.infer<typeof NonSampleRecord>;
export type RecordRevisionT = z.infer<typeof RecordRevision>;
export type RecordDeletionT = z.infer<typeof RecordDeletion>;
export type RecordErasureMarkerT = z.infer<typeof RecordErasureMarker>;
export type RecordImportKeyT = z.infer<typeof RecordImportKey>;
export type MeasurementSeriesFileT = z.infer<typeof MeasurementSeriesFile>;
export type AthleticStandardPackageT = z.infer<typeof AthleticStandardPackage>;
export type ExportManifestT = z.infer<typeof ExportManifest>;
