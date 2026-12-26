// Only successful SDK calls and confirmed native receipts count. Keep names,
// never request inputs, records, credentials or private output.
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { bridge } from "../common.mjs";
import { toolName } from "../commands.mjs";
import { tools } from "../tools.mjs";
import assert from "node:assert/strict";

const dir = fileURLToPath(new URL(".", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "ath-mcp-check-"));
const log = join(scratch, "calls");
try {
  const files = readdirSync(dir)
    .filter((f) => f.endsWith(".test.mjs"))
    .sort()
    .map((f) => join(dir, f));
  const run = spawnSync(process.execPath, ["--test", ...files], {
    stdio: "inherit",
    env: { ...process.env, ATH_MCP_TEST_LOG: log },
  });
  if (run.error) throw run.error;
  if (run.status !== 0) process.exitCode = run.status || 1;
  else {
    const receipts = readFileSync(log, "utf8")
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line));
    const inventory = await bridge({ op: "inventory" });
    const actions = inventory.filter((row) => row.action).map((row) => row.command);
    const calls = receipts.filter((r) => r.command && !r.help);
    for (const source of [0, 1, 2]) {
      const missing = actions.filter(
        (command) =>
          !calls.some((r) => r.source === source && r.command === command && r.via === toolName(command)),
      );
      assert.deepEqual(
        missing,
        [],
        "Missing completed named tools on source " + source + " · " + missing.join(", "),
      );
      const missingTools = tools
        .filter((t) => !receipts.some((r) => r.source === source && r.tool === t.name))
        .map((t) => t.name);
      assert.deepEqual(
        missingTools,
        [],
        "Missing successful tools on source " + source + " · " + missingTools.join(", "),
      );
      const help = new Set(receipts.filter((r) => r.source === source && r.help).map((r) => r.command));
      assert.equal(help.size, inventory.length);
    }
    for (const command of [
      "ath migrate",
      "ath repair",
      "ath import",
      "ath predict",
      "ath grade",
      "ath erase",
      "ath correct",
      "ath delete",
      "ath link",
      "ath log",
    ]) {
      assert.ok(
        calls.some((r) => r.command === command && !r.preview),
        "Only previews ran for " + command,
      );
    }
    console.log(
      "Verified " +
        tools.length +
        " tools and " +
        actions.length +
        " command actions beyond help. Checked " +
        inventory.length +
        " help entries on each source.",
    );
  }
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
