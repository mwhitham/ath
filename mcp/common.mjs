import { createHash, randomBytes, timingSafeEqual } from "node:crypto";
import { readFileSync, lstatSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { spawn } from "node:child_process";

export const id = () => randomBytes(24).toString("base64url");
export const digest = (value) =>
  createHash("sha256")
    .update(
      JSON.stringify(value, (_, v) =>
        v && typeof v === "object" && !Array.isArray(v)
          ? Object.fromEntries(
              Object.keys(v)
                .sort()
                .map((k) => [k, v[k]]),
            )
          : v,
      ),
    )
    .digest("hex");

export function equal(a, b) {
  return (
    typeof a === "string" &&
    typeof b === "string" &&
    a.length >= 32 &&
    timingSafeEqual(Buffer.from(digest(a)), Buffer.from(digest(b)))
  );
}
export function check(ok, message = "Access denied") {
  if (!ok) throw new Refusal(message);
}
export class Refusal extends Error {}
export function endpoint(text) {
  const url = new URL(text);
  check(
    !url.username &&
      !url.password &&
      !url.hash &&
      !url.search &&
      (url.protocol === "https:" ||
        (url.protocol === "http:" && ["127.0.0.1", "[::1]"].includes(url.hostname))),
  );
  return url.href.replace(/\/$/, "");
}
export function send(res, code, data) {
  res.writeHead(code, { "Content-Type": "application/json", "Cache-Control": "no-store" });
  res.end(JSON.stringify(data));
}
export async function body(req, limit = 1024 * 1024) {
  check(req.headers["content-type"]?.split(";")[0] === "application/json");
  let n = 0;
  const chunks = [];
  for await (const chunk of req) {
    n += chunk.length;
    check(n <= limit);
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString("utf8"));
}
// These short files hold pairing credentials or a single host token.
export function privateText(path) {
  const info = lstatSync(path);
  check(
    info.isFile() && (process.platform === "win32" || (info.mode & 0o077) === 0),
    "Use a private file that only your account can read.",
  );
  return readFileSync(path, "utf8");
}
export function config() {
  return JSON.parse(privateText(process.argv[2]));
}
export const binary = (name) =>
  fileURLToPath(
    new URL("../target/debug/" + name + (process.platform === "win32" ? ".exe" : ""), import.meta.url),
  );

// All calls are local. Do not include a child's output in an error sent to a tool.
export function bridge(input, signal, onPrompt) {
  return new Promise((resolve, reject) => {
    const proc = spawn(process.env.ATH_BRIDGE_EXECUTABLE || binary("ath-bridge"), [], {
      stdio: ["pipe", "pipe", "ignore"],
      signal,
      timeout: input.op === "workflow" ? 360000 : 30000,
    });
    let out = "";
    proc.stdout.setEncoding("utf8").on("data", (s) => {
      out += s;
      if (out.length > 16_777_216) proc.kill();
    });
    proc.on("error", reject);
    proc.stdin.on("error", reject);
    proc.on("close", (code) => {
      if (code !== 0) return reject(new Refusal("The record or operation is unavailable."));
      try {
        resolve(JSON.parse(out));
      } catch {
        reject(new Refusal("No result"));
      }
    });
    const line = JSON.stringify(input) + "\n";
    if (onPrompt) {
      proc.stdin.write(line);
      onPrompt((value) => proc.stdin.end(value + "\n"));
    } else proc.stdin.end(line);
  });
}
