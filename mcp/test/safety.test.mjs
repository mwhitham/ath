import test from "node:test";
import assert from "node:assert/strict";
import { copyFileSync, renameSync } from "node:fs";
import { lab, run } from "./lab.mjs";
import { id } from "../common.mjs";

for (const index of [0, 1, 2])
  test("a lost reply checks only the original receipt on source " + index, async (t) => {
    const { connect, workouts } = await lab(t);
    const { call, owner, device } = await connect();
    await owner("select", { index });
    const source = device.source;
    for (const [i, operation] of ["correct_workout", "rename_workout"].entries()) {
      const draft = {
        record_id: workouts[i],
        request_id: id(),
        expected_revision: 7,
        ...(!i ? { changes: { activity_type: "hiking" } } : {}),
      };
      await call(operation, draft);
      const { confirmation } = await owner("preview", { ...draft, name: "Easy run" });
      const method = index ? "host" : "local";
      const original = source[method].bind(source);
      let dropped = false,
        checked = false;
      source[method] = async (path, params, ...rest) => {
        const response = await original(path, params, ...rest);
        if (path === "commit" || path.endsWith("/corrections")) {
          if (!dropped) {
            dropped = true;
            throw new Error("lost after commit");
          }
          checked = params.receiptOnly ?? params.receipt_only;
        }
        return response;
      };
      await assert.rejects(owner("confirm", { ...draft, confirmation }));
      const result = await call(operation, Object.fromEntries(Object.entries(draft).reverse()));
      assert.equal(result.status, "saved");
      assert.ok(checked);
      assert.doesNotMatch(JSON.stringify(result), /Easy|Morning/);
      await assert.rejects(call(operation, { ...draft, record_id: workouts[1 - i] }));
      assert.equal((await call("get_record", { record_id: workouts[i] })).current_revision, 8);
      source[method] = original;
    }
  });
test("a cancelled or superseded proposal never writes and a copied file needs approval", async (t) => {
  const { connect, workouts, path, api } = await lab(t);
  const { call, owner } = await connect();
  const [record_id] = workouts;
  const edit = { record_id, expected_revision: 7, request_id: id() };
  await owner("select", { index: 0 });
  await call("rename_workout", edit);
  const before = await owner("preview", { ...edit, name: "Easy run" });
  await owner("cancel", edit);
  await assert.rejects(owner("confirm", { ...edit, confirmation: before.confirmation }));
  const page = await call("list_workout_summaries", { limit: 1 });
  await owner("select", { index: 1 });
  const other = { ...edit, request_id: id() };
  await call("rename_workout", other);
  const next = await owner("preview", { ...other, name: "Easy run" });
  const { record } = await api("/records/" + record_id);
  await api("/records/" + record_id + "/corrections", "POST", {
    expected_revision: 7,
    data: { ...record.data, name: "Recovery run" },
  });
  await assert.rejects(owner("confirm", { ...other, confirmation: next.confirmation }));
  const stored = (await api("/records/" + record_id)).record;
  assert.equal(stored.current_revision, 8);
  assert.equal(stored.data.name, "Recovery run");
  await owner("select", { index: 0 });
  await assert.rejects(call("list_workout_summaries", { limit: 1, after: page.next }));
  copyFileSync(path, path + ".copy");
  renameSync(path + ".copy", path);
  await assert.rejects(call("list_workout_summaries"));
  await owner("revoke");
  assert.match(run(["records", "show", record_id, "--file", path, "--json"]), /Morning run/);
});

