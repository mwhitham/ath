// Keep names, bytes and temporary paths on the companion. Only authenticated
// review pages can turn an upload into a native command input.
import { mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { check } from "./common.mjs";

const maxSize = 25 * 1024 * 1024;
export function stage(files, command) {
  check(files.length <= 8 && (command !== "ath import" || files.length === 1));
  const folder = mkdtempSync(join(realpathSync(tmpdir()), "ath-inbox-"));
  const paths = [];
  const remove = () => rmSync(folder, { recursive: true, force: true });
  let total = 0;
  try {
    for (const { name, data_base64 } of files) {
      check(
        typeof name === "string" && /^[a-zA-Z0-9][a-zA-Z0-9_. -]{0,149}$/.test(name) && !name.endsWith("."),
      );
      check(typeof data_base64 === "string" && data_base64.length > 0 && data_base64.length <= 34952536);
      const bytes = Buffer.from(data_base64, "base64");
      total += bytes.length;
      check(
        total <= maxSize && bytes.toString("base64") === data_base64,
        "Send valid files up to 25 MiB in total.",
      );
      const path = join(folder, name);
      writeFileSync(path, bytes, { flag: "wx", mode: 0o600 });
      paths.push(path);
    }
    return { paths, remove, total };
  } catch (error) {
    remove();
    throw error;
  }
}
