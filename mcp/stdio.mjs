import { fileURLToPath } from "node:url";

// The installer keeps the demo beside this runtime. Never take a database
// path or a replacement executable from the agent.
process.env.ATH_BRIDGE_EXECUTABLE = fileURLToPath(new URL("ath-bridge", import.meta.url));
const demo = fileURLToPath(new URL("../demo/athlete.ath.sqlite", import.meta.url));
// Loading the tool catalogue starts the bridge, so set its path first.
const { startLocal } = await import("./local.mjs");
const server = await startLocal(process.argv[2], demo);
process.stdin.once("end", () => void server.close());
