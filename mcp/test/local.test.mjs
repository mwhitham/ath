import assert from "node:assert/strict";
import test from "node:test";
import { copyFileSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { tools } from "../tools.mjs";

const workouts = ["completed_workouts"];
async function session(t, agent = "codex") {
  const folder = mkdtempSync(join(realpathSync(tmpdir()), "ath local "));
  const demo = join(folder, "demo.ath.sqlite");
  const personal = join(folder, "other.ath.sqlite");
  const log = join(folder, "browser");
  copyFileSync(new URL("../../examples/demo-athlete/athlete.ath.sqlite", import.meta.url), demo);
  copyFileSync(demo, personal);
  const client = new Client({ name: "local-check", version: "1" });
  t.after(async () => {
    await client.close();
    rmSync(folder, { recursive: true, force: true });
  });
  // Substitute the OS browser only in this test process. Use the real
  // transport, private owner HTTP server, access checks and native bridge.
  const code = `
    import { appendFileSync } from "node:fs";
    import { startLocal } from "${new URL("../local.mjs", import.meta.url).href}";
    const server = await startLocal(process.argv[1], process.argv[2], {
      open: url => appendFileSync(process.argv[3], url + "\\n", { mode: 0o600 })
    });
    process.stdin.once("end", () => void server.close());
  `;
  await client.connect(
    new StdioClientTransport({
      command: process.execPath,
      args: ["--input-type=module", "-e", code, agent, demo, log],
    }),
  );
  function links() {
    try {
      return readFileSync(log, "utf8")
        .trim()
        .split("\n")
        .map((value) => new URL(value));
    } catch (error) {
      if (error.code === "ENOENT") return [];
      throw error;
    }
  }
  async function call(name, args = {}) {
    const reply = await client.callTool({ name, arguments: args });
    const text = JSON.stringify(reply);
    for (const link of links())
      assert.ok(!text.includes(new URLSearchParams(link.hash.slice(1)).get("unlock")));
    assert.ok(!text.includes(folder));
    return reply;
  }
  async function unlock(url = links().at(-1)) {
    const params = new URLSearchParams(url.hash.slice(1));
    const ticket = params.get("unlock");
    const post = (route, data, headers = {}) =>
      fetch(url.origin + route, {
        method: "POST",
        headers: { "content-type": "application/json", ...headers },
        body: JSON.stringify(data),
      });
    assert.equal((await post("/owner", { op: "settings" })).status, 403);
    assert.equal((await post("/unlock", { ticket }, { origin: "https://other.example" })).status, 403);
    const result = await post("/unlock", { ticket });
    assert.equal(result.status, 200);
    const { key } = await result.json();
    assert.equal((await post("/unlock", { ticket })).status, 403);
    return async (op, values = {}) => {
      const res = await post("/owner", { op, ...values }, { authorization: "Bearer " + key });
      const data = await res.json();
      if (!res.ok) throw new Error(data.error);
      return data;
    };
  }
  return { client, call, links, unlock, personal };
}

test("local discovery is silent and the agent cannot choose a file or approve its own access", async (t) => {
  const { client, call, links, unlock, personal } = await session(t);
  assert.deepEqual(
    (await client.listTools()).tools.map((tool) => tool.name),
    tools.map((tool) => tool.name),
  );
  assert.equal((await client.listResources()).resources.length, 3);
  assert.equal((await call("get_access", { path: personal })).isError, true);
  assert.equal((await call("get_access", { open: "true" })).isError, true);
  assert.equal(links().length, 0);
  assert.equal((await call("list_workout_summaries")).isError, true);
  const owner = await unlock();
  assert.equal((await owner("settings")).client, "Codex");
  assert.equal((await call("get_access")).isError, true);
  assert.equal(links().length, 1);
  await assert.rejects(owner("select", { index: 0 }));
  await assert.rejects(owner("select", { index: 1, path: "relative.ath.sqlite", allowed: workouts }));
  await assert.rejects(owner("select", { index: 0, allowed: ["personal_notes"] }));
  const link = personal + ".ath.sqlite";
  symlinkSync(personal, link);
  await assert.rejects(owner("select", { index: 1, path: link, allowed: workouts }));
  await owner("select", { index: 1, path: personal, allowed: workouts });
  const access = (await call("get_access")).structuredContent;
  assert.deepEqual(access.permissions, [
    { category: "completed_workouts", detail: "summary", operations: ["read"] },
  ]);
  assert.equal(
    (await call("list_workout_summaries")).structuredContent.workouts[0].activity_type,
    "crossfit",
  );
  const query = { operation: "summary", quantity: "hrv_rmssd" };
  assert.equal((await call("calculate", query)).isError, true);
  await call("get_access", { open: true });
  const page = await unlock();
  assert.equal((await page("settings")).path, personal);
  await page("select", { index: 0, allowed: [...workouts, "daily_heart"] });
  assert.equal((await call("calculate", query)).structuredContent.result[0].mean, 64);
  await page("revoke");
  assert.equal((await call("list_workout_summaries")).isError, true);
});

test("a local edit needs separate approval, stays on the selected file and cannot be replayed after disconnect", async (t) => {
  const { call, links, unlock, personal } = await session(t, "claude");
  await call("get_access");
  const owner = await unlock();
  assert.equal((await owner("settings")).client, "Claude Code");
  await owner("select", { index: 0, allowed: workouts });
  const edit = {
    request_id: "check-edit",
    record_id: "01890f3e-e7d3-7cc0-88c8-00000000000a",
    expected_revision: 1,
    changes: { activity_type: "walking" },
  };
  assert.equal((await call("correct_workout", edit)).isError, true);
  await owner("select", { index: 0, allowed: workouts, changes: true });
  const reply = (await call("correct_workout", edit)).structuredContent;
  assert.equal(reply.review_in_browser, true);
  assert.equal(reply.review_url, undefined);
  assert.equal(reply.status, "pending");
  assert.equal(links().length, 2);
  const review = await unlock();
  const { request_id } = edit;
  const { confirmation } = await review("preview", { request_id });
  assert.equal((await call("request_status", { request_id })).structuredContent.status, "pending");
  assert.equal(links().length, 2);
  assert.equal((await call("request_status", { request_id, confirmation })).isError, true);
  await review("confirm", { request_id, confirmation });
  assert.equal((await call("request_status", { request_id })).structuredContent.status, "saved");
  const activity = async () =>
    (await call("list_workout_summaries")).structuredContent.workouts[0].activity_type;
  assert.equal(await activity(), "walking");
  await owner("select", { index: 1, allowed: workouts, path: personal });
  assert.equal(await activity(), "crossfit");
  await owner("revoke");
  await assert.rejects(review("confirm", { request_id, confirmation }));
  assert.equal((await call("request_status", { request_id })).isError, true);
});
