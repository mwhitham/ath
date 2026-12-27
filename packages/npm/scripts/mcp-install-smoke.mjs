#!/usr/bin/env node
/**
 * `ath mcp install`, `status`, `access`, and `remove` through the packed npm
 * package (build-history/v3.3.0/spec.md section 18). For each npm version below,
 * this script installs that npm, installs the packed athleticstandard tarball
 * globally into a temporary prefix with it, and runs the installed `ath`
 * against each of the nine AI apps in a temporary home folder. It reads every
 * file each app reads afterwards, and starts every entry it finds there.
 *
 * Usage:
 *
 *   node packages/npm/scripts/mcp-install-smoke.mjs <tarball> [--npm <version>]... [--keep]
 *
 * Without --npm, it runs with each version in NPM_VERSIONS. npm itself, and
 * the package's runtime dependencies, come from the npm registry; the tarball
 * comes from pack.mjs. No real app is touched: Claude Code is changed through
 * its own `claude` command, so a stand-in `claude` on PATH records its
 * arguments and writes `~/.claude.json` as Claude Code does. Every other app
 * is a settings file in the temporary home. No browser opens (ATH_NO_BROWSER).
 *
 * Steps for each npm version:
 *
 * 1. Install that npm into its own folder, and check its version.
 * 2. `npm install -g --prefix <prefix> <tarball>`. On Windows the prefix is a
 *    folder named npm, as npm's own default %APPDATA%\npm is, because ath
 *    recognizes a global npm install by that layout.
 * 3. Make a record with `ath init`, and give each app another entry of its own.
 * 4. `ath mcp install <every app> --access read-only --yes --json`: each app
 *    is added, its file names the native program inside the prefix with
 *    `mcp serve --app <app>`, its other entry stays, and the settings file holds
 *    the record and the access. Each entry starts a connector that answers.
 * 5. `ath mcp status --json` reports each app as set up, with the program found
 *    and the package's version.
 * 6. `ath mcp access` changes one app's access, then every app's, and no app's
 *    file changes.
 * 7. `ath mcp remove --yes --json` takes out every entry and every app's
 *    settings, and keeps the other entries.
 *
 * Every step runs even if an earlier one failed, as far as it can. The exit
 * status is 1 when any step failed.
 */
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { environmentValue, npmScripts, packedManifest, readTarball, TARGETS } from "./package-tools.mjs";

/**
 * The newest npm 11 and npm 12 releases on 27 December 2026, from npm's
 * release page (https://github.com/npm/cli/releases) and the registry: both
 * were published on 18 and 19 November 2026. npm 12 needs Node.js ^22.22.2,
 * ^24.15.0, or 26 and later.
 */
export const NPM_VERSIONS = ["11.21.3", "12.2.3"];

/** Every app `ath mcp install` can set up (spec section 14.1). */
const APPS = ["claude-code", "codex", "claude-desktop", "cursor", "vscode", "gemini", "antigravity", "devin", "grok"];

const windows = process.platform === "win32";
const mac = process.platform === "darwin";

function usage(message) {
  console.error(`mcp-install-smoke: ${message}`);
  console.error("usage: node packages/npm/scripts/mcp-install-smoke.mjs <tarball> [--npm <version>]... [--keep]");
  process.exit(2);
}

let parsed;
try {
  parsed = parseArgs({
    options: {
      npm: { type: "string", multiple: true, default: [] },
      keep: { type: "boolean", default: false },
    },
    allowPositionals: true,
    strict: true,
  });
} catch (error) {
  usage(error.message);
}
if (parsed.positionals.length !== 1) {
  usage("give exactly one tarball");
}
const tarball = resolve(parsed.positionals[0]);
if (!existsSync(tarball)) {
  usage(`${tarball} does not exist`);
}
const versions = parsed.values.npm.length > 0 ? parsed.values.npm : NPM_VERSIONS;
const manifest = packedManifest(readTarball(tarball));
const target = TARGETS.find((item) => item.target === `${process.platform}-${process.arch}`);
if (target === undefined) {
  usage(`this system (${process.platform}-${process.arch}) is not a packed target`);
}

const results = [];
function record(step, ok, detail) {
  results.push({ step, ok, detail });
  console.log(`${ok ? "ok    " : "FAILED"} ${step}${detail ? `: ${detail}` : ""}`);
  return ok;
}

/** Run a step; an exception fails it with its message. */
function step(name, check) {
  try {
    const detail = check();
    return record(name, true, typeof detail === "string" ? detail : "");
  } catch (error) {
    return record(name, false, error.message);
  }
}

