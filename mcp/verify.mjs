// Check the installed files using the same transport an agent will use.
// Discovery must never open a browser, read a record or grant access.
import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { bridge } from "./common.mjs";
import commands from "./commands.json" with { type: "json" };
import { tools } from "./tools.mjs";

process.env.ATH_BRIDGE_EXECUTABLE = fileURLToPath(new URL("ath-bridge", import.meta.url));
assert.deepEqual(await bridge({ op: "inventory" }), commands);
const client = new Client({ name: "ath-install-check", version: "1" });
try {
  await client.connect(
    new StdioClientTransport({
      command: process.execPath,
      args: [fileURLToPath(new URL("stdio.mjs", import.meta.url)), process.argv[2]],
    }),
  );
  const result = await client.listTools();
  assert.deepEqual(
    result.tools.map((tool) => tool.name),
    tools.map((tool) => tool.name),
  );
  console.log(result.tools.length);
} finally {
  await client.close();
}
