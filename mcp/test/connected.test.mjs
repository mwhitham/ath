import assert from "node:assert/strict";
import test from "node:test";
import { copyFileSync, chmodSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { DatabaseSync } from "node:sqlite";
import { start, finish, named, run } from "./lab.mjs";
import { services } from "./services.mjs";

const secret = "invented-secret";
const login = { "opt.client_id": "invented-client", secret };

for (const index of [0, 1, 2]) {
  test(
    "source " + index + " · sign in to each provider on the device and check the six saved connections",
    async (t) => {
      const { connect, state } = await services(t);
      const client = await connect();
      await client.owner("select", { index });
      for (const name of ["polar", "whoop", "ultrahuman", "google", "garmin", "withings"]) {
        const command = "ath connect " + name;
        const values = name === "garmin" ? { secret } : login;
        const { draft: request, remaining } = await named(client, command, values);
        const { confirmation, review } = await client.owner("prepare", {
          ...request,
          values:
            name === "withings"
              ? { ...remaining, "opt.redirect_uri": "https://example.org/back" }
              : remaining,
        });
        assert.doesNotMatch(JSON.stringify(review), /invented-secret/);
        const pasted = Promise.withResolvers();
        state.paste = pasted.resolve;
        const waiting = client.owner("confirm", { ...request, confirmation });
        if (name === "withings") {
          const address = await Promise.race([
            pasted.promise,
            waiting.then((r) => {
              throw new Error(JSON.stringify(r));
            }),
          ]);
          await client.owner("paste_back", { ...request, address });
        }
        const { receipt } = await waiting;
        assert.equal(receipt.status, 0, JSON.stringify(receipt));
        assert.equal(receipt.results[0].connected, name);
        assert.deepEqual(await client.call("request_status", { request_id: request.request_id }), {
          request_id: request.request_id,
          command,
          status: "completed",
        });
      }
      const connections = await finish(client, "ath connect status");
      assert.equal(connections.results.length, 6);
      assert.ok(connections.results.every((c) => !c.scheduled));
      assert.doesNotMatch(JSON.stringify(connections), /test-access|invented-secret/);
      await client.owner("select", { index: index === 2 ? 1 : 2 });
      assert.deepEqual((await finish(client, "ath connect status")).results, []);
    },
  );

  test(
    "source " + index + " · review a pull, save it, run the scheduled command, stop and unlink",
    async (t) => {
      const { connect, state, tasks, runJob } = await services(t);
      const client = await connect();
      // A local file has no host connection sidecar.
      if (index === 0) {
        const src = client.options.sources[0];
        const path = src.path + ".local.ath.sqlite";
        copyFileSync(src.path, path);
        chmodSync(path, 0o600);
        src.path = path;
      }
      await client.owner("select", { index });
      const polar = { "arg.provider": "polar" };
      const count = async () =>
        (await client.call("get_record_counts", { record_type: "workout_session" })).total;
      await finish(client, "ath connect polar", login);
      const request = await start(client, "ath pull");
      const { confirmation, review } = await client.owner("prepare", { ...request, values: polar });
      assert.equal(await count(), 2);
      assert.ok(review.preview.length);
      const result = await client.owner("confirm", { ...request, confirmation });
      assert.equal(result.status, "completed", JSON.stringify(result));
      assert.equal(await count(), 3);
      await finish(client, "ath pull", { "opt.all": true });
      assert.equal(await count(), 3);
      await finish(client, "ath sync on", { ...polar, until: "2099-01-01" });
      assert.equal((await finish(client, "ath sync status")).results[0].scheduled, true);
      const [task] = tasks();
      state.exercise = {
        ...state.exercise,
        id: "exercise-next",
        start_time: "2026-08-10T08:00:00",
        upload_time: "2026-08-10T07:40:00.000Z",
      };
      assert.deepEqual(await runJob(task), { saved: true });
      assert.equal(await count(), 4);
      await finish(client, "ath sync off", polar);
      assert.deepEqual(tasks(), []);
      await assert.rejects(runJob(task));
      await finish(client, "ath disconnect", polar);
      assert.deepEqual((await finish(client, "ath connect status")).results, []);
    },
  );

  test(
    "source " +
      index +
      " · use a private gateway key, send reviewed evidence, grade a prediction and read the backtest report",
    async (t) => {
      const { connect, folder, state } = await services(t);
      const client = await connect();
      const src = client.options.sources[index];
      const path = src.path ?? src.copy;
      await client.owner("select", { index });
      for (const [day, score] of [
        ["01", "5:02"],
        ["08", "4:55"],
        ["15", "4:49"],
      ]) {
        await finish(client, "ath log", {
          "arg.entry": "Fran in " + score + " rx",
          "opt.at": "2026-07-" + day + "T15:00:00.000Z",
        });
      }
      const gateway = { "arg.gateway": "vercel" };
      await finish(client, "ath key set", { ...gateway, secret });
      assert.ok([...state.keys.values()].includes(secret));
      const update = await start(client, "ath");
      const check = await client.owner("prepare", { ...update, values: { "opt.update": true } });
      const localUpdate = await client.owner("confirm", { ...update, confirmation: check.confirmation });
      assert.equal(localUpdate.status, "failed");
      assert.match(localUpdate.receipt.notes, /not installed globally|source checkout/);
      assert.doesNotMatch((await finish(client, "ath key")).output, /invented-secret/);
      assert.match((await finish(client, "ath models", { "opt.json": true })).output, /test\/steady/);
      const model = { "opt.model": "test/steady" };
      const { draft: request } = await named(client, "ath predict", { ...model, "arg.benchmark": "fran" });
      const { confirmation, review } = await client.owner("prepare", {
        ...request,
        values: {},
      });
      assert.ok(review.external);
      assert.match(review.preview, /fran/i);
      assert.equal(state.lastModel, undefined);
      const result = await client.owner("confirm", { ...request, confirmation });
      assert.equal(result.status, "completed", JSON.stringify(result));
      assert.equal(state.lastModel.model, "test/steady");
      const rows = (type) =>
        JSON.parse(run(["records", "list", "--file", path, "--type", type, "--json"])).records;
      const prediction = rows("prediction").find((p) => JSON.stringify(p.data).includes("test/steady"));
      assert.ok(prediction);
      await finish(client, "ath log", { "arg.entry": "Fran in 4:41 rx" });
      const benchmark = rows("benchmark_result").find((r) => r.data.score.duration_s === 281);
      await finish(client, "ath grade", {
        "arg.prediction-id": prediction.record_id,
        "opt.result": benchmark.record_id,
      });
      const link = rows("prediction_result_link").find(
        (row) => row.data.prediction.record_id === prediction.record_id,
      );
      assert.equal(link.data.benchmark_result.record_id, benchmark.record_id);
      const grade = rows("prediction_grade").find(
        (row) => row.data.prediction_result_link.record_id === link.record_id,
      );
      assert.equal(grade.data.signed_error, 9);
      await finish(client, "ath backtest", { ...model, "opt.json": true });
      assert.match((await finish(client, "ath share")).output, /backtest-.*json/);
      await finish(client, "ath key clear", gateway);
      assert.ok(![...state.keys.values()].includes(secret));
    },
  );

  test(
    "source " +
      index +
      " · the device signs in, checks a host, syncs a conflict, chooses the host version and disconnects",
    async (t) => {
      const { connect, host, api, folder, root, workouts } = await services(t);
      const client = await connect();
      await client.owner("select", { index });
      const copy = join(folder, "other.ath.sqlite");
      const setup = {
        "arg.url": index === 2 ? client.options.sources[2].host : host.url,
        "opt.client_id": "owner-app",
        "opt.issuer": root,
        "opt.json": true,
      };
      const connected = await finish(client, "ath host connect", { ...setup, "opt.to": copy });
      assert.equal(JSON.parse(connected.output).athlete_id, client.options.sources[1].athlete);
      assert.equal(JSON.parse((await finish(client, "ath host test-kit", setup)).output).passed, true);
      const src = client.options.sources[index];
      if (index === 0) src.path = copy;
      else src.copy = copy;
      await client.owner("select", { index });
      assert.match((await finish(client, "ath host sign-in")).output, /signed in/);
      const record_id = workouts[0];
      const {
        record: { data },
      } = await api("/records/" + record_id);
      run([
        "correct",
        record_id,
        "--file",
        copy,
        "--revision",
        "7",
        "--data",
        JSON.stringify({ ...data, name: "Local choice" }),
        "--yes",
      ]);
      await api("/records/" + record_id + "/corrections", "POST", {
        expected_revision: 7,
        data: { ...data, name: "Host choice" },
      });
      const synced = await finish(client, "ath host sync", { "opt.json": true });
      assert.deepEqual(JSON.parse(synced.output).held, [record_id]);
      await finish(client, "ath host resolve", { "arg.record-id": record_id, "opt.keep": "host" });
      const current = run(["records", "show", record_id, "--file", copy, "--json"]);
      assert.equal(JSON.parse(current).record.data.name, "Host choice");
      await finish(client, "ath host status", { "opt.json": true });
      await finish(client, "ath host disconnect");
      assert.equal(
        JSON.parse(run(["records", "show", record_id, "--file", copy, "--json"])).record.data.name,
        "Host choice",
      );
    },
  );

  test(
    "source " + index + " · an import with conflicting revisions can be inspected, resolved and applied",
    async (t) => {
      const { connect, folder, workouts } = await services(t);
      const client = await connect();
      await client.owner("select", { index });
      const path = client.options.sources[index].path ?? client.options.sources[index].copy;
      const record_id = workouts[0];
      const other = join(folder, "different.ath.sqlite");
      const incoming = join(folder, "incoming");
      const read = () => JSON.parse(run(["records", "show", record_id, "--file", path, "--json"])).record;
      const original = read();
      copyFileSync(path, other);
      chmodSync(other, 0o600);
      await finish(client, "ath correct", {
        "arg.record-id": record_id,
        "opt.revision": "7",
        "opt.data": JSON.stringify({ ...original.data, name: "Local choice" }),
      });
      run([
        "correct",
        record_id,
        "--revision",
        "7",
        "--file",
        other,
        "--data",
        JSON.stringify({ ...original.data, name: "Imported choice" }),
        "--yes",
      ]);
      run(["export", incoming, "--file", other]);
      const input = { "arg.path": incoming };
      const result = await finish(client, "ath import", { ...input, "opt.json": true });
      assert.equal(JSON.parse(result.output).conflicts[0].record_id, record_id);
      const row = { "arg.record-id": record_id, "opt.json": true };
      const shown = await finish(client, "ath conflicts show", row);
      const conflict = JSON.parse(shown.output).conflicts[0];
      assert.equal(conflict.local.data.name, "Local choice");
      assert.equal(conflict.imported.data.name, "Imported choice");
      await finish(client, "ath conflicts resolve", { ...row, "opt.choice": "imported" });
      assert.equal(read().data.name, "Local choice");
      await finish(client, "ath import", input);
      assert.equal(read().data.name, "Imported choice");
    },
  );
}

test("migrate a preserved copy, require a new selection, and repair only the derived table", async (t) => {
  const { connect, folder } = await services(t);
  const client = await connect();
  const path = join(folder, "old.ath.sqlite");
  copyFileSync(new URL("../../tests/fixtures/version-2-1-0/athlete.ath.sqlite", import.meta.url), path);
  chmodSync(path, 0o600);
  client.options.sources.push({ ...client.options.sources[0], label: "Older record", path });
  await client.owner("select", { index: 4 });
  await assert.rejects(client.call("get_record_counts"));
  const inspection = JSON.parse((await finish(client, "ath migrate", { "opt.json": true })).output);
  assert.equal(inspection.migration_needed, true);
  const upgraded = await finish(client, "ath migrate", { "opt.confirm_migration": inspection.database_id });
  assert.match(upgraded.output, /verified backup/);
  await assert.rejects(client.call("list_workout_summaries"));
  await client.owner("select", { index: 4 });
  assert.ok((await client.call("get_record_counts")).total > 0);
  const db = new DatabaseSync(path);
  const row = db
    .prepare("SELECT record_id,standard_value FROM point_measurements WHERE quantity='hrv_rmssd' LIMIT 1")
    .get();
  db.prepare("UPDATE point_measurements SET data_json='{}',standard_value=999 WHERE record_id=?").run(
    row.record_id,
  );
  db.close();
  const repair = await finish(client, "ath repair", {
    "opt.from_revision": true,
    "opt.confirm_revision_align": inspection.database_id,
  });
  assert.match(repair.output, /backup/);
  const check = new DatabaseSync(path, { readOnly: true });
  assert.equal(
    check.prepare("SELECT standard_value FROM point_measurements WHERE record_id=?").get(row.record_id)
      .standard_value,
    row.standard_value,
  );
  check.close();
  assert.ok(readdirSync(folder).filter((file) => file.includes("backup")).length >= 2);
});

test("review day-specific Garmin data before saving or cancelling", async (t) => {
  const { connect, state } = await services(t);
  const client = await connect();
  await client.owner("select", { index: 2 });
  await finish(client, "ath connect garmin", { secret });
  const count = async () =>
    (await client.call("get_record_counts", { record_type: "workout_session" })).total;
  const values = { "arg.provider": "garmin", "opt.date": "2026-08-09" };
  const denied = await start(client, "ath pull");
  const before = state.requests.length;
  await assert.rejects(
    client.owner("prepare", { ...denied, values: { ...values, "opt.base_url": "https://example.org" } }),
  );
  assert.equal(state.requests.length, before);
  const request = await start(client, "ath pull");
  const { review } = await client.owner("prepare", { ...request, values });
  assert.equal(review.preview.length, 1);
  await client.owner("cancel", request);
  assert.equal(await count(), 2);
  await finish(client, "ath pull", values);
  assert.ok((await count()) > 2);
});

test("use an installed or shipped mapping by name, bind the preview, and export only the approved fields", async (t) => {
  const { connect, folder, path } = await services(t);
  const client = await connect();
  await client.owner("select", { index: 0 });
  const input = fileURLToPath(
    new URL("../../tests/fixtures/exports/open-wearables/summaries.json", import.meta.url),
  );
  const values = { "arg.path": input, "opt.mapping": "open-wearables" };
  const mapping = join(folder, "custom.md");
  copyFileSync(new URL("../../mappings/open-wearables.md", import.meta.url), mapping);
  const request = await start(client, "ath import");
  const prepared = await client.owner("prepare", {
    ...request,
    values: { ...values, "opt.mapping": mapping },
  });
  writeFileSync(mapping, readFileSync(mapping, "utf8") + "\n");
  await assert.rejects(client.owner("confirm", { ...request, confirmation: prepared.confirmation }));
  const count = () =>
    JSON.parse(run(["records", "list", "--file", path, "--type", "workout_session", "--json"])).records
      .length;
  const before = count();
  await finish(client, "ath import", values);
  assert.ok(count() > before);
  const share = join(folder, "share.json");
  writeFileSync(share, JSON.stringify(client.options.sources[0].access), { mode: 0o600 });
  const directory = join(folder, "filtered");
  await finish(client, "ath export", { "arg.directory": directory, "opt.share": share });
  const data = readFileSync(join(directory, "shared-copy.json"), "utf8");
  assert.doesNotMatch(data, /For the owner|Morning run|46\.001/);
  assert.match(data, /workout_session/);
});

test("a host grant blocks an installed schedule before the provider receives a request", async (t) => {
  const { connect, state, tasks, runJob } = await services(t);
  const client = await connect();
  const { owner } = client;
  await owner("select", { index: 2 });
  await finish(client, "ath connect polar", login);
  await finish(client, "ath sync on", { "arg.provider": "polar", until: "2099-01-01" });
  const [task] = tasks();
  const change = {
    kind: "service",
    target: "test-puller",
    providers: ["polar"],
    permissions: [{ category: "completed_workouts", detail: "summary", operations: ["add"] }],
  };
  const cancelled = await owner("review_access", change);
  await owner("cancel_access", cancelled);
  await assert.rejects(owner("save_access", cancelled));
  assert.equal((await owner("sharing")).services.grants.length, 0);
  const review = await owner("review_access", change);
  const { grant_id } = await owner("save_access", review);
  assert.equal((await owner("sharing")).services.grants.length, 1);
  const before = state.requests.length;
  await assert.rejects(runJob(task));
  assert.equal(state.requests.length, before);
  const revoke = await owner("review_access", { kind: "revoke", target: grant_id });
  await owner("save_access", revoke);
  assert.equal((await owner("sharing")).services.grants.length, 0);
  await finish(client, "ath sync off", { "arg.provider": "polar" });
});

test("a shared login needs a second review to stop both schedules", async (t) => {
  const { connect, tasks } = await services(t);
  const client = await connect();
  const { owner } = client;
  const polar = { "arg.provider": "polar" };
  const schedule = { ...polar, until: "2099-01-01" };
  await owner("select", { index: 1 });
  await finish(client, "ath connect polar", login);
  await finish(client, "ath sync on", schedule);
  await owner("select", { index: 1, shareProviders: true });
  const active = await client.call("ath_sync_status");
  assert.deepEqual(
    active.providers.map((p) => p.provider),
    ["polar"],
  );
  assert.equal(active.providers[0].scheduled, true);
  assert.deepEqual(Object.keys(active.providers[0]).sort(), ["expires", "provider", "scheduled"]);
  await owner("select", { index: 2, shareProviders: true });
  assert.deepEqual(await client.call("ath_sync_status"), { providers: [] });
  assert.deepEqual((await finish(client, "ath sync status")).results, []);
  await finish(client, "ath connect polar", { reuse: "Self-hosted" });
  await finish(client, "ath sync on", schedule);
  assert.equal(tasks().length, 2);
  const stop = await start(client, "ath sync off");
  const { review } = await owner("prepare", { ...stop, values: { ...polar, allJobs: true } });
  assert.equal(review.preview.stop_on_all_listed_records.length, 2);
  await owner("cancel", stop);
  assert.equal(tasks().length, 2);
  await finish(client, "ath sync off", polar);
  assert.equal(tasks().length, 1);
  await finish(client, "ath disconnect", { ...polar, revokeLogin: true });
  assert.equal(tasks().length, 0);
  await owner("select", { index: 1 });
  assert.deepEqual((await finish(client, "ath connect status")).results, []);
});

test("a global update uses only the reviewed installation and fixed update argument", async (t) => {
  const { connect, folder } = await services(t);
  const client = await connect();
  await client.owner("select", { index: 0 });
  const updatePackage = join(folder, "athleticstandard");
  const dist = join(updatePackage, "dist");
  mkdirSync(dist, { recursive: true });
  writeFileSync(
    join(updatePackage, "package.json"),
    JSON.stringify({ name: "athleticstandard", version: "0.0.0", bin: { ath: "dist/cli.js" } }),
  );
  const launcher = join(dist, "cli.js");
  writeFileSync(launcher, "console.log(JSON.stringify(process.argv.slice(2)))");
  client.options.updatePackage = updatePackage;
  const values = { "opt.update": true };
  const draft = await start(client, "ath");
  await assert.rejects(client.owner("prepare", { ...draft, values: { ...values, updatePackage: "other" } }));
  const { confirmation, review } = await client.owner("prepare", { ...draft, values });
  assert.equal(review.preview.package, launcher);
  writeFileSync(launcher, "console.log(JSON.stringify(process.argv.slice(2)))\n");
  await assert.rejects(client.owner("confirm", { ...draft, confirmation }));
  assert.deepEqual(JSON.parse((await finish(client, "ath", values)).output), ["--update"]);
});