function expect(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

function describe(result) {
  const output = `${result.stdout ?? ""}${result.stderr ?? ""}`.trim();
  const end = result.error?.message ?? (result.signal !== null ? `signal ${result.signal}` : `status ${result.status}`);
  return output === "" ? end : `${end}\n${output}`;
}

/** Paths compare by their real location, ignoring case on Windows. */
function samePath(left, right) {
  const real = (path) => {
    const full = resolve(path);
    const found = existsSync(full) ? realpathSync.native(full) : full;
    return windows ? found.toLowerCase() : found;
  };
  return real(left) === real(right);
}

function readJson(path) {
  return JSON.parse(readFileSync(path, "utf8"));
}

/**
 * The keys of one table in a TOML file, such as `mcp_servers.ath`: strings,
 * arrays of strings, numbers, and booleans, which is all an app entry holds.
 * `null` when the file has no such table.
 */
function tomlTable(text, name) {
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((line) => line.trim() === `[${name}]`);
  if (start === -1) {
    return null;
  }
  const value = (raw) => {
    const text = raw.trim();
    if (text.startsWith('"')) return JSON.parse(text);
    if (text.startsWith("'")) return text.slice(1, -1);
    if (text === "true" || text === "false") return text === "true";
    if (text.startsWith("[")) {
      const items = [];
      const inner = text.slice(1, -1);
      const pattern = /\s*("(?:[^"\\]|\\.)*"|'[^']*')\s*,?/gy;
      let match;
      while ((match = pattern.exec(inner)) !== null && match[0] !== "") {
        items.push(value(match[1]));
      }
      return items;
    }
    return Number(text);
  };
  const table = {};
  for (const line of lines.slice(start + 1)) {
    if (line.trim().startsWith("[")) break;
    const equals = line.indexOf("=");
    if (equals === -1 || line.trim().startsWith("#")) continue;
    table[line.slice(0, equals).trim()] = value(line.slice(equals + 1));
  }
  return table;
}

// ---- One temporary computer for each npm version ---------------------------------------

const work = mkdtempSync(join(realpathSync.native(tmpdir()), "ath-mcp-install-"));
const { npm: currentNpm } = npmScripts();

/** The folders and environment of one run. */
function computer(version) {
  const root = join(work, `npm-${version}`);
  const home = join(root, "home");
  const appData = join(home, "AppData");
  const bin = join(root, "bin");
  const training = join(root, "training");
  const npmFolder = join(root, "npm");
  // npm's default global folder on Windows is %APPDATA%\npm.
  const prefix = windows ? join(appData, "npm") : join(root, "global");
  for (const folder of [home, appData, bin, training, npmFolder, prefix]) {
    mkdirSync(folder, { recursive: true });
  }
  const env = {};
  for (const [key, value] of Object.entries(process.env)) {
    const name = key.toUpperCase();
    const dropped =
      ["PATH", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "NODE_OPTIONS", "NODE_PATH"].includes(name) ||
      ["XDG_CONFIG_HOME", "CODEX_HOME", "COPILOT_HOME", "CLAUDE_CONFIG_DIR", "BUN_INSTALL"].includes(name) ||
      name.startsWith("ATH_") ||
      name.startsWith("NPM_") ||
      name.startsWith("CARGO") ||
      name.startsWith("RUSTUP");
    if (!dropped) {
      env[key] = value;
    }
  }
  env.HOME = home;
  env.USERPROFILE = home;
  env.APPDATA = appData;
  env.LOCALAPPDATA = join(appData, "Local");
  env.npm_config_cache = join(root, "npm-cache");
  env.npm_config_update_notifier = "false";
  env.npm_config_fund = "false";
  env.npm_config_audit = "false";
  env.ATH_NO_BROWSER = "1";
  // PATH: the stand-in `claude`, Node, and the system's own tools. On Linux
  // and macOS Node is linked into the stand-in folder, because Node's own
  // folder may hold an `ath` or a `claude` of the person running this.
  if (windows) {
    const systemRoot = environmentValue(process.env, "SystemRoot") ?? "C:\\Windows";
    env.PATH = [bin, dirname(process.execPath), join(systemRoot, "System32")].join(";");
  } else {
    symlinkSync(process.execPath, join(bin, "node"));
    env.PATH = [bin, "/usr/bin", "/bin"].join(":");
  }
  return { version, root, home, appData, bin, training, npmFolder, prefix, env };
}

