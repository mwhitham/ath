// No OS password store, system schedule, external browser, gateway or provider.
import { createServer } from "node:http";
import { readFileSync, readdirSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { promisify } from "node:util";
import { execFile } from "node:child_process";
import { binary } from "../common.mjs";
import { lab, listen } from "./lab.mjs";

const page = (kind) =>
  JSON.parse(
    readFileSync(
      new URL("../../tests/fixtures/exports/connect/polar/" + kind + ".json", import.meta.url),
      "utf8",
    ),
  ).items;
export async function services(t) {
  const record = await lab(t);
  const keys = new Map(),
    log = [];
  const state = { exercise: page("exercises")[0], requests: log, keys };
  const server = createServer(async (req, res) => {
    const { pathname: path, searchParams: params } = new URL(req.url, root);
    const send = (body) => {
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify(body));
    };
    let body = "";
    for await (const chunk of req) body += chunk;
    if (path === "/test-store") {
      const { op, account, value } = JSON.parse(body);
      if (op === "set") keys.set(account, value);
      if (op === "delete") keys.delete(account);
      return send(keys.get(account) ?? null);
    }
    log.push(path);
    if (path === "/.well-known/openid-configuration")
      return send({
        issuer: root,
        authorization_endpoint: root + "/authorize",
        token_endpoint: root + "/host-token",
      });
    if (path === "/host-token")
      return send({
        access_token: record.provider.token("invented-athlete", "owner-app"),
        refresh_token: "test-only-refresh",
        token_type: "Bearer",
        expires_in: 3600,
      });
    if (params.has("state") && params.has("redirect_uri")) {
      const redirect = new URL(params.get("redirect_uri"));
      redirect.searchParams.set("state", params.get("state"));
      redirect.searchParams.set("code", "test-code");
      if (redirect.protocol === "https:") state.paste?.(redirect.href);
      else res.writeHead(302, { location: redirect.href });
      return res.end();
    }
    if (path === "/activitylist-service/activities/search/activities")
      return send([
        {
          activityId: 7001,
          activityName: "Example loop",
          startTimeGMT: "2026-08-09T15:00:00.000Z",
          duration: 600,
          activityType: { typeKey: "running" },
        },
      ]);
    if (path === "/personalapitoken-service/personal-api/personal-api-key/token")
      return res.end("aaaa.bbbbbbbb.cccc");
    const token = {
      access_token: "test-access",
      refresh_token: "test-refresh",
      x_user_id: 4242,
      expires_in: 3600,
    };
    if (path === "/v2/oauth2") return send({ status: 0, body: { ...token, userid: "4242" } });
    if (path.endsWith("/token")) return send(token);
    if (path === "/v3/users" || path === "/v3/users/4242") return send({});
    if (path === "/v3/exercises") return send([state.exercise]);
    if (path === "/v3/users/sleep/available") return send({ available: [] });
    if (path === "/v3/users/nightly-recharge") return send({ recharges: [] });
    if (path === "/v3/users/activities" || path === "/v3/users/cardio-load/date") return send([]);
    if (path === "/v3/users/physical-info") return send(page("physical_info")[0]);
    if (path === "/models") return send({ data: [{ id: "test/steady", name: "Steady", reasoning: true }] });
    if (path === "/chat/completions") {
      state.lastModel = JSON.parse(body);
      const reply = {
        predicted_score: { duration_s: 290 },
        predicted_range: { low: { duration_s: 280 }, high: { duration_s: 300 } },
        confidence: "moderate",
        reasoning: "Anchored on the latest result.",
      };
      return send({ model: "test/steady", choices: [{ message: { content: JSON.stringify(reply) } }] });
    }
    res.writeHead(404);
    res.end();
  });
  const root = await listen(server);
  const jobs = join(record.folder, "jobs");
  mkdirSync(jobs);
  const variables = {
    ATH_LAB_PORT: new URL(root).port,
    ATH_SCHEDULER_FOLDER: jobs,
    ATH_BRIDGE_EXECUTABLE: join(
      dirname(binary("ath-bridge")),
      "examples",
      "ath-bridge-lab" + (process.platform === "win32" ? ".exe" : ""),
    ),
  };
  const old = new Map(Object.keys(variables).map((key) => [key, process.env[key]]));
  Object.assign(process.env, variables);
  t.after(() => {
    for (const [key, value] of old)
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    server.close();
    server.closeAllConnections();
  });
  const tasks = () => readdirSync(jobs).map((file) => JSON.parse(readFileSync(join(jobs, file), "utf8")));
  const runJob = async (job) => {
    if (job.program !== variables.ATH_BRIDGE_EXECUTABLE) throw new Error("Expected the lab executable.");
    const result = await promisify(execFile)(job.program, job.arguments);
    return JSON.parse(result.stdout);
  };
  return { ...record, state, root, tasks, runJob };
}
