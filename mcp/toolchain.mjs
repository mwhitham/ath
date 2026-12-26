import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

// SHA-256 values published beside each rustup-init at static.rust-lang.org.
// Keep these pinned. A download must match before it can run.
const installers = {
  "darwin-arm64": [
    "aarch64-apple-darwin",
    "20ef5516c31b1ac2290084199ba77dbbcaa1406c45c1d978ca68558ef5964ef5",
  ],
  "darwin-x64": ["x86_64-apple-darwin", "9c331076f62b4d0edeae63d9d1c9442d5fe39b37b05025ec8d41c5ed35486496"],
  "linux-arm64": [
    "aarch64-unknown-linux-gnu",
    "e3853c5a252fca15252d07cb23a1bdd9377a8c6f3efa01531109281ae47f841c",
  ],
  "linux-x64": [
    "x86_64-unknown-linux-gnu",
    "20a06e644b0d9bd2fbdbfd52d42540bdde820ea7df86e92e533c073da0cdd43c",
  ],
};

export function toolchain(folder) {
  const available = (program) =>
    spawnSync(program, ["--version"], { cwd: folder, stdio: "ignore" }).status === 0;
  if (!available("cc"))
    throw new Error("Install the command line build tools for your system and try again.");
  const cargo = join(homedir(), ".cargo/bin/cargo");
  if (existsSync(cargo)) return { cargo };
  if (available("cargo")) return { cargo: "cargo" };
  const target = installers[process.platform + "-" + process.arch];
  if (!target) throw new Error("Install Rust with rustup and try again.");
  const [platform, checksum] = target;
  const env = { CARGO_HOME: join(folder, "cargo"), RUSTUP_HOME: join(folder, "rustup") };
  const local = join(env.CARGO_HOME, "bin/cargo");
  if (existsSync(local)) return { cargo: local, env };
  console.error("Downloading Rust for the connector. Your shell settings will stay the same.");
  const stage = mkdtempSync(join(folder, ".rust-"));
  try {
    const file = join(stage, "rustup-init");
    const url = "https://static.rust-lang.org/rustup/archive/1.28.2/" + platform + "/rustup-init";
    const download = spawnSync(
      "curl",
      ["-q", "--fail", "--silent", "--show-error", "--max-time", "120", "--output", file, url],
      { cwd: stage, stdio: "inherit" },
    );
    if (download.status !== 0 || createHash("sha256").update(readFileSync(file)).digest("hex") !== checksum)
      throw new Error("Could not download and verify the Rust installer. Check your connection and curl.");
    chmodSync(file, 0o700);
    const install = spawnSync(
      file,
      ["-y", "--no-modify-path", "--profile", "minimal", "--default-toolchain", "none"],
      { cwd: stage, env: { ...process.env, ...env }, stdio: ["ignore", "ignore", "inherit"] },
    );
    if (install.status !== 0) throw new Error("Could not set up Rust in the connector folder.");
    return { cargo: local, env };
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}
