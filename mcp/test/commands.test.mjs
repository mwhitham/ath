import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { bridge, id } from "../common.mjs";
import { commands, inputs, toolName } from "../commands.mjs";
import inventory from "../commands.json" with { type: "json" };
import { lab, run, grant } from "./lab.mjs";
import { tools } from "../tools.mjs";

const png = readFileSync(
  new URL(
    "../../tests/fixtures/version-2-1-0/attachments/01890f3e-e7d3-7cc0-88c8-00000000000e.png",
    import.meta.url,
  ),
);
const photo = { name: "whiteboard.png", data_base64: png.toString("base64") };
const heart = { ...grant, category: "daily_heart", operations: ["read"] };
const route = { ...heart, category: "location", detail: "detail" };

test("the relay knows every native action, with reviewed input types and no raw command arguments", async () => {
  const rows = await bridge({ op: "inventory" });
  assert.deepEqual(inventory, rows, "Rebuild ath-bridge and run node mcp/generate-commands.mjs");
  const actions = rows.filter((r) => r.action);
  assert.equal(commands.size, actions.length);
  assert.equal(new Set(tools.map((t) => t.name)).size, tools.length);
  for (const row of actions) {
    const name = toolName(row.command);
    assert.equal(commands.get(name).command, row.command);
    const spec = tools.find((t) => t.name === name).inputSchema;
    assert.equal(spec.additionalProperties, false);
    for (const p of [
      "argv",
      "args",
      "file",
      "path",
      "directory",
      "base_url",
      "yes",
      "confirmation",
      "secret",
      "agent",
      "confirm_erasure",
      "confirm_migration",
      "confirm_revision_align",
      "owner",
      "token",
      "url",
      "redirect_uri",
    ])
      assert.ok(!Object.hasOwn(spec.properties, p), name + " " + p);
    for (const [param, key] of inputs.get(name)) {
      const field = (key.startsWith("arg.") ? row.arguments : row.options).find(
        (f) => f.name === key.slice(4),
      );
      assert.ok(field);
      assert.equal(spec.required.includes(param), field.required);
      if (field.repeatable) assert.equal(spec.properties[param].type, "array");
      if (field.parser === "PositiveInteger") assert.equal(spec.properties[param].type, "integer");
    }
  }
});

