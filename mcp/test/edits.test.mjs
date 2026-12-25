import test from "node:test";
import assert from "node:assert/strict";
import { lab, run } from "./lab.mjs";
import { id } from "../common.mjs";

for (const index of [0, 1, 2])
  test(
    "review both kinds of edit, replay, revoke and switch on " +
      ["SQLite", "ath-host", "compatible API"][index],
    async (t) => {
      const { connect, workouts, api, path, routes, source } = await lab(t);
      const { call, owner, token } = await connect();
      await owner("select", { index });
      const [record_id, second] = workouts;
      const draft = {
        request_id: id(),
        record_id,
        expected_revision: 7,
        changes: { activity_type: "walking" },
      };
      await assert.rejects(
        call("correct_workout", { ...draft, changes: { ...draft.changes, name: "hidden" } }),
      );
      await assert.rejects(call("correct_workout", { ...draft, confirmed: true }));
      const proposed = await call("correct_workout", draft);
      assert.deepEqual(proposed.preview, [{ field: "activity_type", from: "running", to: "walking" }]);
      const preview = await owner("preview", draft);
      await assert.rejects(owner("confirm", { ...draft, confirmation: "model" }));
      await owner("confirm", { ...draft, confirmation: preview.confirmation });
      const replay = await call("correct_workout", Object.fromEntries(Object.entries(draft).reverse()));
      assert.deepEqual(replay, { status: "saved", revision: 8, request_id: draft.request_id });
      await assert.rejects(call("correct_workout", { ...draft, changes: { activity_type: "cycling" } }));
      const rename = { request_id: id(), record_id: second, expected_revision: 7 };
      assert.doesNotMatch(JSON.stringify(await call("rename_workout", rename)), /Morning|owner alone/);
      const edit = await owner("preview", { ...rename, name: "Easy run" });
      assert.equal(edit.preview[0].from, "Morning run");
      assert.equal((await call("get_record", { record_id: second })).current_revision, 7);
      await owner("confirm", { ...rename, confirmation: edit.confirmation });
      const status = await call("rename_workout", rename);
      assert.deepEqual(status, { request_id: rename.request_id, status: "saved" });
      const stored = await call("get_record", { record_id: second });
      assert.equal(stored.current_revision, 8);
      assert.equal(stored.data.name, undefined);
      for (const [i, route] of routes.entries()) {
        await assert.rejects(call("get_record", { record_id: route.record_id }));
        const read = (id) => JSON.parse(run(["records", "show", id, "--history", "--file", path, "--json"]));
        const original = index ? await api("/records/" + workouts[i]) : read(workouts[i]);
        const recording = index ? await api("/records/" + route.record_id) : read(route.record_id);
        assert.equal(recording.record.data.workout_session_id, workouts[i]);
        assert.equal(recording.record.data.reading_count, 2);
        assert.equal(original.record.data.source_id, source);
        assert.equal(original.record.data.description, "For the owner alone");
        assert.equal(original.record.data.name, i ? "Easy run" : "Morning run");
        assert.equal((original.revisions ?? original.history)[6].data.name, "Morning run");
      }
      if (index) {
        const full = await api("/records/" + second);
        assert.equal(full.record.data.name, "Easy run");
        assert.equal(full.record.data.description, "For the owner alone");
        assert.equal(full.revisions[6].data.name, "Morning run");
        const post = "/shared/records/" + record_id + "/corrections";
        await assert.rejects(
          api(post, "POST", { expected_revision: 8, data: { name: "private" } }, token),
          /403/,
        );
        const key = id(),
          data = { expected_revision: 8, data: { activity_type: "cycling" } };
        await api(post, "POST", data, token, key);
        await api("/apps/app-one", "DELETE");
        await assert.rejects(api(post, "POST", data, token, key), /403/);
        await assert.rejects(call("request_status", { request_id: draft.request_id }));
      } else {
        const pending = { ...draft, request_id: id(), expected_revision: 8 };
        await call("correct_workout", pending);
        const old = await owner("preview", pending);
        await owner("select", { index: 1 });
        await owner("select", { index: 0 });
        await assert.rejects(owner("confirm", { ...pending, confirmation: old.confirmation }));
        assert.equal((await call("get_record", { record_id })).current_revision, 8);
      }
    },
  );
