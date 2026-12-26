// One agent process, one approval page and one in-memory selection. Only the
// browser can choose a file. There is no HTTP endpoint for agent requests.
import { execFile } from "node:child_process";
import { once } from "node:events";
import { isAbsolute } from "node:path";
import { promisify } from "node:util";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { bridge, check, equal, id, Refusal } from "./common.mjs";
import { ownerPage } from "./companion.mjs";
import { createMcpServer } from "./server.mjs";
import { Source } from "./source.mjs";
import { tools, validate } from "./tools.mjs";

const run = promisify(execFile);
const mac = process.platform === "darwin";
async function openBrowser(url) {
  await run(mac ? "/usr/bin/open" : "/usr/bin/xdg-open", [url], { timeout: 10000 });
}
async function browse() {
  try {
    const { stdout } = mac
      ? await run("/usr/bin/osascript", [
          "-e",
          'POSIX path of (choose file with prompt "Choose your Athletic Standard record")',
        ])
      : await run("/usr/bin/zenity", ["--file-selection", "--file-filter=*.ath.sqlite"]);
    return stdout.trimEnd();
  } catch {
    throw new Refusal("Choose a file or enter the full path to your .ath.sqlite file.");
  }
}

const localTools = structuredClone(tools);
const accessTool = localTools.find((entry) => entry.name === "get_access");
accessTool.description +=
  " On first use the athlete chooses a record in their browser. Set open to true to reopen that page on request.";
accessTool.inputSchema.properties.open = {
  type: "boolean",
  description: "Open record access on this computer.",
};

export async function startLocal(
  client,
  demo,
  { open = openBrowser, transport = new StdioServerTransport() } = {},
) {
  check(["codex", "claude"].includes(client));
  const categories = await bridge({ op: "categories" });
  const permissions = categories.map(({ category, detail, summary }) => ({
    category,
    detail: summary ? "summary" : detail,
    operations: ["read"],
  }));
  const access = { recipient_kind: "app", permissions };
  const settings = {
    subject: id(),
    categories,
    ownerKey: id(),
    client: client === "codex" ? "Codex" : "Claude Code",
    sources: [
      { label: "Demo record", path: demo, access },
      { label: "My training record", personal: true, access },
    ],
  };
  const source = new Source(settings);
  // The short-lived ticket is passed to the system browser only. It cannot
  // authorize a tool call or approve a record. A second use always fails.
  const tickets = new Map();
  const ui = ownerPage(settings, source, {
    browse,
    redeem(ticket) {
      const match = [...tickets.keys()].find((value) => equal(value, ticket));
      check(
        match && tickets.get(match) > Date.now() && tickets.delete(match),
        "Reopen record access from your agent.",
      );
    },
    configure({ index, path, allowed, changes, details = [], confirmRestricted = [] }) {
      const src = settings.sources[index];
      check(
        src &&
          Array.isArray(allowed) &&
          allowed.length &&
          allowed.every((category) => permissions.some((p) => p.category === category)),
        "Choose what to share before you approve the record.",
      );
      if (src.personal) {
        check(
          typeof path === "string" && isAbsolute(path) && path.endsWith(".ath.sqlite"),
          "Choose your .ath.sqlite file.",
        );
      }
      const next = structuredClone(access);
      check(Array.isArray(details) && Array.isArray(confirmRestricted));
      for (const p of next.permissions) {
        if (!allowed.includes(p.category)) continue;
        const info = categories.find((c) => c.category === p.category);
        if (details.includes(p.category)) p.detail = info.detail;
        if (info.restricted)
          check(confirmRestricted.includes(p.category), "Confirm each sensitive category separately.");
        if (changes === true && p.category === "completed_workouts") p.operations.push("change");
      }
      settings.sources[index] = { ...src, path: src.personal ? path : demo, access: next };
    },
  });
  ui.listen(0, "127.0.0.1");
  await once(ui, "listening");

  let lastOpened = 0;
  async function show(request = "") {
    const now = Date.now();
    for (const [key, expires] of tickets) if (expires <= now) tickets.delete(key);
    check(tickets.size < 8, "Finish the open requests in your browser first.");
    const ticket = id();
    tickets.set(ticket, now + 60000);
    try {
      await open(source.ownerUrl + "#unlock=" + ticket + "&request=" + encodeURIComponent(request));
      lastOpened = now;
    } catch {
      tickets.delete(ticket);
      throw new Refusal("Could not open the browser. Run the agent on a desktop with a default browser.");
    }
  }
  // Keep the same single-call ordering as the paired companion.
  let pending = Promise.resolve();
  async function call(name, args) {
    try {
      let reopen = false;
      if (name === "get_access" && Object.hasOwn(args, "open")) {
        check(typeof args.open === "boolean");
        reopen = args.open;
        args = { ...args };
        delete args.open;
      }
      validate(name, args);
      if (reopen || (!source.selected && Date.now() - lastOpened > 10000)) await show();
      check(
        source.selected,
        "Choose a record and select Approve this record in your browser. Then ask again.",
      );
      const data = await source.call(name, args);
      if (data.review_url) {
        if (name !== "request_status") await show(data.request_id);
        // A normal link would open a locked page. Only the system browser
        // receives the one-use ticket for this review.
        delete data.review_url;
        data.review_in_browser = true;
      }
      return { ok: true, data };
    } catch (error) {
      return { ok: false, error: error instanceof Refusal ? error.message : "The source is unavailable." };
    }
  }
  const server = createMcpServer({
    tools: localTools,
    call(name, args) {
      pending = pending.then(() => call(name, args));
      return pending;
    },
  });
  function stop() {
    tickets.clear();
    source.revoke();
    ui.close();
    ui.closeAllConnections();
  }
  server.onclose = stop;
  try {
    await server.connect(transport);
    return server;
  } catch (error) {
    stop();
    throw error;
  }
}