for (const index of [0, 1, 2]) {
  test("chat reads return shared answers, pagination and provider choices on source " + index, async (t) => {
    const { connect, workouts, routes, path } = await lab(t, { extraPoints: true });
    const { call, owner } = await connect(0, [grant, heart, route]);
    await owner("select", { index });
    assert.equal((await call("ath")).version, run(["--version"]).trim());
    assert.deepEqual(
      (await call("ath_connect_list")).providers,
      JSON.parse(run(["connect", "list", "--json"])),
    );
    const record_id = workouts[0];
    const shared = await call("get_record", { record_id });
    assert.deepEqual(await call("ath_lookup", { reference: record_id }), shared);
    assert.deepEqual(await call("ath_records_show", { record_id }), shared);
    assert.deepEqual(
      await call("ath_records_show", { record_id, history: true }),
      await call("get_record_history", { record_id }),
    );
    assert.doesNotMatch(JSON.stringify(shared), /Morning run|For the owner/);
    assert.deepEqual(await call("ath_stats"), await call("get_record_counts"));
    const page = { type: "workout_session", limit: 1 };
    const first = await call("ath_records_list", page);
    const second = await call("ath_records_list", { ...page, after: first.next });
    assert.notEqual(first.records[0].record_id, second.records[0].record_id);
    assert.equal(second.next, null);
    await assert.rejects(call("ath_records_list", { ...page, after: first.next, type: "source" }));
    const recording = routes[0].record_id;
    assert.deepEqual(
      await call("ath_recordings", { recording }),
      await call("get_recording", { record_id: recording }),
    );
    const query = { operation: "summary", quantity: "hrv_rmssd", timezone: "UTC" };
    assert.deepEqual(
      await call("ath_calculate", query),
      JSON.parse(run(["calculate", "summary", "hrv_rmssd", "--timezone", "UTC", "--json", "--file", path])),
    );
    assert.deepEqual(
      await call("ath_series", { quantity: "heart_rate", raw: true }),
      await call("list_measurements", { quantity: "heart_rate" }),
    );
    const status = await call("ath_sync_status");
    assert.equal(status.status, "pending");
    const review = await owner("prepare", { request_id: status.request_id, shareProviders: true });
    await owner("confirm", { request_id: status.request_id, confirmation: review.confirmation });
    assert.deepEqual((await call("request_status", { request_id: status.request_id })).result, {
      providers: [],
    });
    await owner("select", { index, shareProviders: true });
    assert.deepEqual(await call("ath_connect_status"), { providers: [] });
    assert.deepEqual(await call("ath_sync_status"), { providers: [] });
    await assert.rejects(call("ath_records_list", { ...page, after: first.next }));
  });

  test(
    "log a score with a photo from chat, verify the saved bytes and retry on source " + index,
    async (t) => {
      const { connect, api } = await lab(t);
      const { call, owner, options } = await connect();
      await owner("select", { index });
      const src = options.sources[index];
      const path = src.path ?? src.copy;
      const records = (type) =>
        JSON.parse(run(["records", "list", "--type", type, "--json", "--file", path])).records;
      const before = records("benchmark_result").length;
      const request_id = id();
      const args = { request_id, entry: "Fran in 4:41 rx", attachments: [photo] };
      const reply = await call("ath_log", args);
      assert.equal(reply.status, "pending");
      assert.doesNotMatch(JSON.stringify(reply), /Fran|whiteboard|base64|\.sqlite/);
      assert.deepEqual(await call("ath_log", args), reply);
      await assert.rejects(call("ath_log", { ...args, entry: "Fran in 4:42 rx" }));
      const form = (await owner("preview", { request_id })).form;
      assert.equal(form.values["arg.entry"], args.entry);
      assert.deepEqual(form.uploads, ["whiteboard.png"]);
      const { confirmation, review } = await owner("prepare", { request_id });
      const proposed = JSON.parse(review.preview).records;
      const file = proposed.find((r) => r.record_type === "attachment");
      const note = proposed.find((r) => r.record_type === "athlete_report");
      const score = proposed.find((r) => r.record_type === "benchmark_result");
      assert.equal(score.data.score.duration_s, 281);
      assert.deepEqual(note.data.attachment_ids, [file.record_id]);
      assert.ok(note.data.note.includes(score.record_id));
      assert.ok(!("source_id" in note.data));
      assert.equal(records("benchmark_result").length, before);
      assert.ok(existsSync(review.files[0].file));
      const answer = await owner("confirm", { request_id, confirmation });
      assert.equal(answer.status, "completed");
      assert.deepEqual(
        answer.receipt.saved.map((r) => r.record_id),
        proposed.map((r) => r.record_id),
      );
      assert.ok(!existsSync(review.files[0].file));
      assert.equal(records("benchmark_result").length, before + 1);
      const saved = records("athlete_report").find((r) => r.record_id === note.record_id);
      assert.deepEqual(saved.data, note.data);
      const status = await call("request_status", { request_id });
      assert.deepEqual(status.result, { saved: true, attachments: 1 });
      assert.equal(
        status.records.find((row) => row.record_type === "benchmark_result").data.score.duration_s,
        281,
      );
      assert.doesNotMatch(JSON.stringify(status), /whiteboard|athlete_report|\.sqlite|owner|base64/);
      assert.deepEqual(await call("ath_log", args), status);
      await assert.rejects(owner("confirm", { request_id, confirmation }));
      assert.equal(records("benchmark_result").length, before + 1);
      const directory = join(path, "..", "attachments");
      assert.deepEqual(readFileSync(join(directory, file.record_id + ".png")), png);
      if (index) {
        const hosted = (await api("/records/" + note.record_id)).record;
        assert.deepEqual(hosted.data.attachment_ids, [file.record_id]);
        assert.equal((await api("/records/" + score.record_id)).record.data.score.duration_s, 281);
      }
    },
  );
}

