#!/usr/bin/env node
// This entry point also runs from npx. Only use built-in modules until the
// locked dependencies have been installed in the private runtime.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readlinkSync,
  realpathSync,
  renameSync,
  rmSync,
  symlinkSync,
} from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { toolchain } from "./toolchain.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const name = "athletic-standard";
const usage = "Run the installer with codex or claude to choose your agent.";
const runtimeFiles = [
  "commands.json",
  "commands.mjs",
  "dispatch.mjs",
  "uploads.mjs",
  "common.mjs",
  "companion.mjs",
  "local.mjs",
  "owner.css",
  "owner.html",
  "owner.js",
  "package.json",
  "package-lock.json",
  "reviews.mjs",
  "server.mjs",
  "sharing.mjs",
  "source.mjs",
  "stdio.mjs",
  "tools.mjs",
  "view.html",
  "workflows.mjs",
  "verify.mjs",
];

function requireStep(value, message) {
  if (!value) throw new Error(message);
}

export function chooseClient(args, env, installed) {
  if (args.length === 1 && ["codex", "claude"].includes(args[0])) return args[0];
  requireStep(!args.length, usage);
  const codex = !!(env.CODEX_THREAD_ID || env.CODEX_SESSION_ID);
  const claude = env.CLAUDECODE === "1";
  if (codex !== claude) return codex ? "codex" : "claude";
  const choices = ["codex", "claude"].filter(installed);
  requireStep(choices.length === 1, usage);
  return choices[0];
}

function privateFolder(parent, name) {
  const path = join(parent, name);
  mkdirSync(path, { recursive: true, mode: 0o700 });
  const stat = lstatSync(path);
  requireStep(
    stat.isDirectory() && stat.uid === process.getuid() && !(stat.mode & 0o077),
    "The connector needs a private folder owned by your account at " + path,
  );
  return path;
}

function command(cmd, args, cwd, options = {}) {
  return spawnSync(cmd, args, {
    cwd,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
    stdio: ["ignore", "pipe", "pipe"],
    ...options,
  });
}

function build(folder) {
  const root = dirname(here);
  const { cargo, env } = toolchain(folder);
  const args = [
    "build",
    "--locked",
    "-p",
    "athleticstandard",
    "--bin",
    "ath-bridge",
    "--message-format=json-render-diagnostics",
  ];
  const result = command(cargo, args, root, {
    stdio: ["ignore", "pipe", "inherit"],
    env: {
      ...process.env,
      ...env,
      CARGO_PROFILE_DEV_DEBUG: "0",
      CARGO_INCREMENTAL: "0",
      CARGO_PROFILE_DEV_STRIP: "none",
    },
  });
  requireStep(result.error?.code !== "ENOENT", "Install Rust with rustup and run the same command again.");
  requireStep(result.status === 0, "Could not build the connector. Check the Rust build output above.");
  const artifact = result.stdout
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line))
    .find((entry) => entry.target?.name === "ath-bridge" && entry.executable);
  requireStep(artifact, "Cargo did not return the connector program.");
  return artifact.executable;
}

