import { lstat, realpath, readFile } from "node:fs/promises";
import { decodeJwt } from "jose";
import { bridge, check, digest, endpoint, id, privateText } from "./common.mjs";
import { dispatch } from "./dispatch.mjs";
import { commands } from "./commands.mjs";
import { catalogue } from "./workflows.mjs";
import { sharing } from "./sharing.mjs";
import { Reviews } from "./reviews.mjs";
import { validate } from "./tools.mjs";

async function identity(file) {
  const stat = await lstat(file, { bigint: true });
  check(stat.isFile() && (await realpath(file)) === file);
  return [stat.dev, stat.ino, stat.birthtimeNs].join("/");
}

export async function host(src, path, { owner = false, method = "GET", data, key, epoch, receiptOnly } = {}) {
  const token = privateText(owner ? src.ownerTokenFile : src.tokenFile).trim();
  // The host verifies the signature and audience. Pin the intended app and subject
  // as well so replacing a token file cannot substitute a different grant.
  const claims = decodeJwt(token);
  check(
    claims.sub === src.subject && (claims.azp ?? claims.client_id) === (owner ? src.ownerClient : src.client),
  );
  const response = await fetch(
    endpoint(src.host) + "/v1/athletes/" + encodeURIComponent(src.athlete) + path,
    {
      method,
      redirect: "error",
      signal: AbortSignal.any([src.controller.signal, AbortSignal.timeout(12000)]),
      headers: {
        authorization: "Bearer " + token,
        "content-type": "application/json",
        ...(receiptOnly ? { "ath-receipt-only": "true" } : {}),
        ...(key ? { "idempotency-key": key } : {}),
        ...(epoch != null ? { "ath-access-version": String(epoch) } : {}),
      },
      body: data && JSON.stringify(data),
    },
  );
  check(
    response.ok,
    response.status === 409
      ? "The record changed. Request a new preview."
      : "The record or operation is unavailable.",
  );
  const value = await response.json();
  if (path === "/access") value.epoch = response.headers.get("ath-access-version");
  return value;
}

