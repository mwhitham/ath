// Streaming HTTP server. A pairing can receive a call only while actively polling.
// There is no durable request queue, file access or owner session here.
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { pathToFileURL } from "node:url";
import { createRemoteJWKSet, jwtVerify } from "jose";
import { Server } from "@modelcontextprotocol/sdk/server/index.js";
import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";
import {
  ListToolsRequestSchema,
  CallToolRequestSchema,
  ListResourcesRequestSchema,
  ReadResourceRequestSchema,
} from "@modelcontextprotocol/sdk/types.js";
import { body, check, config, endpoint, equal, id, send } from "./common.mjs";
import { tools, validate, result, views } from "./tools.mjs";

class Channel {
  replies = new Map();
  constructor({ subject, client }) {
    this.subject = subject;
    this.client = client;
  }
  poll(res) {
    if (this.waiter) send(this.waiter, 200, null);
    this.waiter = res;
    const timer = setTimeout(() => {
      if (this.waiter === res) {
        this.waiter = null;
        send(res, 200, null);
      }
    }, 18000);
    res.once("close", () => {
      clearTimeout(timer);
      if (this.waiter === res) this.waiter = null;
    });
  }
  async call(name, args) {
    validate(name, args);
    const waiter = this.waiter;
    check(waiter && !waiter.destroyed);
    this.waiter = null;
    const ticket = id();
    const answer = new Promise((resolve, reject) => {
      const timeout = setTimeout(() => {
        this.replies.delete(ticket);
        reject(new Error());
      }, 25000);
      this.replies.set(ticket, (value) => {
        clearTimeout(timeout);
        resolve(value);
      });
    });
    send(waiter, 200, { ticket, name, args, subject: this.subject, client: this.client });
    return answer;
  }
  reply({ ticket, answer }) {
    const pending = this.replies.get(ticket);
    check(pending);
    this.replies.delete(ticket);
    pending(answer);
  }
}

async function handle(req, res, channel) {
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
  server.setRequestHandler(ListToolsRequestSchema, async () => ({ tools }));
  server.setRequestHandler(CallToolRequestSchema, async ({ params }) => {
    try {
      const response = await channel.call(params.name, params.arguments ?? {});
      if (response?.ok) return result(response.data);
      return {
        isError: true,
        content: [{ type: "text", text: response?.error || "The operation is unavailable." }],
      };
    } catch {
      return {
        isError: true,
        content: [{ type: "text", text: "The source is unavailable or the request was refused." }],
      };
    }
  });
  const transport = new StreamableHTTPServerTransport({
    sessionIdGenerator: undefined,
    enableJsonResponse: true,
  });
  res.once("close", () => void server.close());
  await server.connect(transport);
  await transport.handleRequest(req, res, await body(req));
}

export function relay(settings) {
  const issuer = settings.issuer;
  endpoint(issuer);
  const jwks = createRemoteJWKSet(new URL(endpoint(settings.jwks)));
  const channels = settings.pairs.map((p) => ({ ...p, channel: new Channel(p) }));
  for (const pair of channels) {
    check(pair.subject && pair.client && pair.secret?.length >= 32);
    check(
      !channels.some(
        (other) =>
          pair !== other &&
          (equal(pair.secret, other.secret) ||
            (pair.subject === other.subject && pair.client === other.client)),
      ),
    );
  }
  return createServer(async (req, res) => {
    try {
      const address = endpoint(settings.url);
      const resource = address + "/mcp";
      const path = req.url;
      res.setHeader("Cache-Control", "no-store");
      if (
        req.headers.origin &&
        req.headers.origin !== new URL(address).origin &&
        !settings.origins?.includes(req.headers.origin)
      )
        return send(res, 403, {});
      if (
        req.method === "GET" &&
        ["/.well-known/oauth-protected-resource/mcp", "/.well-known/oauth-protected-resource"].includes(path)
      ) {
        return send(res, 200, {
          resource,
          authorization_servers: [issuer],
          bearer_methods_supported: ["header"],
        });
      }
      if (req.method !== "POST") return send(res, 405, {});
      const token = /^Bearer ([^ ]+)$/.exec(req.headers.authorization || "")?.[1];
      if (path === "/poll" || path === "/reply") {
        const pair = channels.find((p) => equal(p.secret, token));
        check(pair);
        if (path === "/poll") return pair.channel.poll(res);
        const message = await body(req, 16_777_216);
        pair.channel.reply(message);
        // Accept the next task before the client receives this answer.
        return pair.channel.poll(res);
      }
      if (path !== "/mcp") return send(res, 404, {});
      let pair;
      try {
        const { payload } = await jwtVerify(token, jwks, {
          issuer,
          audience: resource,
          requiredClaims: ["sub", "exp"],
          algorithms: ["RS256", "ES256", "EdDSA"],
        });
        check(!payload.azp || !payload.client_id || payload.azp === payload.client_id);
        pair = channels.find(
          (p) => p.subject === payload.sub && p.client === (payload.azp || payload.client_id),
        );
      } catch {
        res.setHeader(
          "WWW-Authenticate",
          'Bearer resource_metadata="' + address + '/.well-known/oauth-protected-resource/mcp"',
        );
        return send(res, 401, {});
      }
      if (!pair) return send(res, 403, {});
      await handle(req, res, pair.channel);
    } catch {
      if (!res.headersSent) send(res, 400, { error: "Request refused" });
      else res.end();
    }
  });
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const settings = config();
  relay(settings).listen(settings.port, "127.0.0.1");
}
