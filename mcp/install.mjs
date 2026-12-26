#!/usr/bin/env node
// Install from a source checkout for development and pre-release testing.
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { runInstall } from "./installer.mjs";
import { toolchain } from "./toolchain.mjs";

const here = dirname(fileURLToPath(import.meta.url));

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
  const result = spawnSync(cargo, args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
    stdio: ["ignore", "pipe", "inherit"],
    env: {
      ...process.env,
      ...env,
      CARGO_PROFILE_DEV_DEBUG: "0",
      CARGO_INCREMENTAL: "0",
      CARGO_PROFILE_DEV_STRIP: "none",
    },
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error("Could not build the connector. Check the Rust build output above.");
  const artifact = result.stdout
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line))
    .find((entry) => entry.target?.name === "ath-bridge" && entry.executable);
  if (!artifact) throw new Error("Cargo did not return the connector program.");
  return artifact.executable;
}

runInstall(build, join(here, "../examples/demo-athlete"));