export class Source {
  #pages = new Map();
  constructor(settings) {
    this.settings = settings;
    this.reviews = new Reviews(this);
  }
  async permissions(index) {
    const src = this.settings.sources[index];
    check(src);
    if (src.path || src.personal) {
      const grant = src.accessFile ? JSON.parse(await readFile(src.accessFile, "utf8")) : src.access;
      return {
        local: true,
        categories: this.settings.categories,
        permissions: grant.permissions,
        ends_at: grant.ends_at,
        allowed: this.selected?.label === src.label ? this.selected.allowed : undefined,
      };
    }
    const grant = await host({ ...src, controller: new AbortController() }, "/access");
    check(grant.role === "app" && !grant.full);
    return { local: false, permissions: grant.permissions, ends_at: grant.ends_at };
  }
  async select(index, allowed, shareProviders = false) {
    this.revoke();
    const version = this.version;
    const src = this.settings.sources[index];
    check(src);
    if (src.path) {
      const file = await identity(src.path);
      const meta = await bridge({ op: "identity", path: src.path });
      check(file === (await identity(src.path)) && version === this.version);
      if (allowed !== undefined) check(Array.isArray(allowed) && allowed.every((c) => typeof c === "string"));
      this.selected = {
        ...src,
        allowed,
        controller: new AbortController(),
        file,
        database_id: meta.id,
        migrationOnly: meta.epoch == null,
      };
    } else {
      check(
        src.client === this.settings.client &&
          src.subject === this.settings.subject &&
          src.client !== src.ownerClient,
      );
      this.selected = { ...src, controller: new AbortController() };
    }
    try {
      this.selected.shareProviders = shareProviders === true;
      await this.authority();
    } catch (err) {
      if (version === this.version) this.revoke();
      throw err;
    }
  }
  revoke() {
    this.selected?.controller?.abort();
    this.reviews.invalidate();
    this.selected = null;
    this.version = id();
    this.#pages.clear();
  }
  async authority() {
    const src = this.selected;
    check(src, "Select and approve a record in Athletic Standard.");
    if (src.path) {
      check((await identity(src.path)) === src.file, "The selected file changed. Pair it again.");
      const access = src.accessFile ? JSON.parse(await readFile(src.accessFile, "utf8")) : src.access;
      const generation = src.accessFile
        ? (await lstat(src.accessFile, { bigint: true })).ctimeNs.toString()
        : null;
      check(access?.recipient_kind === "app" && !access.full && !access.author_id);
      check(!access.ends_at || Date.parse(access.ends_at) > Date.now());
      const meta = await bridge({ op: "identity", path: src.path, file: src.file });
      check(src === this.selected && meta.id === src.database_id);
      if (src.migrationOnly) return { permissions: [], migrationOnly: true, generation };
      check(meta.epoch != null, "The file needs a migration. Approve it again.");
      const permissions = access.permissions.filter((p) => !src.allowed || src.allowed.includes(p.category));
      return { ...access, permissions, generation, epoch: meta.epoch };
    }
    const access = await host(src, "/access");
    check(src === this.selected && access.role === "app" && !access.full);
    return access;
  }
  async read(op, args, access) {
    const src = this.selected;
    if (src.path) return this.local(op, args, access);
    if (op === "get") return (await host(src, "/shared/records/" + args.record_id)).record;
    return host(src, "/shared/records?" + new URLSearchParams(args));
  }
  async local(op, args, { epoch, generation, ...access }) {
    const { path, file, database_id } = this.selected;
    return bridge({ op, access, epoch, path, file, database_id, ...args }, this.selected.controller.signal);
  }
  async host(path, options) {
    return host(this.selected, path, options);
  }
  async owner(action) {
    if (["sharing", "review_access", "save_access", "cancel_access"].includes(action.op))
      return sharing(this, action);
    return this.reviews.owner(action);
  }
  async call(name, args) {
    validate(name, args);
    const access = await this.authority();
    const scope = digest([this.version, access]);
    const answer = await this.execute(name, args, access, scope);
    check(scope === digest([this.version, await this.authority()]));
    return answer;
  }
  async query(query, access) {
    if (this.selected.path) return this.local("query", { query }, access);
    return (await this.host("/shared/query", { method: "POST", data: { query } })).result;
  }
  async execute(name, args, access, scope) {
    if (access.migrationOnly)
      check(
        name === "request_status" ||
          name === "list_workflows" ||
          name === "describe_workflow" ||
          name === "ath_migrate" ||
          (name === "start_workflow" && args.command === "ath migrate"),
        "Ask the owner to run ath migrate and approve the record again.",
      );
    if (commands.has(name)) return dispatch(this, name, args, access, scope);
    if (name === "get_access") return { permissions: access.permissions, ends_at: access.ends_at ?? null };
    if (name === "calculate" || name === "get_record_counts")
      return this.query({ type: name === "calculate" ? "calculate" : "counts", ...args }, access);
    if (name === "get_record_history") {
      if (this.selected.path) return this.local("history", args, access);
      return this.host("/shared/records/" + args.record_id);
    }
    if (name === "get_recording") {
      if (this.selected.path) return this.local("recording", args, access);
      return this.host("/shared/recordings/" + args.record_id);
    }
    if (name === "list_workflows" || name === "describe_workflow") return catalogue(args.command);
    if (args.request_id) return this.reviews.start(name, args, access, scope);
    if (name === "get_record") return this.read("get", args, access);
    const workout = name === "list_workout_summaries";
    const series = name === "list_measurements";
    check(workout || series || name === "list_records");
    const { after, ...inputs } = args;
    const query = series
      ? { type: "measurements", ...inputs, limit: args.limit ?? 20 }
      : { record_type: workout ? "workout_session" : args.record_type, limit: args.limit ?? 20 };
    const binding = digest([scope, name, query]);
    if (after !== undefined) {
      const page = this.#pages.get(after);
      check(page?.binding === binding && page.until > Date.now(), "This page expired. Start again.");
      query.after = page.next;
    }
    const page = series ? await this.query(query, access) : await this.read("list", query, access);
    const next = page.next ? id() : null;
    if (next) {
      if (this.#pages.size >= 512) this.#pages.delete(this.#pages.keys().next().value);
      this.#pages.set(next, { binding, next: page.next, until: Date.now() + 300000 });
    }
    if (series) return { measurements: page.measurements, next };
    if (!workout) return { records: page.records, next };
    return {
      workouts: page.records.map(({ record_id, current_revision: revision, data }) => ({
        record_id,
        revision,
        start_at: data.start_at,
        end_at: data.end_at,
        activity_type: data.activity_type,
      })),
      next,
    };
  }
}
