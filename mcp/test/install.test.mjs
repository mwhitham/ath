import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { binary } from "../common.mjs";
import { chooseClient, registration } from "../installer.mjs";

test("choose only the requested agent and refuse ambiguous installs", () => {
  assert.equal(chooseClient(["claude"], { CODEX_THREAD_ID: "test" }), "claude");
  assert.equal(chooseClient([], { CLAUDECODE: "1" }), "claude");
  assert.equal(chooseClient([], { CODEX_THREAD_ID: "test" }), "codex");
  assert.equal(
    chooseClient([], {}, (name) => name === "codex"),
    "codex",
  );
  assert.throws(() => chooseClient([], {}, () => true));
  assert.throws(() => chooseClient(["other"], {}, () => false));
});

test("use each client's own registration command and protect unrelated settings", () => {
  const script = "/example path/current/stdio.mjs";
  const missing = () => ({ status: 1, stderr: "No MCP server named athletic-standard" });
  const args = ["athletic-standard", "--", process.execPath, script];
  assert.deepEqual(registration("codex", script, missing), ["mcp", "add", ...args, "codex"]);
  assert.deepEqual(registration("claude", script, missing), [
    "mcp",
    "add",
    "--transport",
    "stdio",
    "--scope",
    "user",
    ...args,
    "claude",
  ]);
  const claude =
    "Scope: User config (available in all your projects)\nCommand: " +
    process.execPath +
    "\nArgs: " +
    script +
    " claude\n";
  assert.equal(
    registration("claude", script, () => ({ status: 0, stdout: claude })),
    null,
  );
  assert.throws(() => registration("claude", script, () => ({ status: 0, stdout: "Other command" })));
  assert.throws(() =>
    registration("codex", script, () => ({ status: 0, stdout: '{"transport":{"type":"http"}}' })),
  );
  assert.throws(() => registration("codex", script, () => ({ status: 1, stderr: "Invalid config" })));
});

test("the packed installer starts from an empty home and a repeat keeps the demo and registration", async (t) => {
  const tmp = mkdtempSync(join(realpathSync(tmpdir()), "ath installer "));
  t.after(() => rmSync(tmp, { recursive: true, force: true }));
  const root = fileURLToPath(new URL("../../", import.meta.url));
  const archive = execFileSync(
    "npm",
    ["pack", "--ignore-scripts", "--offline", "--silent", "--pack-destination", tmp],
    { cwd: root, encoding: "utf8", env: { ...process.env, npm_config_cache: join(tmp, "cache") } },
  ).trim();
  execFileSync("tar", ["-xzf", archive], { cwd: tmp });
  const pkg = join(tmp, "package");
  const script = join(pkg, "mcp/install.mjs");
  assert.ok(existsSync(join(pkg, "Cargo.lock")));
  assert.ok(existsSync(join(pkg, "mcp/package-lock.json")));
  execFileSync("cargo", ["metadata", "--offline", "--locked", "--no-deps", "--format-version", "1"], {
    cwd: pkg,
  });
  // Reuse the native program and locked modules already built by the test job.
  // The temporary agent has no accounts or access to a developer's settings.
  const bin = join(tmp, "bin");
  mkdirSync(bin);
  const stub = (name, code) =>
    writeFileSync(join(bin, name), "#!/usr/bin/env node\n" + code, { mode: 0o700 });
  stub(
    "cargo",
    `console.log(JSON.stringify({target:{name:"ath-bridge"},executable:${JSON.stringify(binary("ath-bridge"))}}))`,
  );
  stub(
    "npm",
    `require("node:fs").symlinkSync(${JSON.stringify(join(root, "mcp/node_modules"))}, "node_modules", "dir")`,
  );
  stub(
    "codex",
    `
    const fs = require("node:fs"), file = process.env.HOME + "/agent.json";
    const [, , mcp, op, name, separator, command, ...args] = process.argv;
    if (mcp !== "mcp" || name !== "athletic-standard") process.exit(2);
    if (op === "get") {
      if (!fs.existsSync(file)) { console.error("No MCP server named " + name); process.exit(1); }
      console.log(fs.readFileSync(file, "utf8"));
    } else if (op === "add" && separator === "--") {
      fs.writeFileSync(file, JSON.stringify({enabled:true,transport:{type:"stdio",command,args}}),{flag:"wx"});
    } else process.exit(2);
  `,
  );
  const env = { HOME: tmp, PATH: bin + ":" + process.env.PATH, CODEX_THREAD_ID: "test" };
  function run() {
    const result = spawnSync(process.execPath, [script], { cwd: tmp, env, encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /Verified 67 tools/);
  }
  run();
  const config = readFileSync(join(tmp, "agent.json"), "utf8");
  assert.doesNotMatch(config, /\.ath\.sqlite|ownerKey|secret/);
  const { transport } = JSON.parse(config);
  assert.ok(existsSync(transport.args[0]));
  const demo = join(tmp, ".athleticstandard/mcp/codex/demo/athlete.ath.sqlite");
  assert.ok(existsSync(demo));
  writeFileSync(demo, "keep this copy");
  run();
  assert.equal(readFileSync(demo, "utf8"), "keep this copy");
  assert.equal(readFileSync(join(tmp, "agent.json"), "utf8"), config);
});

test("the README and both setup guides use one npm install command", () => {
  const read = (file) => readFileSync(new URL("../../" + file, import.meta.url), "utf8");
  const snippet = read("docs/snippets/mcp-install.mdx");
  for (const file of ["docs/developers/ai/mcp-setup.mdx", "docs/guides/ai/connect-an-ai-app.mdx"]) {
    const page = read(file);
    assert.ok(page.includes('import InstallConnector from "/snippets/mcp-install.mdx"'));
    assert.ok(page.includes("<InstallConnector />"));
    assert.doesNotMatch(page, /--allow-git|EALLOWGIT|npx .*mwhitham\/ath#/);
  }
  const command = "npx -y athleticstandard@latest mcp install";
  for (const text of [snippet, read("README.md"), read("mcp/README.md")]) {
    assert.deepEqual(text.match(/^npx .*mcp install.*$|^npx .*mwhitham\/ath#.*$/gm), [command]);
  }
});
