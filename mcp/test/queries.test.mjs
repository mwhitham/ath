import test from "node:test";
import assert from "node:assert/strict";
import { lab, run, grant } from "./lab.mjs";

const heart = { ...grant, category: "daily_heart", operations: ["read"] };
const route = { ...heart, category: "location", detail: "detail" };
for (const index of [0, 1, 2]) {
  test("calculate from visible inputs and preserve units on source " + index, async (t) => {
    const { connect, path, api } = await lab(t, { extraPoints: true });
    const { owner, call } = await connect(0, heart);
    await owner("select", { index });
    const quantity = "hrv_rmssd";
    const { permissions } = await call("get_access");
    assert.equal(permissions[0].category, "daily_heart");
    assert.deepEqual(await call("get_record_counts"), { counts: { point_measurement: 3 }, total: 3 });
    const {
      measurements: [point],
      next,
    } = await call("list_measurements", { quantity, record_type: "point_measurement" });
    assert.equal(next, null);
    const page = { quantity, record_type: "point_measurement", limit: 2 };
    const first = await call("list_measurements", page);
    assert.equal(first.measurements.length, 2);
    assert.ok(first.next);
    const last = await call("list_measurements", { ...page, after: first.next });
    assert.equal(last.measurements.length, 1);
    assert.equal(last.next, null);
    await assert.rejects(call("list_measurements", { ...page, after: first.next, quantity: "heart_rate" }));
    assert.deepEqual(point.data.value, {
      standard_value: 45,
      standard_unit: "ms",
      input_value: 45,
      input_unit: "ms",
    });
    const source_id = point.data.source_id;
    assert.ok(source_id);
    for (const operation of ["summary", "baseline", "trend", "coverage"]) {
      const args = ["calculate", operation, quantity, "--file", path, "--json", "--timezone", "UTC"];
      const expected = JSON.parse(run(args));
      const result = await call("calculate", { operation, quantity, time_zone: "UTC" });
      assert.deepEqual(result, expected);
      assert.doesNotMatch(JSON.stringify(result), /For the owner|Morning run|46\.001/);
    }
    const result = await call("calculate", { operation: "summary", quantity, source_id });
    assert.equal(result.result[0].mean, 45);
    assert.equal(result.unit, "ms");
    assert.deepEqual((await call("list_measurements", { quantity: "heart_rate" })).measurements, []);
    await assert.rejects(call("calculate", { operation: "summary", quantity: "heart_rate" }));
    await assert.rejects(call("calculate", { operation: "summary", quantity, from: "2026-01-01" }));
    await assert.rejects(call("calculate", { operation: "summary", quantity, path }));
    if (index) {
      await api("/apps/app-one", "DELETE");
      await assert.rejects(call("calculate", { operation: "summary", quantity }));
    }
  });
  test("history and location need separate permissions on source " + index, async (t) => {
    const { connect, workouts, routes } = await lab(t);
    const a = await connect();
    await a.owner("select", { index });
    const history = await a.call("get_record_history", { record_id: workouts[0] });
    assert.equal(history.record.current_revision, 7);
    assert.equal(history.revisions.length, 7);
    assert.doesNotMatch(JSON.stringify(history), /Morning run|For the owner|46\.001/);
    const record_id = routes[0].record_id;
    await assert.rejects(a.call("get_recording", { record_id }));
    await assert.rejects(a.call("get_record_history", { record_id }));
    const b = await connect(1, [grant, route]);
    await b.owner("select", { index });
    const data = await b.call("get_recording", { record_id });
    assert.deepEqual(data.offsets_ms, [0, 1000]);
    assert.deepEqual(data.values, [
      [46.001, 7.001],
      [46.002, 7.002],
    ]);
    await assert.rejects(b.call("get_recording", { record_id: workouts[0] }));
  });
}

for (const index of [0, 1, 2])
  test(
    "compare sources, pair quantities, group provider periods and measure drift on source " + index,
    async (t) => {
      const { connect, workouts, path } = await lab(t, { comparisons: true });
      const { owner, call } = await connect(0, [
        grant,
        heart,
        { ...heart, category: "continuous_heart", detail: "detail" },
      ]);
      await owner("select", { index });
      const quantity = "hrv_rmssd";
      const { measurements } = await call("list_measurements", {
        quantity,
        record_type: "point_measurement",
      });
      const [source_id, compare_source_id] = measurements.map((r) => r.data.source_id);
      assert.notEqual(source_id, compare_source_id);
      for (const [operation, q, options, flags] of [
        [
          "compare-sources",
          quantity,
          { source_id, compare_source_id },
          ["--source", source_id, "--compare-source", compare_source_id],
        ],
        [
          "correlation",
          quantity,
          { source_id, other_quantity: "resting_heart_rate" },
          ["--source", source_id, "--other-quantity", "resting_heart_rate"],
        ],
        [
          "provider-period-summary",
          quantity,
          { period_type: "whoop_physiological_cycle" },
          ["--period-type", "whoop_physiological_cycle"],
        ],
        ["workout-drift", "heart_rate", { workout_session_id: workouts[0] }, ["--session", workouts[0]]],
      ]) {
        const expected = JSON.parse(
          run(["calculate", operation, q, ...flags, "--file", path, "--timezone", "UTC", "--json"]),
        );
        assert.deepEqual(
          await call("calculate", { operation, quantity: q, ...options, time_zone: "UTC" }),
          expected,
          operation,
        );
      }
      const partial = await connect(1, heart);
      await partial.owner("select", { index });
      await assert.rejects(
        partial.call("calculate", {
          operation: "workout-drift",
          quantity: "heart_rate",
          workout_session_id: workouts[0],
        }),
      );
    },
  );