test("a photo from the owner picker is bound to the reviewed bytes and removed on cancellation", async (t) => {
  const { connect } = await lab(t);
  const { owner, call } = await connect();
  await owner("select", { index: 0 });
  const request_id = id();
  await call("ath_log", { request_id, entry: "Training notes", pick_files: true });
  await assert.rejects(owner("prepare", { request_id }));
  const { review, confirmation } = await owner("prepare", { request_id, files: [photo] });
  writeFileSync(review.files[0].file, "changed");
  await assert.rejects(owner("confirm", { request_id, confirmation }));
  await owner("cancel", { request_id });
  assert.equal(existsSync(review.files[0].file), false);
  const other = id();
  await call("ath_log", { request_id: other, entry: "Note", attachments: [photo] });
  const next = await owner("prepare", { request_id: other });
  await owner("select", { index: 1 });
  assert.equal(existsSync(next.review.files[0].file), false);
  await assert.rejects(owner("confirm", { request_id: other, confirmation: next.confirmation }));
});

test("chat cannot choose local files, raw arguments, accounts, confirmation or an unapproved edit", async (t) => {
  const { connect, workouts } = await lab(t);
  const { owner, call } = await connect(0, { ...grant, operations: ["read"] });
  await owner("select", { index: 0 });
  const request_id = id();
  for (const [tool, args] of [
    ["ath_log", { entry: "test", file: "/private" }],
    ["ath_log", { entry: "test", yes: true }],
    ["ath_log", { entry: "test", attachments: [{ name: "../escaped.png", data_base64: photo.data_base64 }] }],
    ["ath_log", { entry: "test", attachments: [{ name: "test.png", data_base64: "bad==" }] }],
    ["ath_log", { entry: "test", agent: "someone else" }],
    ["ath_log", { entry: "--help" }],
    ["ath_log", { entry: "test", records: [] }],
    ["ath_log", {}],
    ["ath_import", { path: "/private" }],
    ["ath_import", { mapping: "../../file" }],
    ["ath_apply", { calculation: "/private" }],
    ["ath_host_connect", { url: "https://example.invalid" }],
    ["ath_key_set", { gateway: "vercel", secret: "xxx" }],
    ["ath_pull", { argv: ["--yes"] }],
    ["ath_sync_off", { provider: "polar", allJobs: true }],
    ["ath_erase", { record_id: workouts[0], revision: 7, confirm_erasure: workouts[0] }],
    ["ath_correct", { record_id: workouts[0], revision: 7, changes: { name: "hidden" } }],
    ["ath_correct", { record_id: workouts[0], revision: 7, changes: { sport: "walking" } }],
    ["ath_correct", { record_id: workouts[0], revision: 7, data: { name: "hidden" } }],
  ])
    await assert.rejects(call(tool, { request_id, ...args }), tool);
});

for (const index of [0, 1, 2])
  test(
    "a manual workout keeps sets, units and a separate linked photo note on source " + index,
    async (t) => {
      const { connect } = await lab(t);
      const { call, owner } = await connect();
      await owner("select", { index });
      const request_id = id();
      const workout = {
        activity_type: "strength",
        start_at: "2026-11-10T15:00:00.000Z",
        end_at: "2026-11-10T15:20:00.000Z",
        sets: [
          { movement: "Back squat", reps: 5, weight: 85, weight_unit: "kg" },
          { movement: "Back squat", reps: 3, weight: 90, weight_unit: "kg" },
        ],
      };
      await assert.rejects(call("ath_log", { request_id, workout: { ...workout, source_id: id() } }));
      await call("ath_log", { request_id, workout, attachments: [photo] });
      const { review, confirmation } = await owner("prepare", { request_id });
      const { records } = JSON.parse(review.preview);
      const session = records.find((r) => r.record_type === "workout_session");
      assert.equal(session.data.field_basis.value, "entered_by_hand");
      assert.ok(session.data.source_id);
      const note = records.find((r) => r.record_type === "athlete_report");
      assert.equal(note.data.workout_session_id, session.record_id);
      assert.equal(note.data.source_id, undefined);
      assert.equal((await owner("confirm", { request_id, confirmation })).status, "completed");
      const saved = await call("ath_records_show", { record_id: session.record_id });
      assert.deepEqual(saved.data.sets, workout.sets);
    },
  );

