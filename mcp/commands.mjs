// The native CLI owns names, required arguments, defaults and repeatable
// options. Each input also needs a decision about *who* may supply it.
import inventory from "./commands.json" with { type: "json" };
import { check } from "./common.mjs";

export const toolName = (command) => command.replace(/[ -]/g, "_");
export const commands = new Map(inventory.filter((r) => r.action).map((r) => [toolName(r.command), r]));
export const sharedTools = new Map([
  ["ath records list", "list_records"],
  ["ath records show", "get_record_history"],
  ["ath stats", "get_record_counts"],
  ["ath calculate", "calculate"],
  ["ath series", "list_measurements"],
  ["ath recordings", "get_recording"],
  ["ath lookup", "get_record"],
]);
const immediate = new Set([
  ...sharedTools.keys(),
  "ath",
  "ath connect list",
  "ath connect status",
  "ath sync status",
]);
const privateKeys = new Set([
  "arg.file",
  "arg.path",
  "arg.directory",
  "arg.url",
  "opt.file",
  "opt.yes",
  "opt.base_url",
  "opt.attachment",
  "opt.share",
  "opt.agent",
  "opt.issuer",
  "opt.redirect_uri",
  "opt.data",
  "opt.confirm_erasure",
  "opt.confirm_migration",
  "opt.confirm_revision_align",
]);
const publicKeys = new Set([
  "arg.name",
  "arg.gateway",
  "arg.provider",
  "arg.entry",
  "arg.result-id",
  "arg.session-id",
  "arg.quantity",
  "arg.recording",
  "arg.record-id",
  "arg.reference",
  "arg.calculation",
  "arg.operation",
  "arg.benchmark",
  "arg.prediction-id",
  "opt.version",
  "opt.update",
  "opt.name",
  "opt.birth_year",
  "opt.sex",
  "opt.units",
  "opt.timezone",
  "opt.empty",
  "opt.skill",
  "opt.json",
  "opt.default",
  "opt.gateway",
  "opt.mapping",
  "opt.client_id",
  "opt.all",
  "opt.from",
  "opt.to",
  "opt.date",
  "opt.benchmark",
  "opt.at",
  "opt.answer",
  "opt.assume",
  "opt.dry_run",
  "opt.revision",
  "opt.source",
  "opt.limit",
  "opt.raw",
  "opt.quantity",
  "opt.type",
  "opt.include_deleted",
  "opt.history",
  "opt.links",
  "opt.validate_export",
  "opt.record",
  "opt.set",
  "opt.save",
  "opt.record_kind",
  "opt.period_type",
  "opt.compare_source",
  "opt.other_quantity",
  "opt.session",
  "opt.group",
  "opt.model",
  "opt.as_of",
  "opt.result",
  "opt.calculation_version",
  "opt.reason",
  "opt.choice",
  "opt.exported_at",
  "opt.athlete",
  "opt.keep",
  "opt.write",
  "opt.from_revision",
]);
export function inputName(command, key) {
  if (privateKeys.has(key) || (command === "ath host connect" && key === "opt.to")) return;
  check(publicKeys.has(key), "Classify the new command input before offering it in chat.");
  if (key === "opt.skill") return "no_skill";
  return key.slice(4).replaceAll("-", "_");
}
const namePattern = "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,119}$";
const upload = {
  type: "object",
  additionalProperties: false,
  required: ["name", "data_base64"],
  properties: {
    name: {
      type: "string",
      pattern: "^[a-zA-Z0-9][a-zA-Z0-9_. -]{0,149}$",
      description: "File name only. Never a path or URL.",
    },
    data_base64: {
      type: "string",
      minLength: 4,
      maxLength: 34952536,
      description: "Original file bytes as base64. Never invent file contents.",
    },
  },
};
const descriptions = {
  ath: "Show the installed version. Set update only to request an update on this computer.",
  ath_log:
    "Log a workout, result, measurement, meal or note. For a photo, read it first, ask about unclear scores, then send the workout, entry or records and the original attachments if available. Never infer missing results.",
  ath_correct:
    "Suggest permitted workout changes by ID and revision. For other edits the owner supplies the replacement on their device. Private names use rename_workout.",
  ath_stats: "Count shared records by type. A private review shows the full database statistics.",
  ath_records_list:
    "List shared records by type. Use the returned next token as after. Deleted records and unfiltered lists require private review.",
  ath_records_show:
    "Read a shared record and optionally its history. Links and private revisions require review.",
  ath_lookup: "Look up a shared record by ID. Other references need private review.",
  ath_recordings: "Read one shared recording by ID. Searches and extra filters require private review.",
  ath_series:
    "Read shared device samples with raw, or summarize each day with a time zone. Private options open a review.",
  ath_connect_status:
    "List providers connected to this record. The athlete decides whether to share provider names and schedules.",
  ath_sync_status:
    "Check scheduled imports for this record. The athlete decides whether to share provider names and schedules.",
  ath_import:
    "Preview and import an uploaded provider file. The athlete can also choose a file or a complete backup on their computer.",
  ath_export: "Ask for a backup or a filtered copy. The athlete chooses the destination and keeps the file.",
};
export const inputs = new Map();
export function commandTools(tool, requestId, changes) {
  return Array.from(commands, ([name, row]) => {
    const properties = { request_id: requestId };
    const required = immediate.has(row.command) ? [] : ["request_id"];
    const bindings = new Map();
    for (const [prefix, fields] of [
      ["arg.", row.arguments],
      ["opt.", row.options],
    ]) {
      for (const field of fields) {
        const key = prefix + field.name;
        const param = inputName(row.command, key);
        if (!param) continue;
        const text = { type: "string", minLength: 1, maxLength: param === "entry" ? 200000 : 4096 };
        if (key === "arg.calculation" || key === "opt.mapping" || key === "arg.name")
          text.pattern = namePattern;
        let schema =
          field.flag && !field.value
            ? { type: "boolean" }
            : field.parser === "PositiveInteger"
              ? { type: "integer", minimum: 1, maximum: Number.MAX_SAFE_INTEGER }
              : text;
        if (field.repeatable || (field.variadic && param !== "entry"))
          schema = { type: "array", items: schema, minItems: 1, maxItems: 100 };
        properties[param] = { ...schema, description: field.description };
        if (field.required) required.push(param);
        bindings.set(param, key);
      }
    }
    inputs.set(name, bindings);
    if (immediate.has(row.command))
      properties.private_review = {
        type: "boolean",
        description: "Show the full command and output only to the athlete on their device.",
      };
    if (name === "ath_records_list" || name === "ath_series")
      properties.after = {
        type: "string",
        maxLength: 128,
        description: "Use the last shared page's next token without changing other inputs.",
      };
    if (name === "ath_log") {
      const timestamp = {
        type: "string",
        pattern: "^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}[.][0-9]{3}Z$",
      };
      const text = { type: "string", minLength: 1, maxLength: 8192 };
      properties.workout = {
        type: "object",
        additionalProperties: false,
        required: ["activity_type", "start_at", "end_at"],
        description:
          "One completed manual workout. Ask for missing times. Use UTC with milliseconds. Include one item for each strength set.",
        properties: {
          activity_type: text,
          start_at: timestamp,
          end_at: timestamp,
          name: text,
          description: text,
          text_result: text,
          sport: {
            type: "string",
            enum: [
              "running",
              "walking",
              "cycling",
              "swimming",
              "rowing",
              "cross_country_skiing",
              "strength",
              "functional_fitness",
              "other",
            ],
          },
          machine: {
            type: "string",
            enum: [
              "none",
              "treadmill",
              "stationary_bike",
              "air_bike",
              "rowing_machine",
              "ski_erg",
              "other",
              "unknown",
            ],
          },
          sets: {
            type: "array",
            minItems: 1,
            maxItems: 1000,
            items: {
              type: "object",
              additionalProperties: false,
              required: ["reps", "weight", "weight_unit"],
              properties: {
                movement: text,
                reps: { type: "number", exclusiveMinimum: 0 },
                weight: { type: "number", exclusiveMinimum: 0 },
                weight_unit: text,
                load_basis: { type: "string", enum: ["total", "per_implement"] },
                implement_count: { type: "integer", minimum: 1 },
              },
            },
          },
        },
      };
      properties.entry.description =
        "An entry in the athlete's own words, such as Fran in 4:41 rx. Use one of entry, workout or records.";
      properties.records = {
        type: "array",
        minItems: 1,
        maxItems: 100,
        items: {
          type: "object",
          required: ["record_type", "data"],
          additionalProperties: false,
          properties: {
            record_type: { type: "string" },
            data: { type: "object" },
            record_id: { type: "string" },
            created_at: { type: "string" },
            extensions: { type: "object" },
            current_revision: { type: "integer", const: 1 },
            is_deleted: { type: "boolean", const: false },
          },
        },
        description: "Structured ath log batch. Use measured sources only for measured entries.",
      };
      properties.pick_files = {
        type: "boolean",
        description: "Ask the athlete to choose original files if the chat cannot send their bytes.",
      };
    }
    if (name === "ath_correct") properties.changes = changes;
    if (name === "ath_log" || name === "ath_correct")
      properties.attachments = {
        type: "array",
        items: upload,
        minItems: 1,
        maxItems: 8,
        description: "Original PNG, JPEG, WebP or PDF files, up to 25 MiB in total.",
      };
    if (name === "ath_import") properties.upload = upload;
    if (name === "ath_sync_on")
      properties.until = {
        type: "string",
        pattern: "^[0-9]{4}-[0-9]{2}-[0-9]{2}$",
        description: "Stop scheduled pulls at midnight UTC on this date.",
      };
    const description = descriptions[name] || row.description.replace(/^./, (s) => s.toUpperCase()) + ".";
    const suffix = immediate.has(row.command)
      ? ""
      : " The athlete reviews this request. Check request_status with the same request_id.";
    const entry = tool(
      name,
      description + suffix,
      properties,
      required,
      immediate.has(row.command) && name !== "ath",
    );
    entry.annotations.destructiveHint = [
      "ath",
      "ath_correct",
      "ath_delete",
      "ath_erase",
      "ath_repair",
      "ath_disconnect",
      "ath_key_clear",
      "ath_host_disconnect",
      "ath_host_sync",
      "ath_host_resolve",
      "ath_import",
      "ath_conflicts_resolve",
      "ath_migrate",
      "ath_sync_off",
      "ath_key_set",
    ].includes(name);
    entry.annotations.idempotentHint = entry.annotations.readOnlyHint;
    return entry;
  });
}