/** The stand-in `claude`: it records its arguments and keeps `~/.claude.json`. */
function standInClaude(machine) {
  const script = join(machine.root, "claude-stand-in.mjs");
  writeFileSync(
    script,
    `import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const home = process.env.HOME ?? process.env.USERPROFILE;
const args = process.argv.slice(2);
appendFileSync(join(home, "claude-calls.log"), JSON.stringify(args) + "\\n");
const file = join(home, ".claude.json");
const settings = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
settings.mcpServers ??= {};
if (args[0] === "mcp" && args[1] === "add" && args[2] === "-s" && args[3] === "user" && args[5] === "--") {
  settings.mcpServers[args[4]] = { type: "stdio", command: args[6], args: args.slice(7), env: {} };
} else if (args[0] === "mcp" && args[1] === "add-json") {
  settings.mcpServers[args[4]] = JSON.parse(args[5]);
} else if (args[0] === "mcp" && args[1] === "remove") {
  delete settings.mcpServers[args[4]];
} else {
  process.stderr.write("the stand-in claude does not know " + args.join(" ") + "\\n");
  process.exit(2);
}
writeFileSync(file, JSON.stringify(settings, null, 2) + "\\n");
`,
  );
  if (windows) {
    writeFileSync(join(machine.bin, "claude.cmd"), `@echo off\r\n"${process.execPath}" "${script}" %*\r\n`);
  } else {
    writeFileSync(join(machine.bin, "claude"), `#!/bin/sh\nexec node '${script}' "$@"\n`, { mode: 0o755 });
  }
}

/** Where each app keeps its entries, as spec section 14.1 lists them. */
function appFile(machine, app) {
  const { home, appData } = machine;
  const config = join(home, ".config");
  return {
    "claude-code": join(home, ".claude.json"),
    codex: join(home, ".codex", "config.toml"),
    "claude-desktop": join(
      mac ? join(home, "Library", "Application Support") : windows ? appData : config,
      "Claude",
      "claude_desktop_config.json",
    ),
    cursor: join(home, ".cursor", "mcp.json"),
    vscode: join(home, ".copilot", "mcp-config.json"),
    gemini: join(home, ".gemini", "settings.json"),
    antigravity: join(home, ".gemini", "config", "mcp_config.json"),
    devin: windows ? join(appData, "devin", "mcp_config.json") : join(config, "devin", "mcp_config.json"),
    grok: join(home, ".grok", "config.toml"),
  }[app];
}

/** The Athletic Standard settings file (spec section 11). */
function settingsFile(machine) {
  const folder = mac
    ? join(machine.home, "Library", "Application Support")
    : windows
      ? machine.appData
      : join(machine.home, ".config");
  return join(folder, "athleticstandard", "mcp.json");
}

/** Give each app one entry of its own, which every command must keep. */
function seedApps(machine) {
  for (const app of APPS) {
    const file = appFile(machine, app);
    mkdirSync(dirname(file), { recursive: true });
    if (file.endsWith(".toml")) {
      writeFileSync(file, '# the athlete\'s own settings\n[mcp_servers.notes]\ncommand = "notes"\n');
    } else {
      writeFileSync(file, `${JSON.stringify({ mcpServers: { notes: { command: "notes", args: [] } } }, null, 2)}\n`);
    }
  }
}

/** The entry named `name` in an app's file, as the app reads it, or null. */
function entryOf(machine, app, name = "ath") {
  const file = appFile(machine, app);
  if (!existsSync(file)) return null;
  const text = readFileSync(file, "utf8");
  if (file.endsWith(".toml")) {
    return tomlTable(text, `mcp_servers.${name}`);
  }
  return JSON.parse(text).mcpServers?.[name] ?? null;
}

// ---- Running the installed program -------------------------------------------------------

function run(machine, file, args, options = {}) {
  return spawnSync(file, args, { cwd: machine.training, env: machine.env, encoding: "utf8", timeout: 600_000, ...options });
}

function npm(machine, args) {
  const cli = join(machine.npmFolder, "node_modules", "npm", "bin", "npm-cli.js");
  return run(machine, process.execPath, [cli, ...args]);
}

/** The installed `ath` launcher, from the global bin folder. */
function ath(machine, args) {
  if (windows) {
    const shim = join(machine.prefix, "ath.cmd");
    const comSpec = environmentValue(process.env, "ComSpec") ?? "cmd.exe";
    return run(machine, comSpec, ["/d", "/s", "/c", `""${shim}" ${args.join(" ")}"`], { windowsVerbatimArguments: true });
  }
  return run(machine, join(machine.prefix, "bin", "ath"), args);
}

function athJson(machine, args) {
  const result = ath(machine, args);
  expect(result.status === 0, `ath ${args.join(" ")} failed: ${describe(result)}`);
  return JSON.parse(result.stdout);
}

