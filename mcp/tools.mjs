import { commandTools, commands } from "./commands.mjs";
import Ajv from "ajv";
import { check } from "./common.mjs";

const page = {
  limit: { type: "integer", minimum: 1, maximum: 100, description: "Number of records per page." },
  after: { type: "string", maxLength: 128, description: "Return the previous page's next token unchanged." },
};
const record_id = { type: "string", pattern: "^[a-f0-9-]{36}$" };
const record_type = { type: "string", pattern: "^[a-z_]{1,64}$" };
export function tool(name, description, properties, required = [], readOnly = true) {
  return {
    name,
    description,
    inputSchema: { type: "object", properties, required, additionalProperties: false },
    annotations: { readOnlyHint: readOnly, openWorldHint: true },
  };
}
const request_id = {
  type: "string",
  minLength: 8,
  maxLength: 100,
  pattern: "^[a-zA-Z0-9_-]+$",
  description: "A unique request ID. Reuse it only to check the same request.",
};
const edit = { request_id, record_id, expected_revision: { type: "integer", minimum: 1 } };
const command = { type: "string", pattern: "^ath( [a-z-]+){0,2}$", maxLength: 64 };
const quantity = { type: "string", pattern: "^[a-z][a-z0-9_]{0,99}$" };
const bound = {
  type: "string",
  maxLength: 32,
  description: "A calendar date with time_zone, or a UTC instant.",
};
const instant = {
  type: "string",
  pattern: "^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}[.][0-9]{3}Z$",
};
export const tools = [
  tool(
    "get_access",
    "List the categories, dates and actions approved for this app on the selected record.",
    {},
  ),
  tool("get_record_counts", "Count only visible current records, by type. Omit record_type for all types.", {
    record_type,
  }),
  tool(
    "get_record_history",
    "Read the current shared fields and visible earlier revisions of one entry.",
    { record_id },
    ["record_id"],
  ),
  tool(
    "get_recording",
    "Read one shared device recording with its start, offsets in milliseconds and values.",
    { record_id },
    ["record_id"],
  ),
  tool(
    "list_measurements",
    "Read shared device samples or point measurements, with original units, source and time. Use UTC bounds with milliseconds.",
    {
      ...page,
      quantity,
      record_type: {
        type: "string",
        enum: ["measurement_sample", "point_measurement"],
        default: "measurement_sample",
      },
      source_id: record_id,
      from: instant,
      to: instant,
    },
    ["quantity"],
  ),
  tool(
    "calculate",
    "Run a range calculation on shared measurements. Returns results, units, sources and input revisions. Supply time_zone for calendar dates.",
    {
      operation: {
        type: "string",
        enum: [
          "summary",
          "baseline",
          "trend",
          "coverage",
          "compare-sources",
          "correlation",
          "workout-drift",
          "provider-period-summary",
        ],
      },
      quantity,
      record_kind: {
        type: "string",
        enum: ["measurement", "provider-score", "provider-summary", "session-summary"],
      },
      period_type: quantity,
      source_id: record_id,
      compare_source_id: record_id,
      other_quantity: quantity,
      workout_session_id: record_id,
      from: bound,
      to: bound,
      time_zone: { type: "string", maxLength: 80 },
      group: { type: "string", enum: ["none", "day", "week", "month"] },
    },
    ["operation", "quantity"],
  ),
  tool("list_workflows", "List the tasks the athlete can complete privately on their paired device.", {}),
  tool(
    "describe_workflow",
    "Show the native command's inputs, defaults and owner review requirements.",
    { command },
    ["command"],
  ),
  tool(
    "start_workflow",
    "Ask the athlete to complete a task on the paired device. Only the task name and request ID are accepted. The result stays with the athlete.",
    { command, request_id },
    ["command", "request_id"],
    false,
  ),
  tool(
    "correct_workout",
    "Preview a change to permitted workout fields. The athlete confirms on their device.",
    {
      ...edit,
      changes: {
        type: "object",
        minProperties: 1,
        additionalProperties: false,
        properties: {
          activity_type: { type: "string", minLength: 1, maxLength: 100 },
          sport: { type: "string", maxLength: 60 },
          machine: { type: "string", maxLength: 60 },
        },
      },
    },
    [...Object.keys(edit), "changes"],
    false,
  ),
  tool(
    "rename_workout",
    "Ask the owner to enter and confirm a private name in Athletic Standard. No name is sent here.",
    edit,
    Object.keys(edit),
    false,
  ),
  tool("request_status", "Check a request after review or a lost response.", { request_id }, ["request_id"]),
  tool("list_workout_summaries", "Read approved workout summaries in creation order.", page),
  tool(
    "list_records",
    "Read a page of records with only the fields shared with this app.",
    { ...page, record_type },
    ["record_type"],
  ),
  tool("get_record", "Read the current shared fields of one record.", { record_id }, ["record_id"]),
];
tools.push(
  ...commandTools(
    tool,
    request_id,
    tools.find((t) => t.name === "correct_workout").inputSchema.properties.changes,
  ),
);
export const views = [
  ["workouts", "Shared workouts", ["list_workout_summaries"]],
  [
    "readings",
    "Shared readings and calculations",
    ["list_measurements", "calculate", "ath_series", "ath_calculate"],
  ],
  [
    "request",
    "Request review and status",
    [
      "start_workflow",
      "correct_workout",
      "rename_workout",
      "request_status",
      ...[...commands.keys()].filter(
        (n) =>
          ![
            "ath",
            "ath_stats",
            "ath_records_list",
            "ath_records_show",
            "ath_lookup",
            "ath_recordings",
            "ath_connect_list",
            "ath_series",
            "ath_calculate",
            "ath_connect_status",
            "ath_sync_status",
          ].includes(n),
      ),
    ],
  ],
].map(([path, name, names]) => {
  const uri = "ui://athletic-standard/" + path + ".html";
  for (const tool of tools) if (names.includes(tool.name)) tool._meta = { ui: { resourceUri: uri } };
  return { uri, name, mimeType: "text/html;profile=mcp-app" };
});
const ajv = new Ajv({ ownProperties: true });
const checks = new Map(tools.map((t) => [t.name, ajv.compile(t.inputSchema)]));
export function validate(name, args) {
  const valid = checks.get(name);
  check(valid, "Unknown tool. Check tools/list.");
  if (!valid(args)) {
    const problem = valid.errors?.[0];
    const field = problem?.params?.missingProperty ?? problem?.instancePath?.slice(1);
    // Do not repeat an unexpected argument or its value back to the client.
    check(
      false,
      field
        ? "Check " + field + ". " + problem.message + "."
        : "Check the inputs for " + name + " in tools/list.",
    );
  }
}
export function result(data) {
  const text = data.request_id
    ? [
        "Request " + data.request_id + " · " + data.status,
        ...(data.preview ?? []).map(
          ({ field, from, to }) => field + " · " + (from ?? "Not set") + " → " + to,
        ),
        data.review_url && "Review on the paired computer at " + data.review_url,
        data.review_in_browser && "Review this request in your browser on this computer.",
        data.message,
        data.records && JSON.stringify(data.records, null, 2),
        data.result && JSON.stringify(data.result, null, 2),
        data.revision && "Saved revision " + data.revision,
      ]
        .filter(Boolean)
        .join("\n")
    : data.measurements
      ? data.measurements
          .map(({ data: d }) =>
            [
              d.recorded_at ?? "No timestamp",
              d.quantity,
              d.value.standard_value + " " + d.value.standard_unit,
              d.source_id,
            ].join(" · "),
          )
          .join("\n") || "No shared readings."
      : data.workouts
        ? data.workouts
            .map((w) => w.start_at + " · " + (w.activity_type || "Workout") + " · revision " + w.revision)
            .join("\n") || "No shared workouts."
        : JSON.stringify(data, null, 2);
  return { content: [{ type: "text", text }], structuredContent: data };
}
