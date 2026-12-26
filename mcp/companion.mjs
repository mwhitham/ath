import { createServer } from "node:http";
import { pathToFileURL } from "node:url";
import { setTimeout as sleep } from "node:timers/promises";
import { readFile } from "node:fs/promises";
import { body, check, config, endpoint, equal, Refusal, send } from "./common.mjs";
import { Source } from "./source.mjs";

export function pair(settings) {
  check(
    settings.secret?.length >= 32 &&
      settings.ownerKey?.length >= 32 &&
      !equal(settings.secret, settings.ownerKey),
  );
  check(
    settings.subject && settings.client && Array.isArray(settings.sources) && settings.sources.length > 0,
  );
  check(new Set(settings.sources.map((src) => src.label)).size === settings.sources.length);
  const source = new Source(settings);
  const controller = new AbortController();
  const { signal } = controller;
  const address = endpoint(settings.relay);
  async function post(route, data) {
    const res = await fetch(address + route, {
      method: "POST",
      redirect: "error",
      headers: { authorization: "Bearer " + settings.secret, "content-type": "application/json" },
      body: JSON.stringify(data),
      signal: AbortSignal.any([signal, AbortSignal.timeout(25000)]),
    });
    check(res.ok);
    return res.json();
  }
  // Do not accept a second operation until the first one has finished.
  async function poll() {
    let job;
    while (!signal.aborted) {
      try {
        job ??= await post("/poll", {});
        if (!job) continue;
        check(job.subject === settings.subject && job.client === settings.client);
        let answer;
        try {
          answer = { ok: true, data: await source.call(job.name, job.args) };
        } catch (err) {
          answer = { ok: false, error: err instanceof Refusal ? err.message : "The source is unavailable." };
        }
        job = await post("/reply", { ticket: job.ticket, answer });
      } catch {
        job = undefined;
        if (!signal.aborted) await sleep(500);
      }
    }
  }
  const ui = ownerPage(settings, source);
  ui.once("listening", poll);
  ui.once("close", () => controller.abort());
  return {
    ui,
    source,
    stop() {
      source.revoke();
      controller.abort();
      ui.close();
      ui.closeAllConnections();
    },
  };
}

export function ownerPage(settings, source, local) {
  const ui = createServer(async (req, res) => {
    try {
      const expected = "127.0.0.1:" + ui.address().port;
      check(
        req.headers.host === expected && (!req.headers.origin || req.headers.origin === "http://" + expected),
      );
      res.setHeader("Cache-Control", "no-store");
      res.setHeader(
        "Content-Security-Policy",
        "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
      );
      const home = local ? "/local" : "/";
      if (req.method === "GET" && [home, "/owner.js", "/owner.css"].includes(req.url)) {
        const file = req.url === home ? "owner.html" : req.url.slice(1);
        res.setHeader(
          "Content-Type",
          file.endsWith(".js")
            ? "text/javascript"
            : file.endsWith(".css")
              ? "text/css"
              : "text/html; charset=utf-8",
        );
        return res.end(await readFile(new URL(file, import.meta.url)));
      }
      if (local && req.method === "POST" && req.url === "/unlock") {
        local.redeem((await body(req, 256)).ticket);
        return send(res, 200, { key: settings.ownerKey });
      }
      check(
        req.method === "POST" &&
          req.url === "/owner" &&
          equal(settings.ownerKey, /^Bearer ([^ ]+)$/.exec(req.headers.authorization || "")?.[1]),
      );
      const action = await body(req, 36 * 1024 * 1024);
      if (local && action.op === "browse") return send(res, 200, { path: await local.browse() });
      if (action.op === "permissions") return send(res, 200, await source.permissions(action.index));
      if (action.op === "select") {
        check(Number.isInteger(action.index));
        if (local) local.configure(action);
        await source.select(action.index, action.allowed, action.shareProviders);
      } else if (action.op === "revoke") source.revoke();
      else if (action.op !== "settings") return send(res, 200, await source.owner(action));
      return send(res, 200, {
        client: settings.client,
        ...(local && { desktop: true, path: source.selected?.personal ? source.selected.path : undefined }),
        sources: settings.sources.map((src) => src.label),
        selected: source.selected?.label,
        hosted: !!source.selected?.host,
      });
    } catch (err) {
      send(res, 403, { error: err instanceof Refusal ? err.message : "The operation was refused." });
    }
  });
  ui.once("listening", () => {
    source.ownerUrl = "http://127.0.0.1:" + ui.address().port + (local ? "/local" : "/");
  });
  return ui;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const settings = config();
  const { ui } = pair(settings);
  ui.listen(settings.port || 0, "127.0.0.1", () =>
    console.error("Open http://127.0.0.1:" + ui.address().port + "/ on this computer."),
  );
}
