// The public relay does not install the native program or have a record.
// Carry the same inventory there. The installer and tests check for drift.
import { writeFile } from "node:fs/promises";
import { bridge } from "./common.mjs";
const commands = await bridge({ op: "inventory" });
await writeFile(
  new URL("commands.json", import.meta.url),
  "[\n" + commands.map((row) => "  " + JSON.stringify(row)).join(",\n") + "\n]\n",
);