test("a paired browser can pick up a remote chat request by ID, without a loopback link", async (t) => {
  const { connect } = await lab(t);
  const { call, owner } = await connect();
  await owner("select", { index: 0 });
  const request_id = id();
  const entry = { request_id, entry: "Fran in 4:41 rx", dry_run: true };
  await call("ath_log", entry);
  assert.deepEqual(await owner("pending"), [{ request_id, command: "ath log" }]);
  const { confirmation } = await owner("prepare", { request_id });
  await owner("confirm", { request_id, confirmation });
  assert.deepEqual(await owner("pending"), []);
  const status = await call("request_status", { request_id });
  assert.deepEqual(status.result, { saved: false, attachments: 0 });
  assert.deepEqual((await call("ath_records_list", { type: "benchmark_result" })).records, []);
});

test("import file bytes from chat after preview, without accepting a local path", async (t) => {
  const { connect } = await lab(t);
  const { call, owner } = await connect();
  await owner("select", { index: 0 });
  const request_id = id();
  const upload = {
    name: "summaries.json",
    data_base64: readFileSync(
      new URL("../../tests/fixtures/exports/open-wearables/summaries.json", import.meta.url),
    ).toString("base64"),
  };
  const count = async () => (await call("ath_stats")).counts.workout_session;
  const before = await count();
  await call("ath_import", { request_id, upload, mapping: "open-wearables" });
  const { confirmation, review } = await owner("prepare", { request_id });
  assert.ok(review.preview);
  assert.equal(await count(), before);
  await owner("confirm", { request_id, confirmation });
  assert.ok((await count()) > before);
  assert.equal(existsSync(review.inputs["arg.path"]), false);
  const reply = await call("request_status", { request_id });
  assert.equal(reply.status, "completed");
  assert.doesNotMatch(JSON.stringify(reply), /summaries.json|ath-inbox|sqlite|base64/);
});

test("a structured batch is validated, reviewed and saved without exposing private notes", async (t) => {
  const { connect, path } = await lab(t);
  const { call, owner } = await connect();
  await owner("select", { index: 0 });
  const request_id = id();
  const records = ["Private note one", "Private note two"].map((note) => ({
    record_type: "athlete_report",
    data: {
      report_type: "note",
      note,
      reported_at: "2026-11-10T15:00:00.000Z",
      input_reported_at: {
        timestamp_text: "2026-11-10T15:00:00.000Z",
        utc_offset_text: "Z",
        utc_offset_meaning: "documented_recording_offset",
        timestamp_basis: "source_instant",
      },
      reported_via: "text",
    },
  }));
  await call("ath_log", { request_id, records });
  const { confirmation, review } = await owner("prepare", { request_id });
  assert.equal(JSON.parse(review.preview).records.length, 2);
  await owner("confirm", { request_id, confirmation });
  const saved = JSON.parse(run(["records", "list", "--type", "athlete_report", "--file", path, "--json"]));
  for (const row of records) assert.ok(saved.records.some((r) => r.data.note === row.data.note));
  const status = await call("request_status", { request_id });
  assert.equal(status.result.saved, true);
  assert.doesNotMatch(JSON.stringify(status), /Private note|athlete_report|\.sqlite/);
});