/** The native program inside the global install, which the apps must start. */
function nativeProgram(machine) {
  const modules = windows ? join(machine.prefix, "node_modules") : join(machine.prefix, "lib", "node_modules");
  return join(modules, manifest.name, "native", target.target, target.executable);
}

/** Start an app's entry as the app would, greet it, and read its answer. */
function greet(machine, entry, app) {
  const hello = {
    jsonrpc: "2.0",
    id: 1,
    method: "initialize",
    params: { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: app, version: "1.0.0" } },
  };
  const started = spawnSync(entry.command, entry.args, {
    cwd: machine.home,
    env: machine.env,
    encoding: "utf8",
    input: `${JSON.stringify(hello)}\n`,
    timeout: 60_000,
  });
  const first = (started.stdout ?? "").split("\n").find((line) => line.trim() !== "");
  expect(first !== undefined, `${app}'s entry answered nothing: ${describe(started)}`);
  const answer = JSON.parse(first);
  expect(answer.result?.serverInfo?.name === "ath", `${app}'s entry answered ${first}`);
  return answer.result.serverInfo.version;
}

// ---- The run -------------------------------------------------------------------------------

function runWith(version) {
  const machine = computer(version);
  const label = (name) => `npm ${version}: ${name}`;

  const fetched = step(label("install npm"), () => {
    const installed = run(machine, process.execPath, [
      currentNpm,
      "install",
      "--prefix",
      machine.npmFolder,
      "--no-audit",
      "--no-fund",
      "--loglevel=error",
      `npm@${version}`,
    ]);
    expect(installed.status === 0, describe(installed));
    const reported = npm(machine, ["--version"]);
    expect(reported.status === 0 && reported.stdout.trim() === version, `npm --version: ${describe(reported)}`);
    return reported.stdout.trim();
  });
  if (!fetched) return;

  const installed = step(label("npm install -g the tarball"), () => {
    const result = npm(machine, ["install", "-g", "--prefix", machine.prefix, tarball, "--loglevel=error"]);
    expect(result.status === 0, describe(result));
    expect(existsSync(nativeProgram(machine)), `${nativeProgram(machine)} is missing`);
    const reported = ath(machine, ["--version"]);
    expect(reported.status === 0 && reported.stdout.trim() === manifest.version, `ath --version: ${describe(reported)}`);
    return `${manifest.name}@${manifest.version} in ${machine.prefix}`;
  });
  if (!installed) return;

  const recordPath = join(machine.training, "athlete.ath.sqlite");
  step(label("ath init"), () => {
    const result = ath(machine, ["init", "--name", "Invented", "--no-skill", "--yes"]);
    expect(result.status === 0 && existsSync(recordPath), describe(result));
  });
  standInClaude(machine);
  seedApps(machine);
  const program = nativeProgram(machine);

  step(label("ath mcp install, every app"), () => {
    const report = athJson(machine, ["mcp", "install", ...APPS, "--access", "read-only", "--yes", "--json"]);
    const results = Object.fromEntries(report.apps.map((app) => [app.app, app.result]));
    for (const app of APPS) {
      expect(results[app] === "added", `${app}: ${results[app]}`);
    }
    expect(samePath(report.program, program), `it registered ${report.program}, not ${program}`);
    expect(samePath(report.record, recordPath), `the record is ${report.record}`);
    return `${APPS.length} apps added`;
  });

  step(label("each app's file"), () => {
    for (const app of APPS) {
      const entry = entryOf(machine, app);
      expect(entry !== null, `${app} has no entry named ath in ${appFile(machine, app)}`);
      expect(samePath(entry.command, program), `${app} starts ${entry.command}`);
      expect(JSON.stringify(entry.args) === JSON.stringify(["mcp", "serve", "--app", app]), `${app}: ${JSON.stringify(entry.args)}`);
      expect(entryOf(machine, app, "notes")?.command === "notes", `${app} lost its other entry`);
    }
    expect(entryOf(machine, "codex").tool_timeout_sec === 600, "Codex has no tool_timeout_sec = 600");
    expect(entryOf(machine, "cursor").type === "stdio", "Cursor's entry is not stdio");
    const copilot = entryOf(machine, "vscode");
    expect(copilot.type === "stdio" && JSON.stringify(copilot.tools) === '["*"]', `VS Code: ${JSON.stringify(copilot)}`);
    expect(readFileSync(appFile(machine, "codex"), "utf8").startsWith("# the athlete's own settings"), "Codex lost its comment");
    const calls = readFileSync(join(machine.home, "claude-calls.log"), "utf8").trim().split("\n").map((line) => JSON.parse(line));
    const added = calls.find((call) => call[1] === "add");
    expect(added !== undefined, `claude was called with ${JSON.stringify(calls)}`);
    expect(JSON.stringify(added.slice(0, 6)) === JSON.stringify(["mcp", "add", "-s", "user", "ath", "--"]), JSON.stringify(added));
  });

  step(label("the settings file"), () => {
    const settings = readJson(settingsFile(machine));
    for (const app of APPS) {
      const saved = settings.apps?.[app];
      expect(saved !== undefined, `${app} has no settings`);
      expect(samePath(saved.record, recordPath), `${app}'s record is ${saved.record}`);
      expect(saved.access?.level === "read-only", `${app}'s access is ${JSON.stringify(saved.access)}`);
    }
  });

  step(label("each entry starts the connector"), () => {
    for (const app of APPS) {
      const version = greet(machine, entryOf(machine, app), app);
      expect(version === manifest.version, `${app}'s connector is ${version}`);
    }
  });

  step(label("ath mcp status"), () => {
    const status = athJson(machine, ["mcp", "status", "--json"]);
    for (const app of APPS) {
      const seen = status.apps.find((item) => item.app === app);
      expect(seen !== undefined, `${app} is not listed`);
      expect(seen.ours === true && seen.program_found === true, `${app}: ${JSON.stringify(seen)}`);
      expect(seen.version === manifest.version, `${app} reports ${seen.version}`);
      expect(samePath(seen.entry.command, program), `${app} starts ${seen.entry.command}`);
      expect(samePath(seen.record, recordPath) && seen.access?.level === "read-only", `${app}: ${JSON.stringify(seen)}`);
    }
  });

  step(label("ath mcp access"), () => {
    const files = Object.fromEntries(APPS.map((app) => [app, readFileSync(appFile(machine, app), "utf8")]));
    athJson(machine, ["mcp", "access", "codex", "--access", "choose", "--share", "completed_workouts", "--changes", "--json"]);
    let settings = readJson(settingsFile(machine));
    const chosen = settings.apps.codex.access;
    expect(
      JSON.stringify(chosen) === JSON.stringify({ level: "choose", categories: ["completed_workouts"], changes: true }),
      `Codex: ${JSON.stringify(chosen)}`,
    );
    for (const app of APPS.filter((app) => app !== "codex")) {
      expect(settings.apps[app].access.level === "read-only", `${app} changed too`);
    }
    athJson(machine, ["mcp", "access", "--access", "full", "--json"]);
    settings = readJson(settingsFile(machine));
    for (const app of APPS) {
      expect(settings.apps[app].access.level === "full", `${app}: ${JSON.stringify(settings.apps[app].access)}`);
      expect(readFileSync(appFile(machine, app), "utf8") === files[app], `ath mcp access changed ${app}'s file`);
    }
  });

  step(label("ath mcp remove"), () => {
    const report = athJson(machine, ["mcp", "remove", "--yes", "--json"]);
    const results = Object.fromEntries(report.apps.map((app) => [app.app, app.result]));
    for (const app of APPS) {
      expect(results[app] === "removed", `${app}: ${results[app]}`);
      expect(entryOf(machine, app) === null, `${app} still has an entry named ath`);
      expect(entryOf(machine, app, "notes")?.command === "notes", `${app} lost its other entry`);
    }
    const settings = readJson(settingsFile(machine));
    expect(JSON.stringify(settings.apps) === "{}", `settings left: ${JSON.stringify(settings.apps)}`);
    const calls = readFileSync(join(machine.home, "claude-calls.log"), "utf8");
    expect(calls.includes('["mcp","remove","-s","user","ath"]'), `claude was called with ${calls}`);
    const status = athJson(machine, ["mcp", "status", "--json"]);
    expect(status.apps.every((app) => app.ours !== true), "status still shows an entry");
  });
}

try {
  for (const version of versions) {
    runWith(version);
  }
} finally {
  if (parsed.values.keep) {
    console.log(`kept ${work}`);
  } else {
    rmSync(work, { recursive: true, force: true });
  }
}

const failures = results.filter((result) => !result.ok);
if (failures.length > 0) {
  console.error(`mcp-install-smoke: ${failures.length} of ${results.length} steps failed: ${failures.map((item) => item.step).join(", ")}`);
  process.exitCode = 1;
} else {
  console.log(`mcp-install-smoke: all ${results.length} steps passed for ${manifest.name}@${manifest.version} on ${target.target} with npm ${versions.join(" and ")}`);
}