function prepareDemo(folder) {
  const demo = join(folder, "demo");
  if (existsSync(demo)) return;
  const stage = mkdtempSync(join(folder, ".demo-"));
  try {
    mkdirSync(join(stage, "attachments"));
    const example = join(here, "../examples/demo-athlete");
    for (const file of ["athlete.ath.sqlite", "attachments/01890f3e-e7d3-7cc0-88c8-00000000000e.png"]) {
      copyFileSync(join(example, file), join(stage, file));
      chmodSync(join(stage, file), 0o600);
    }
    renameSync(stage, demo);
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}

function prepareRuntime(folder, binary) {
  const files = [...runtimeFiles.map((file) => join(here, file)), binary];
  const hash = createHash("sha256");
  for (const file of files) hash.update(basename(file)).update(readFileSync(file));
  const version = join(folder, "runtime-" + hash.digest("hex").slice(0, 24));
  if (!existsSync(version)) {
    const stage = mkdtempSync(join(folder, ".build-"));
    try {
      for (const file of files) copyFileSync(file, join(stage, basename(file)));
      chmodSync(join(stage, "ath-bridge"), 0o700);
      const result = command(
        "npm",
        ["ci", "--ignore-scripts", "--omit=dev", "--no-fund", "--no-audit"],
        stage,
        { stdio: ["ignore", "ignore", "inherit"] },
      );
      requireStep(result.status === 0, "Could not install the connector dependencies with npm.");
      renameSync(stage, version);
    } finally {
      rmSync(stage, { recursive: true, force: true });
    }
  }
  return version;
}

export function registration(client, script, inspect) {
  const args = [script, client];
  const info = inspect(client, ["mcp", "get", name, ...(client === "codex" ? ["--json"] : [])]);
  if (info.status === 0) {
    const text = info.stdout;
    let same;
    if (client === "codex") {
      const { transport, enabled } = JSON.parse(text);
      same =
        enabled &&
        transport?.type === "stdio" &&
        transport.command === process.execPath &&
        JSON.stringify(transport.args) === JSON.stringify(args);
    } else {
      const lines = text.split("\n").map((line) => line.trim());
      same =
        lines.some((s) => s.startsWith("Scope: User config")) &&
        lines.includes("Command: " + process.execPath) &&
        lines.includes("Args: " + args.join(" "));
    }
    requireStep(
      same,
      "This agent already has a different or disabled athletic-standard connection. Its settings were left alone.",
    );
    return null;
  }
  requireStep(
    info.status === 1 && /No MCP server named/.test(info.stdout + info.stderr),
    "Could not check the existing MCP settings. Check that " + client + " is installed and try again.",
  );
  return [
    "mcp",
    "add",
    ...(client === "claude" ? ["--transport", "stdio", "--scope", "user"] : []),
    name,
    "--",
    process.execPath,
    ...args,
  ];
}

function install() {
  requireStep(
    ["darwin", "linux"].includes(process.platform),
    "Use a Mac or Linux desktop for this installer.",
  );
  const [major, minor] = process.versions.node.split(".").map(Number);
  requireStep(major > 22 || (major === 22 && minor >= 15), "Use Node.js 22.15 or later.");
  process.umask(0o077);
  const home = realpathSync(homedir());
  const client = chooseClient(
    process.argv.slice(2),
    process.env,
    (c) => command(c, ["--version"], home).status === 0,
  );
  const base = privateFolder(privateFolder(home, ".athleticstandard"), "mcp");
  const folder = privateFolder(base, client);
  const current = join(folder, "current");
  const previous = lstatSync(current, { throwIfNoEntry: false });
  requireStep(
    !previous || (previous.isSymbolicLink() && /^runtime-[0-9a-f]{24}$/.test(readlinkSync(current))),
    "The connector folder already contains an unrelated file named current. It was left alone.",
  );
  const inspect = (cmd, args) => command(cmd, args, folder, { timeout: 30000 });
  const add = registration(client, join(current, "stdio.mjs"), inspect);
  const version = prepareRuntime(folder, build(base));
  prepareDemo(folder);
  const verify = command(process.execPath, ["verify.mjs", client], version, { timeout: 30000 });
  requireStep(
    verify.status === 0,
    "The connector did not pass its startup check. Agent settings were left alone.",
  );
  // Switch only after the new runtime answers. Keep older versions for
  // active sessions and any schedules that still use their native program.
  const link = join(folder, ".current-" + process.pid);
  symlinkSync(basename(version), link);
  renameSync(link, current);
  if (add)
    requireStep(inspect(client, add).status === 0, "Could not register the connector with " + client + ".");
  requireStep(
    registration(client, join(current, "stdio.mjs"), inspect) === null,
    "The agent did not save the connection.",
  );
  console.log(
    "Installed Athletic Standard for " +
      (client === "codex" ? "Codex" : "Claude Code") +
      ". Verified " +
      verify.stdout.trim() +
      " tools.",
  );
  console.log("Start a new chat and ask which workouts you can see. Choose a record in your browser.");
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  try {
    install();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
