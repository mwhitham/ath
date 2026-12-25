import assert from "node:assert/strict";
import test from "node:test";
import { lab } from "./lab.mjs";

test("each client has a separate choice, grant, and continuation on both sources", async (t) => {
  const { connect, api } = await lab(t);
  const a = await connect(),
    b = await connect(1, { category: "daily_sleep", detail: "summary", operations: ["read"] });
  const list = "list_workout_summaries";
  await assert.rejects(a.call(list));
  for (const index of [0, 1]) {
    await a.owner("select", { index });
    await b.owner("select", { index });
    const first = await a.call(list, { limit: 1 });
    assert.equal(first.workouts.length, 1);
    assert.ok(first.next);
    assert.doesNotMatch(JSON.stringify(first), /Morning run|owner alone/);
    const second = await a.call(list, { limit: 1, after: first.next });
    assert.equal(second.next, null);
    assert.notEqual(second.workouts[0].record_id, first.workouts[0].record_id);
    assert.deepEqual((await b.call(list)).workouts, []);
    await assert.rejects(b.call(list, { after: first.next, limit: 1 }));
    await assert.rejects(a.call(list, { after: first.next, limit: 2 }));
    if (index) await api("/apps/app-one", "DELETE");
    else await a.owner("revoke");
    await assert.rejects(a.call(list, { after: first.next, limit: 1 }));
    assert.deepEqual((await b.call(list)).workouts, []);
  }
  b.device.stop();
  await assert.rejects(b.call(list));
});

test("another subject, a host token, an unapproved origin and an offline host are refused", async (t) => {
  const { connect, provider, settings, proxy } = await lab(t);
  const client = await connect();
  const resource = settings.url + "/mcp";
  for (const [token, status] of [
    [provider.token("second-athlete", "app-one", resource), 403],
    [client.token, 401],
  ]) {
    const res = await fetch(resource, { method: "POST", headers: { authorization: "Bearer " + token } });
    assert.equal(res.status, status);
  }
  const blocked = await fetch(resource, {
    method: "POST",
    headers: { origin: "https://unapproved.invalid" },
  });
  assert.equal(blocked.status, 403);
  const meta = await (await fetch(settings.url + "/.well-known/oauth-protected-resource/mcp")).json();
  assert.equal(meta.resource, resource);
  await client.owner("select", { index: 2 });
  const first = await client.call("list_workout_summaries", { limit: 1 });
  assert.ok(first.next);
  const second = await client.call("list_workout_summaries", { limit: 1, after: first.next });
  assert.equal(second.next, null);
  assert.notEqual(first.workouts[0].record_id, second.workouts[0].record_id);
  proxy.close();
  proxy.closeAllConnections();
  await assert.rejects(client.call("list_workout_summaries"));
  await assert.rejects(client.call("get_record", { record_id: first.workouts[0].record_id }));
});

test("chart resources contain no record data and plain clients get text and structured results", async (t) => {
  const { connect } = await lab(t);
  const { owner, session } = await connect();
  await owner("select", { index: 0 });
  const { resources } = await session.listResources();
  const { contents } = await session.readResource({ uri: resources[0].uri });
  assert.equal(contents[0].mimeType, "text/html;profile=mcp-app");
  assert.doesNotMatch(contents[0].text, /Morning run|For the owner|eval\(|innerHTML|fetch\(/);
  assert.match(contents[0].text, /ui\/notifications\/tool-result/);
  const result = await session.callTool({ name: "list_workout_summaries", arguments: {} });
  assert.equal(result.structuredContent.workouts.length, 2);
  assert.match(result.content[0].text, /running|rowing/);
  assert.doesNotMatch(JSON.stringify(result), /Morning run|For the owner/);
});
