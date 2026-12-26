import assert from "node:assert/strict";
import { promisify } from "node:util";
import { execFile, execFileSync } from "node:child_process";
import { appendFileSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createServer, request as forward } from "node:http";
import { once } from "node:events";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { startHost, startSignIn, ISSUER, workout } from "../../examples/host-mcp/test/support.mjs";
import { binary, id } from "../common.mjs";
import { inputs, toolName } from "../commands.mjs";
import { tools } from "../tools.mjs";
import { pair } from "../companion.mjs";
import { relay } from "../relay.mjs";

export const grant = {
  category: "completed_workouts",
  detail: "summary",
  operations: ["read", "change"],
  window_start: "2000-01-01",
};
export const run = (args, opts = {}) => execFileSync(binary("ath"), args, { encoding: "utf8", ...opts });
export async function listen(server) {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return "http://127.0.0.1:" + server.address().port;
}
export async function lab(t, { extraPoints = false, comparisons = false } = {}) {
  const folder = mkdtempSync(join(realpathSync(tmpdir()), "ath-mcp-lab-"));
  const provider = await startSignIn();
  const host = await startHost(provider, ["test-puller"]);
  let proxy, server;
  const clients = [];
  t.after(async () => {
    for (const { session, device } of clients) {
      await session.close();
      device.stop();
    }
    proxy?.close();
    proxy?.closeAllConnections();
    server?.close();
    server?.closeAllConnections();
    await host.stop();
    await provider.stop();
    rmSync(folder, { recursive: true, force: true });
  });
  const subject = "invented-athlete";
  const ownerClient = "owner-app";
  const ownerToken = provider.token(subject, ownerClient);
  const ownerTokenFile = join(folder, "owner");
  writeFileSync(ownerTokenFile, ownerToken, { mode: 0o600 });
  const request = async (path, method = "GET", data, token = ownerToken, key = id()) => {
    const res = await fetch(host.url + "/v1/athletes" + path, {
      method,
      headers: {
        authorization: "Bearer " + token,
        "content-type": "application/json",
        "idempotency-key": key,
      },
      body: data && JSON.stringify(data),
    });
    const answer = await res.json();
    if (!res.ok) throw new Error(res.status + " " + JSON.stringify(answer));
    return answer;
  };
  const { athlete_id: athlete } = await request("", "POST", { display_name: "Invented" });
  const api = (path, ...args) => request("/" + athlete + path, ...args);
  const create = async (record_type, data) =>
    (await api("/records", "POST", { record_type, data })).records[0].record_id;
  const source = await create("source", {
    source_type: "manual",
    data_writer: "ath",
    data_route: "manual_entry",
  });
  const workouts = [];
  for (const [day, sport] of [
    ["2026-11-10", "running"],
    ["2026-11-11", "rowing"],
  ]) {
    const data = { ...workout(source, day, sport), name: "Morning run", description: "For the owner alone" };
    const record_id = await create("workout_session", data);
    for (let rev = 1; rev < 7; rev++)
      await api("/records/" + record_id + "/corrections", "POST", { expected_revision: rev, data });
    workouts.push(record_id);
  }
  const routes = workouts.map((workout_session_id, i) => {
    const { start_at, received_at, input_start_timestamp } = workout(
      source,
      "2026-11-" + (10 + i),
      "running",
    );
    return {
      record_type: "device_recording",
      record_id: "01930000-0000-7000-8000-00000000000" + (i + 1),
      piece_count: 1,
      data: {
        workout_session_id,
        source_id: source,
        received_at,
        received_at_basis: "import_time",
        quantity: "position",
        unit: "deg",
        reading_kind: "instant",
        start_at,
        end_at: start_at,
        input_start_timestamp,
        window_ms: 1,
        reading_count: 0,
        blocks: [],
      },
    };
  });
  const { write_id } = await api("/staged-writes", "POST", { records: routes });
  for (const i of [0, 1])
    await api("/staged-writes/" + write_id + "/pieces/" + i + "/0", "PUT", {
      offsets_ms: [0, 1000],
      values: [
        [46.001, 7.001],
        [46.002, 7.002],
      ],
    });
  await api("/staged-writes/" + write_id + "/commit", "POST");
  const wearable = await create("source", {
    source_type: "wearable",
    data_writer: "Invented watch",
    data_route: "invented_route",
  });
  const sample = workout(source, "2026-11-10", "running");
  for (const [type, quantity, n, unit] of [
    ["measurement_sample", "heart_rate", 122, "bpm"],
    ["point_measurement", "hrv_rmssd", 45, "ms"],
  ]) {
    await create(type, {
      source_id: wearable,
      recorded_at: sample.start_at,
      input_timestamp: sample.input_start_timestamp,
      received_at: sample.received_at,
      received_at_basis: "import_time",
      quantity,
      value: { standard_value: n, standard_unit: unit, input_value: n, input_unit: unit },
    });
  }
  if (extraPoints) {
    for (const [day, n] of [
      ["2026-11-11", 43],
      ["2026-11-12", 47],
    ]) {
      const row = workout(source, day, "running");
      await create("point_measurement", {
        source_id: wearable,
        recorded_at: row.start_at,
        input_timestamp: row.input_start_timestamp,
        received_at: row.received_at,
        received_at_basis: "import_time",
        quantity: "hrv_rmssd",
        value: { standard_value: n, standard_unit: "ms", input_value: n, input_unit: "ms" },
      });
    }
  }
  if (comparisons) {
    const another = await create("source", {
      source_type: "wearable",
      data_writer: "Another watch",
      data_route: "invented_second_route",
    });
    for (const [quantity, n, unit, source_id] of [
      ["hrv_rmssd", 46, "ms", another],
      ["resting_heart_rate", 55, "bpm", wearable],
      ["heart_rate", 141, "bpm", wearable],
    ]) {
      const end = quantity === "heart_rate";
      await create(end ? "measurement_sample" : "point_measurement", {
        source_id,
        quantity,
        recorded_at: end ? sample.end_at : sample.start_at,
        input_timestamp: end ? sample.input_end_timestamp : sample.input_start_timestamp,
        received_at: sample.received_at,
        received_at_basis: "import_time",
        value: { standard_value: n, standard_unit: unit, input_value: n, input_unit: unit },
        ...(source_id === another
          ? {
              provider_reporting_periods: [
                { period_type: "whoop_physiological_cycle", provider_period_id: "test-cycle" },
              ],
            }
          : {}),
      });
    }
  }
  const path = join(folder, "athlete.ath.sqlite");
  run(["host", "connect", host.url, "--client-id", ownerClient], {
    cwd: folder,
    env: { ...process.env, ATH_HOST_TOKEN: ownerToken },
  });
  // A second origin implements the same API below a path prefix. It uses the
  // real host for storage and access checks. It is not a third-party service.
  proxy = createServer((req, res) => {
    if (!req.url.startsWith("/service/")) {
      res.writeHead(404);
      res.end();
      return;
    }
    const onward = forward(
      host.url + req.url.slice("/service".length),
      { method: req.method, headers: req.headers },
      (response) => {
        res.writeHead(response.statusCode, response.headers);
        response.pipe(res);
      },
    );
    onward.on("error", () => {
      res.writeHead(503);
      res.end();
    });
    req.pipe(onward);
  });
  const service = (await listen(proxy)) + "/service";
  const copy = join(folder, "service.ath.sqlite");
  await promisify(execFile)(
    binary("ath"),
    ["host", "connect", service, "--client-id", ownerClient, "--to", copy],
    { cwd: folder, env: { ...process.env, ATH_HOST_TOKEN: ownerToken } },
  );
  const pairs = ["app-one", "app-two"].map((client) => ({ subject, client, secret: id() }));
  const settings = { issuer: ISSUER, jwks: provider.jwksUri, pairs };
  server = relay(settings);
  settings.url = await listen(server);
  async function connect(index = 0, permission = grant) {
    const binding = pairs[index];
    const token = provider.token(subject, binding.client);
    const tokenFile = join(folder, binding.client);
    writeFileSync(tokenFile, token, { mode: 0o600 });
    const permissions = Array.isArray(permission) ? permission : [permission];
    const access = { recipient_kind: "app", permissions };
    await api("/app-request", "PUT", { access: permissions }, token);
    await api("/apps/" + binding.client + "/access", "PUT", {
      access: permissions,
      confirm_restricted: permissions
        .filter((p) => ["location", "continuous_heart"].includes(p.category))
        .map((p) => p.category),
    });
    const ownerKey = id();
    const options = {
      ...binding,
      relay: settings.url,
      ownerKey,
      sources: [
        { path, access, label: "On this computer" },
        {
          label: "Self-hosted",
          copy: path,
          host: host.url,
          athlete,
          tokenFile,
          ownerTokenFile,
          subject,
          client: binding.client,
          ownerClient,
        },
        {
          label: "Compatible service",
          copy,
          host: service,
          athlete,
          tokenFile,
          ownerTokenFile,
          subject,
          client: binding.client,
          ownerClient,
        },
        {
          label: "Restore test",
          path: join(folder, "restore", "empty.ath.sqlite"),
          access,
        },
      ],
    };
    const device = pair(options);
    const ownerUrl = await listen(device.ui);
    const prepared = new Map();
    const initiated = new Map();
    let selected;
    const trace = (event) => {
      if (process.env.ATH_MCP_TEST_LOG)
        appendFileSync(process.env.ATH_MCP_TEST_LOG, JSON.stringify({ ...event, source: selected }) + "\n");
    };
    const owner = async (op, params = {}) => {
      const res = await fetch(ownerUrl + "/owner", {
        method: "POST",
        headers: { "content-type": "application/json", authorization: "Bearer " + ownerKey },
        body: JSON.stringify({ op, ...params }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data.error);
      if (op === "select") selected = params.index;
      if (op === "prepare" && data.review) {
        const { command, inputs } = data.review;
        prepared.set(params.request_id, {
          command,
          via: initiated.get(params.request_id),
          help: !!inputs.help,
          preview: !!inputs["opt.dry_run"] || !!inputs["opt.json"],
        });
      }
      if (
        op === "confirm" &&
        data.status === "completed" &&
        data.receipt?.status === 0 &&
        prepared.has(params.request_id)
      ) {
        trace(prepared.get(params.request_id));
        prepared.delete(params.request_id);
      }
      return data;
    };
    const session = new Client({ name: "fixture", version: "1" });
    const mcp = settings.url + "/mcp";
    const transport = new StreamableHTTPClientTransport(new URL(mcp), {
      requestInit: {
        headers: {
          authorization: "Bearer " + provider.token(subject, binding.client, mcp),
        },
      },
    });
    await session.connect(transport);
    const call = async (name, args = {}) => {
      const result = await session.callTool({ name, arguments: args });
      if (result.isError) throw new Error(result.content[0].text);
      if (result.structuredContent?.status === "pending" && name !== "request_status")
        initiated.set(result.structuredContent.request_id, name);
      trace({ tool: name });
      return result.structuredContent;
    };
    const client = { call, session, owner, device, options, token, ownerUrl };
    clients.push(client);
    return client;
  }
  return { folder, path, connect, api, host, provider, workouts, settings, proxy, routes, source };
}

export async function start(client, command) {
  const draft = { request_id: id(), command };
  const { review_url } = await client.call("start_workflow", draft);
  assert.ok(review_url.endsWith("#" + draft.request_id));
  const { form } = await client.owner("preview", draft);
  assert.equal(form.command, command);
  return draft;
}
// Send all chat inputs through the real MCP transport. Only missing private
// values may be filled in through the owner API. Check the form before saving.
export async function named(client, command, values = {}) {
  const name = toolName(command);
  const properties = tools.find((t) => t.name === name).inputSchema.properties;
  const args = { request_id: id() };
  const remaining = { ...values };
  if (properties.private_review) args.private_review = true;
  for (const [param, key] of inputs.get(name)) {
    if (!Object.hasOwn(values, key)) continue;
    const value = values[key];
    if (["mapping", "calculation"].includes(param) && value.includes("/")) continue;
    const type = properties[param].type;
    args[param] = type === "array" ? value.split("\n") : type === "integer" ? Number(value) : value;
    delete remaining[key];
  }
  if (values.until) {
    args.until = values.until;
    delete remaining.until;
  }
  const reply = await client.call(name, args);
  assert.equal(reply.status, "pending", command);
  assert.equal(reply.command, command);
  const draft = { request_id: args.request_id, command };
  const { form } = await client.owner("preview", draft);
  assert.equal(form.command, command);
  assert.deepEqual({ ...form.values, ...remaining }, values);
  return { draft, remaining };
}
export async function finish(client, command, values = {}) {
  const { draft, remaining } = values.help
    ? { draft: await start(client, command), remaining: values }
    : await named(client, command, values);
  const { confirmation } = await client.owner("prepare", { ...draft, values: remaining });
  const answer = await client.owner("confirm", { ...draft, confirmation });
  assert.equal(answer.status, "completed", JSON.stringify(answer.receipt));
  const result = await client.call("request_status", { request_id: draft.request_id });
  assert.equal(result.request_id, draft.request_id);
  assert.equal(result.status, "completed");
  if (values.help) assert.deepEqual(result, { request_id: draft.request_id, status: "completed" });
  else {
    assert.equal(result.command, command);
    if (command !== "ath log")
      assert.deepEqual(Object.keys(result).sort(), [
        "command",
        ...(result.records ? ["records"] : []),
        "request_id",
        "status",
      ]);
  }
  return answer.receipt;
}
