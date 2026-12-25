import test from "node:test";
import assert from "node:assert/strict";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { lab, run } from "./lab.mjs";
import { bridge, id } from "../common.mjs";

async function start(client, command) {
  const draft = { request_id: id(), command };
  const { review_url } = await client.call("start_workflow", draft);
  assert.ok(review_url.endsWith("#" + draft.request_id));
  const { form } = await client.owner("preview", draft);
  assert.equal(form.command, command);
  return draft;
}
async function finish(client, command, values = {}) {
  const draft = await start(client, command);
  const { confirmation } = await client.owner("prepare", { ...draft, values });
  const answer = await client.owner("confirm", { ...draft, confirmation });
  assert.equal(answer.status, "completed", JSON.stringify(answer.receipt));
  const result = await client.call("request_status", { request_id: draft.request_id });
  assert.deepEqual(result, { request_id: draft.request_id, status: "completed" });
  return answer.receipt;
}

for (const index of [0, 1, 2])
  test(
    "restore the complete package, including history, routes, an erasure and a photo on source " + index,
    async (t) => {
      const { connect, folder, routes, workouts } = await lab(t);
      const client = await connect();
      const { owner, call } = client;
      await owner("select", { index });
      const photo = fileURLToPath(
        new URL(
          "../../tests/fixtures/version-2-1-0/attachments/01890f3e-e7d3-7cc0-88c8-00000000000e.png",
          import.meta.url,
        ),
      );
      await finish(client, "ath log", { "arg.entry": "Meal photo", "opt.attachment": photo });
      await finish(client, "ath log", { "arg.entry": "sore quads 4/5" });
      const reports = JSON.parse(
        (await finish(client, "ath records list", { "opt.type": "athlete_report", "opt.json": true })).output,
      ).records;
      const attached = reports.find((r) => r.data.attachment_ids?.length);
      const erased = reports.find((r) => r !== attached).record_id;
      await finish(client, "ath correct", {
        "arg.record-id": attached.record_id,
        "opt.revision": "1",
        "opt.data": JSON.stringify({ ...attached.data, note: "Lunch photo" }),
      });
      await finish(client, "ath delete", { "arg.record-id": erased, "opt.revision": "1" });
      await finish(client, "ath erase", {
        "arg.record-id": erased,
        "opt.revision": "1",
        "opt.confirm_erasure": erased,
      });

      const backup = join(folder, "complete");
      await finish(client, "ath export", { "arg.directory": backup });
      const doc = JSON.parse(readFileSync(join(backup, "athlete.ath.json")));
      assert.deepEqual(
        doc.record_erasure_markers.map((m) => m.record_id),
        [erased],
      );
      assert.ok(!doc.records.some((r) => r.record_id === erased));
      assert.ok(
        doc.record_revisions.some((r) => r.record_id === attached.record_id && r.data.note === "Meal photo"),
      );
      assert.ok(doc.records.some((r) => r.record_id === attached.record_id && r.data.note === "Lunch photo"));
      for (const route of routes)
        assert.ok(doc.records.some((r) => r.record_id === route.record_id && r.data.reading_count === 2));
      const [image] = readdirSync(join(backup, "attachments"));
      assert.deepEqual(readFileSync(join(backup, "attachments", image)), readFileSync(photo));
      const dest = client.options.sources[3].path;
      mkdirSync(join(folder, "restore"), { mode: 0o700 });
      await finish(client, "ath init", { destination: dest, "opt.empty": true, "opt.skill": true });
      await owner("select", { index: 3 });
      const previous = dest + ".import-conflicts.json";
      writeFileSync(previous, "earlier choices", { mode: 0o600 });
      const values = { "arg.path": backup };
      const cancelled = await start(client, "ath import");
      await owner("prepare", { ...cancelled, values });
      await owner("cancel", cancelled);
      assert.equal(readFileSync(previous, "utf8"), "earlier choices");
      const restore = await start(client, "ath import");
      const { confirmation, review } = await owner("prepare", { ...restore, values });
      assert.equal(JSON.parse(review.preview).restore, true);
      const result = await owner("confirm", { ...restore, confirmation });
      assert.equal(result.status, "completed", JSON.stringify(result.receipt));
      // The package replaces the empty database's identity. Grant access anew.
      await assert.rejects(call("get_record", { record_id: workouts[0] }));
      await owner("select", { index: 3 });
      const again = join(folder, "roundtrip");
      await finish(client, "ath export", { "arg.directory": again });
      const contents = (dir) => readdirSync(dir, { recursive: true }).sort();
      assert.deepEqual(contents(again), contents(backup));
      for (const file of contents(backup)) {
        if (statSync(join(backup, file)).isFile())
          assert.deepEqual(readFileSync(join(again, file)), readFileSync(join(backup, file)), file);
      }
      assert.doesNotMatch(JSON.stringify(doc), /owner-app|app-one|ownerToken|schedule_until/);
      assert.ok(!readdirSync(join(folder, "restore")).some((s) => s.endsWith(".host.json")));
    },
  );

