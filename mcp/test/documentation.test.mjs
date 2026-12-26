import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync, copyFileSync, chmodSync } from "node:fs";
import { join } from "node:path";
import { lab } from "./lab.mjs";
import { bridge } from "../common.mjs";

const read = (name) =>
  readFileSync(new URL("../../docs/developers/" + name + ".mdx", import.meta.url), "utf8");
const examples = (doc) =>
  Array.from(doc.matchAll(/\x60{3}json[^\n]*\n([\s\S]*?)\x60{3}/g), (m) => JSON.parse(m[1]));
test("published tool examples, permissions and task links agree with the running connector", async (t) => {
  const { connect, folder } = await lab(t);
  const { owner, call, session, options } = await connect();
  const reference = read("api/mcp-tools");
  const [, config, , extra] = examples(read("ai/mcp-setup"));
  const [workouts, edit, pending, rename, squat, stats, completed] = examples(reference);
  const path = join(folder, "example.ath.sqlite");
  copyFileSync(new URL("../../examples/demo-athlete/athlete.ath.sqlite", import.meta.url), path);
  chmodSync(path, 0o600);
  const source = { ...config.sources[0], path };
  options.sources.push(source);
  await owner("select", { index: 4 });
  const { tools } = await session.listTools();
  const { resources } = await session.listResources();
  assert.equal(resources.length, 3);
  for (const tool of tools) {
    assert.ok(reference.includes('<Accordion title="' + tool.name + '">'), tool.name);
    if (tool._meta?.ui) assert.ok(resources.some((resource) => resource.uri === tool._meta.ui.resourceUri));
  }
  for (const resource of resources) {
    const {
      contents: [view],
    } = await session.readResource({ uri: resource.uri });
    assert.doesNotMatch(view.text, /innerHTML|eval\(|fetch\(|Morning run/);
    assert.deepEqual(view._meta.ui.csp, { connectDomains: [], resourceDomains: [] });
  }
  await assert.rejects(session.readResource({ uri: "ui://athletic-standard/other.html" }));
  const catalog = await bridge({ op: "inventory" });
  const documented = [...reference.matchAll(/\[\x60(ath(?: [a-z-]+)*)\x60\]\(\/cli[^)]*\)/g)].map(
    (m) => m[1],
  );
  assert.deepEqual(
    documented.sort(),
    catalog
      .filter((row) => row.action)
      .map((row) => row.command)
      .sort(),
  );
  assert.deepEqual(await call("list_workout_summaries", { limit: 1 }), workouts);
  assert.deepEqual(await call("get_record_counts", { record_type: "workout_session" }), {
    counts: { workout_session: 1 },
    total: 1,
  });
  const query = { operation: "summary", quantity: "hrv_rmssd" };
  const record_id = "01890f3e-e7d3-7cc0-88c8-000000000024";
  await assert.rejects(call("calculate", query));
  await assert.rejects(call("get_recording", { record_id }));
  source.access.permissions.push(...extra);
  await owner("select", { index: 4 });
  const result = await call("calculate", query);
  assert.equal(result.input.record_count, 1);
  assert.equal(result.result[0].mean, 64);
  const { measurements } = await call("list_measurements", {
    quantity: query.quantity,
    record_type: "point_measurement",
  });
  assert.equal(measurements[0].data.value.standard_value, 64);
  assert.equal((await call("get_recording", { record_id })).values.length, 139);
  await owner("select", { index: 4, allowed: ["completed_workouts"] });
  await assert.rejects(call("get_recording", { record_id }));
  await assert.rejects(call("calculate", query));
  const request = await call("correct_workout", edit);
  assert.deepEqual({ ...request, review_url: pending.review_url }, pending);
  await owner("cancel", edit);
  assert.equal((await call("rename_workout", rename)).status, "pending");
  await owner("cancel", rename);
  const proposed = await call("ath_log", squat);
  assert.equal(proposed.status, "pending");
  const form = (await owner("preview", { request_id: squat.request_id })).form;
  assert.deepEqual(JSON.parse(form.values.stdin), squat.workout);
  assert.equal(form.pick_files, true);
  await owner("cancel", { request_id: squat.request_id });
  await call("start_workflow", stats);
  await owner("preview", stats);
  const { confirmation } = await owner("prepare", { ...stats, values: {} });
  await owner("confirm", { ...stats, confirmation });
  assert.deepEqual(await call("request_status", { request_id: stats.request_id }), completed);
});

test("every tool has a working example, its public inputs and an explanation of the reply", async (t) => {
  const { connect, folder } = await lab(t);
  const { owner, call, session, options } = await connect();
  const [, config, , extra] = examples(read("ai/mcp-setup"));
  const path = join(folder, "tool-examples.ath.sqlite");
  copyFileSync(new URL("../../examples/demo-athlete/athlete.ath.sqlite", import.meta.url), path);
  chmodSync(path, 0o600);
  const source = { ...config.sources[0], path };
  source.access.permissions.push(...extra);
  const index = options.sources.push(source) - 1;
  await owner("select", { index });

  const { tools } = await session.listTools();
  const sections = read("api/mcp-tools").split("## Find a task\n")[1];
  const entries = [...sections.matchAll(/<Accordion title="(\w+)">([\s\S]*?)<\/Accordion>/g)];
  assert.deepEqual(entries.map((m) => m[1]).sort(), tools.map((tool) => tool.name).sort());
  const pending = new Set();
  for (const [, name, body] of entries) {
    const { properties, required } = tools.find((tool) => tool.name === name).inputSchema;
    const fields = (label) => {
      const line = body.split("\n").find((line) => line.includes("**" + label + "**")) ?? "";
      return [...line.matchAll(/\x60(\w+)\x60/g)].map((match) => match[1]).sort();
    };
    assert.deepEqual(fields("Required"), [...required].sort(), name);
    assert.deepEqual(
      fields("Optional"),
      Object.keys(properties)
        .filter((k) => !required.includes(k))
        .sort(),
      name,
    );
    assert.match(body, /\*\*Reply\*\* \S+/, name);
    const inputs = examples(body);
    assert.equal(inputs.length, 1, name);
    // Run the documented call. Never approve changes or enter owner-only details here.
    const answer = await call(name, inputs[0]);
    assert.ok(answer, name);
    if (name === "request_status") {
      assert.ok(pending.has(inputs[0].request_id));
      assert.equal(answer.status, "pending");
    } else if (answer.status === "pending") {
      assert.ok(!pending.has(answer.request_id), name);
      pending.add(answer.request_id);
    } else {
      assert.ok(!required.includes("request_id"), name);
    }
  }
  for (const request_id of pending) await owner("cancel", { request_id });
});