test("local category choices and hosted access changes invalidate past reviews", async (t) => {
  const { connect, workouts } = await lab(t);
  const { owner, call } = await connect();
  const [record_id] = workouts;
  const draft = { request_id: id(), record_id, expected_revision: 7, changes: { activity_type: "walking" } };
  await owner("select", { index: 0, allowed: [] });
  assert.deepEqual((await owner("permissions", { index: 0 })).allowed, []);
  await assert.rejects(call("get_record", { record_id }));
  await owner("select", { index: 1 });
  const information = await owner("sharing");
  assert.ok(information.apps);
  await call("correct_workout", draft);
  const proposal = await owner("preview", draft);
  const permissions = (await owner("permissions", { index: 1 })).permissions;
  const review = await owner("review_access", {
    target: "app-one",
    kind: "app",
    permissions: permissions.map((p) => ({ ...p, operations: ["read"] })),
  });
  await assert.rejects(owner("save_access", { confirmation: "fake" }));
  await owner("save_access", { confirmation: review.confirmation });
  await assert.rejects(owner("confirm", { ...draft, confirmation: proposal.confirmation }));
  await assert.rejects(call("request_status", { request_id: draft.request_id }));
  const restore = await owner("review_access", { target: "app-one", kind: "app", permissions });
  await owner("save_access", { confirmation: restore.confirmation });
  await assert.rejects(owner("confirm", { ...draft, confirmation: proposal.confirmation }));
  assert.equal((await call("get_record", { record_id })).current_revision, 7);
});

test("an expired review cannot be confirmed", async (t) => {
  const { connect, workouts } = await lab(t);
  const { owner, call } = await connect();
  await owner("select", { index: 0 });
  const draft = { request_id: id(), record_id: workouts[0], expected_revision: 7 };
  await call("rename_workout", draft);
  const { confirmation } = await owner("preview", { ...draft, name: "Easy run" });
  const now = Date.now();
  t.mock.method(Date, "now", () => now + 301000);
  await assert.rejects(owner("confirm", { ...draft, confirmation }));
  assert.equal((await call("request_status", { request_id: draft.request_id })).status, "expired");
  assert.equal((await call("get_record", { record_id: workouts[0] })).current_revision, 7);
});
test("disconnecting while a local correction waits for the database cancels the writer", async (t) => {
  const { DatabaseSync } = await import("node:sqlite");
  const { connect, workouts, path } = await lab(t);
  const { call, owner, device } = await connect();
  await owner("select", { index: 0 });
  const draft = {
    request_id: id(),
    record_id: workouts[0],
    expected_revision: 7,
    changes: { activity_type: "walking" },
  };
  await call("correct_workout", draft);
  const { confirmation } = await owner("preview", draft);
  const writer = new DatabaseSync(path);
  writer.exec("BEGIN IMMEDIATE");
  try {
    const run = device.source.local.bind(device.source);
    const ready = Promise.withResolvers();
    device.source.local = (op, ...args) => {
      const response = run(op, ...args);
      if (op === "commit") ready.resolve();
      return response;
    };
    const blocked = assert.rejects(owner("confirm", { ...draft, confirmation }));
    await ready.promise;
    await owner("revoke");
    await blocked;
  } finally {
    writer.exec("ROLLBACK");
    writer.close();
  }
  await owner("select", { index: 0 });
  await assert.rejects(owner("confirm", { ...draft, confirmation }));
  assert.equal((await call("get_record", { record_id: workouts[0] })).current_revision, 7);
});
for (const index of [1, 2])
  test(
    "host rejects the old version if a grant changes during confirmation on source " + index,
    async (t) => {
      const { connect, api, workouts } = await lab(t);
      const { call, owner, device } = await connect();
      await owner("select", { index });
      const draft = { request_id: id(), record_id: workouts[0], expected_revision: 7 };
      const access = (await owner("permissions", { index })).permissions;
      await call("rename_workout", draft);
      const { confirmation } = await owner("preview", { ...draft, name: "Easy run" });
      const save = device.source.host.bind(device.source);
      let intercepted = false;
      device.source.host = async (path, options) => {
        if (path.endsWith("/corrections")) {
          await api("/apps/app-one/access", "PUT", { access: [] });
          await api("/apps/app-one/access", "PUT", { access });
          intercepted = true;
        }
        return save(path, options);
      };
      await assert.rejects(owner("confirm", { ...draft, confirmation }));
      assert.ok(intercepted);
      const { record } = await api("/records/" + workouts[0]);
      assert.equal(record.current_revision, 7);
      assert.equal(record.data.name, "Morning run");
      await assert.rejects(owner("confirm", { ...draft, confirmation }));
    },
  );