for (const index of [0, 1, 2])
  test("install and run a calculation, inspect storage and check sync on source " + index, async (t) => {
    const { connect, workouts, folder } = await lab(t);
    const client = await connect();
    await client.owner("select", { index });
    await finish(client, "ath skill install", { "arg.name": "heart-rate-zones\nmaximum-heart-rate" });
    const skills = await finish(client, "ath skill", { "opt.json": true });
    assert.match(skills.output, /heart-rate-zones/);
    for (const name of ["heart-rate-zones", "maximum-heart-rate"]) {
      assert.ok(statSync(join(folder, ".agents", "skills", name, "SKILL.md")).isFile());
    }
    const calculated = await finish(client, "ath apply", {
      "arg.calculation": "heart-rate-zones",
      "opt.record": workouts[0],
    });
    assert.match(calculated.output, /heart.rate|zones/i);
    const migration = await finish(client, "ath migrate", { "opt.json": true });
    assert.equal(JSON.parse(migration.output).migration_needed, false);
    await finish(client, "ath repair", { "opt.dry_run": true });
    if (index) {
      await finish(client, "ath host sync", { "opt.json": true });
      await finish(client, "ath host status", { "opt.json": true });
    }
  });
test("the live catalogue matches every command, argument and option; the client cannot supply flags", async (t) => {
  const { connect } = await lab(t);
  const client = await connect();
  await client.owner("select", { index: 0 });
  const { tools } = await client.session.listTools();
  const startTool = tools.find((t) => t.name === "start_workflow");
  assert.deepEqual(Object.keys(startTool.inputSchema.properties), ["command", "request_id"]);
  const { workflows } = await client.call("list_workflows");
  const inventory = await bridge({ op: "inventory" });
  assert.deepEqual(
    workflows.map((item) => item.command),
    inventory.map((item) => item.command),
  );
  assert.equal(inventory.length, 57);
  for (const command of inventory) {
    const entry = await client.call("describe_workflow", { command: command.command });
    assert.deepEqual(entry.arguments, command.arguments);
    assert.deepEqual(entry.options, command.options);
    const draft = await start(client, entry.command);
    const { form } = await client.owner("preview", draft);
    for (const option of entry.options) {
      if (!["file", "yes", "base_url"].includes(option.name))
        assert.ok(
          form.fields.some((f) => f.flag === option.flag),
          entry.command + " " + option.flag,
        );
    }
    await client.owner("cancel", draft);
    await assert.rejects(client.owner("confirm", draft));
  }
  for (const key of ["file", "yes", "base_url", "args", "confirmation", "path"]) {
    await assert.rejects(
      client.call("start_workflow", { command: "ath pull", request_id: id(), [key]: "forbidden" }),
    );
  }
  await assert.rejects(client.call("start_workflow", { command: "ath missing", request_id: id() }));
});
for (const index of [0, 1, 2])
  test("owner-only commands, history, setup, export and restore on source " + index, async (t) => {
    const { connect, workouts, folder } = await lab(t);
    const client = await connect();
    await client.owner("select", { index });
    const record_id = workouts[0];
    const history = await finish(client, "ath records show", {
      "arg.record-id": record_id,
      "opt.history": true,
      "opt.json": true,
    });
    assert.match(history.output, /Morning run/);
    await finish(client, "ath stats", { "opt.json": true });
    await finish(client, "ath key set", { help: true });
    await finish(client, "ath connect list", { "opt.json": true });
    await finish(client, "ath share", { "opt.json": true });
    const backup = join(folder, "backup");
    await finish(client, "ath export", { "arg.directory": backup });
    const dest = join(folder, "restored.ath.sqlite");
    await finish(client, "ath init", { destination: dest, "opt.empty": true, "opt.skill": true });
    run(["import", backup, "--file", dest, "--yes"]);
    const restored = run(["records", "show", record_id, "--history", "--json", "--file", dest]);
    assert.deepEqual(JSON.parse(restored), { ...JSON.parse(history.output), file: dest });
  });

