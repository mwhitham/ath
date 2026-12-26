import { readFile } from "node:fs/promises";
import { Server } from "@modelcontextprotocol/sdk/server/index.js";
import {
  ListToolsRequestSchema,
  CallToolRequestSchema,
  ListResourcesRequestSchema,
  ReadResourceRequestSchema,
} from "@modelcontextprotocol/sdk/types.js";
import { check, Refusal } from "./common.mjs";
import { tools, result, views } from "./tools.mjs";

export function createMcpServer(channel) {
  const server = new Server(
    { name: "athletic-standard", version: "0.1.0" },
    { capabilities: { tools: {}, resources: {} } },
  );
  server.setRequestHandler(ListResourcesRequestSchema, async () => ({ resources: views }));
  server.setRequestHandler(ReadResourceRequestSchema, async ({ params }) => {
    const view = views.find((entry) => params.uri === entry.uri);
    check(view);
    return {
      contents: [
        {
          ...view,
          text: await readFile(new URL("view.html", import.meta.url), "utf8"),
          _meta: { ui: { csp: { connectDomains: [], resourceDomains: [] } } },
        },
      ],
    };
  });
  server.setRequestHandler(ListToolsRequestSchema, async () => ({ tools: channel.tools ?? tools }));
  server.setRequestHandler(CallToolRequestSchema, async ({ params }) => {
    try {
      const response = await channel.call(params.name, params.arguments ?? {});
      if (response?.ok) return result(response.data);
      return {
        isError: true,
        content: [{ type: "text", text: response?.error || "The operation is unavailable." }],
      };
    } catch (error) {
      return {
        isError: true,
        content: [
          {
            type: "text",
            text:
              error instanceof Refusal
                ? error.message
                : "The source is unavailable or the request was refused.",
          },
        ],
      };
    }
  });
  return server;
}
