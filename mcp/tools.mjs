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
export const tools = [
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
export const view = {
  uri: "ui://athletic-standard/workouts.html",
  name: "Shared workouts",
  mimeType: "text/html;profile=mcp-app",
};
tools.find((t) => t.name === "list_workout_summaries")._meta = { ui: { resourceUri: view.uri } };
const ajv = new Ajv({ ownProperties: true });
const checks = new Map(tools.map((t) => [t.name, ajv.compile(t.inputSchema)]));
export function validate(name, args) {
  check(checks.get(name)?.(args), "Check the tool name and arguments.");
}
export function result(data) {
  const text = data.workouts
    ? data.workouts
        .map((w) => w.start_at + " · " + (w.activity_type || "Workout") + " · revision " + w.revision)
        .join("\n") || "No shared workouts."
    : JSON.stringify(data, null, 2);
  return { content: [{ type: "text", text }], structuredContent: data };
}