for (const index of [0, 1, 2])
  test("an owner can finish a private log and read its resulting record on source " + index, async (t) => {
    const { connect, api, workouts, routes } = await lab(t);
    const client = await connect();
    await client.owner("select", { index });
    await finish(client, "ath", { "opt.version": true });
    await finish(client, "ath check", { "opt.json": true });
    await finish(client, "ath lookup", { "arg.reference": workouts[0], "opt.json": true });
    await finish(client, "ath recordings", {
      "arg.recording": routes[0].record_id,
      "opt.timezone": "UTC",
      "opt.json": true,
    });
    await finish(client, "ath series", {
      "arg.quantity": "heart_rate",
      "opt.from": "2026-11-10",
      "opt.to": "2026-11-10",
      "opt.timezone": "UTC",
      "opt.json": true,
    });
    await finish(client, "ath calculate", {
      "arg.operation": "baseline",
      "arg.quantity": "hrv_rmssd",
      "opt.from": "2026-11-01",
      "opt.to": "2026-11-19",
      "opt.timezone": "UTC",
      "opt.json": true,
    });
    const values = { "arg.entry": "sore quads 4/5" };
    const previous = await start(client, "ath log");
    const old = await client.owner("prepare", { ...previous, values });
    assert.match(JSON.stringify(old.review.preview), /sore quads/);
    await finish(client, "ath log", values);
    await assert.rejects(client.owner("confirm", { ...previous, confirmation: old.confirmation }));
    const reports = await finish(client, "ath records list", {
      "opt.type": "athlete_report",
      "opt.json": true,
    });
    assert.match(reports.output, /sore quads/);
    if (index) assert.match(JSON.stringify(await api("/records?record_type=athlete_report")), /sore quads/);
    const shared = await client.call("list_records", { record_type: "athlete_report" });
    assert.deepEqual(shared.records, []);
  });

for (const index of [0, 1, 2])
  test("benchmark evidence stays private and a result links to its workout on source " + index, async (t) => {
    const { connect, workouts } = await lab(t);
    const client = await connect();
    await client.owner("select", { index });
    await finish(client, "ath log", { "arg.entry": "Fran in 4:41 rx" });
    const evidence = await finish(client, "ath predict", { "arg.benchmark": "fran", "opt.json": true });
    assert.equal(JSON.parse(evidence.output).is_prediction, false);
    const results = await finish(client, "ath records list", {
      "opt.type": "benchmark_result",
      "opt.json": true,
    });
    const result = JSON.parse(results.output).records[0];
    await finish(client, "ath link", {
      "arg.result-id": result.record_id,
      "arg.session-id": workouts[0],
      "opt.revision": "1",
    });
    const linked = await finish(client, "ath records show", {
      "arg.record-id": result.record_id,
      "opt.json": true,
    });
    assert.equal(JSON.parse(linked.output).record.data.workout_session_id, workouts[0]);
    // This grant includes completed benchmark scores. It excludes the
    // private prediction evidence the owner just inspected.
    const shared = await client.call("get_record", { record_id: result.record_id });
    assert.deepEqual(shared.data.score, result.data.score);
    assert.doesNotMatch(JSON.stringify(shared), /prediction_evidence|For the owner alone|46\.001/);
  });

for (const index of [0, 1, 2])
  test("every trusted task can render its own native help on source " + index, async (t) => {
    const { connect } = await lab(t);
    const client = await connect();
    await client.owner("select", { index });
    const { workflows } = await client.call("list_workflows");
    for (const { command } of workflows) {
      const receipt = await finish(client, command, { help: true });
      const expected = run([...command.split(" ").slice(1), "--help"]);
      assert.equal(receipt.output, expected, command);
    }
  });