// A field from the model is a suggestion for a specific operation. Unknown
// keys, option-like values and extra lines cannot become CLI arguments.
export function suggestions(name, args) {
  const values = {};
  for (const [param, key] of inputs.get(name)) {
    const value = args[param];
    if (value == null || value === false) continue;
    if (key === "arg.entry") {
      check(!value.includes("\0") && !value.startsWith("-") && value.trim(), "Provide a log entry.");
      values[key] = value;
    } else if (value === true) values[key] = true;
    else {
      const parts = (Array.isArray(value) ? value : [value]).map(String);
      check(
        parts.every((v) => !/[\x00\r\n]/.test(v) && !v.startsWith("-")),
        "Use individual values without command flags.",
      );
      values[key] = parts.join("\n");
    }
  }
  if (name === "ath_log") {
    check(
      [args.entry, args.workout, args.records].filter(Boolean).length === 1,
      "Provide one of entry, workout or records.",
    );
    check(!args.benchmark || args.entry, "A benchmark name needs an entry.");
    if (args.workout) values.stdin = JSON.stringify(args.workout);
    if (args.records) values.stdin = JSON.stringify(args.records);
    check(!(args.pick_files && args.attachments), "Choose one way to attach the files.");
  }
  if (args.until) values.until = args.until;
  check(Buffer.byteLength(JSON.stringify(values)) <= 200000, "Send a smaller request or split the batch.");
  return values;
}
