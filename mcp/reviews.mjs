import { check, digest, id } from "./common.mjs";

import { commands } from "./commands.mjs";
import { stage } from "./uploads.mjs";
import { catalogue, workflow } from "./workflows.mjs";

const fresh = "The record or permission changed. Start a new review.";
const lifetime = 5 * 60_000;

function clear(r) {
  r.upload?.remove();
  delete r.upload;
  if (r.named) delete r.args.draft;
  for (const field of ["preview", "details", "before", "approval", "form", "plan"]) delete r[field];
}

// Only the trusted device can inspect or confirm a pending request.
export class Reviews {
  #requests = new Map();
  constructor(source) {
    this.source = source;
  }
  invalidate() {
    for (const r of this.#requests.values()) {
      r.expiry = 0;
      clear(r);
    }
    this.#requests.clear();
  }
  pending() {
    return [...this.#requests.values()]
      .filter((r) => r.status === "pending" && r.expiry > Date.now())
      .map((r) => ({
        request_id: r.args.request_id,
        command: r.args.command ?? r.name,
      }));
  }
  async sharedSummary(r, access) {
    const data = this.summary(r);
    if (r.status !== "completed" || !r.savedIds?.length) return data;
    // Re-read each saved record with the caller's *current* permissions.
    // A private note and hidden grade inputs must stay on the device.
    const records = [];
    for (const record_id of r.savedIds) {
      try {
        const row = await this.source.read("get", { record_id }, access);
        if (row?.record_id === record_id && row.current_revision === 1) records.push(row);
      } catch {
        // A missing or inaccessible record conveys no additional information.
      }
    }
    if (records.length) data.records = records;
    return data;
  }
  summary(r) {
    const data = { request_id: r.args.request_id, status: r.status };
    if (r.status === "pending") data.review_url = this.source.ownerUrl + "#" + r.args.request_id;
    if (r.named) {
      data.command = r.args.command;
      if (r.status === "pending")
        data.message =
          "Review " + r.args.command + " on the paired computer. Check request_status after review.";
      if (r.outcome) data.result = r.outcome;
    }
    if (!r.private) {
      if (r.status === "pending") data.preview = r.preview;
      if (r.status === "saved") data.revision = r.args.expected_revision + 1;
    }
    return data;
  }
  async checkRecord(r, access) {
    const row = await this.source.read("get", { record_id: r.args.record_id }, access);
    check(row.record_type === "workout_session");
    if (!r.private) {
      const permission = access.permissions.find((p) => p.category === "completed_workouts");
      check(permission?.operations.includes("change"));
    }
    return row;
  }
  async start(name, args, access, scope) {
    const existing = this.#requests.get(args.request_id);
    const signature = digest([scope, name, args]);
    if (existing || name === "request_status") {
      check(
        existing?.scope === scope && (name === "request_status" || existing.signature === signature),
        fresh,
      );
      if (!existing.workflow) await this.checkRecord(existing, access);
      if (existing.status === "pending" && Date.now() >= existing.expiry) {
        existing.status = "expired";
        clear(existing);
      }
      if (!existing.workflow && existing.status === "unknown" && existing.expiry > Date.now()) {
        check(scope === digest([this.source.version, access]), fresh);
        return this.save(existing, access, true);
      }
      return this.sharedSummary(existing, access);
    }
    check(this.#requests.size < 1000, "Reconnect the companion before making more requests.");
    const r = {
      name,
      args,
      scope,
      signature,
      private: name === "rename_workout",
      status: "pending",
      expiry: Date.now() + lifetime,
    };
    if (name === "start_workflow" || commands.has(name)) {
      await catalogue(args.command);
      check(scope === digest([this.source.version, access]) && !this.#requests.has(args.request_id), fresh);
      r.named = commands.has(name);
      if (r.named && args.files.length) {
        this.stageFiles(r, args.files);
        delete args.files;
      }
      r.private = true;
      r.workflow = true;
    } else {
      const row = await this.checkRecord(r, access);
      check(
        row.current_revision === args.expected_revision && scope === digest([this.source.version, access]),
        fresh,
      );
      check(access.epoch != null, "This host needs support for access versions before it can accept edits.");
      if (!r.private)
        r.preview = Object.entries(args.changes).map(([field, to]) => ({
          field,
          from: row.data[field] ?? null,
          to,
        }));
    }
    this.#requests.set(args.request_id, r);
    const timer = setTimeout(() => {
      if (r.status === "pending") {
        r.status = "expired";
        clear(r);
      }
    }, lifetime);
    timer.unref();
    return this.summary(r);
  }
  stageFiles(r, files) {
    const used = Array.from(this.#requests.values()).reduce(
      (n, request) => n + (request.upload?.total ?? 0),
      0,
    );
    check(used < 50 * 1024 * 1024, "Finish the open uploads first.");
    const upload = stage(files, r.args.command);
    r.upload?.remove();
    r.upload = upload;
  }
  async owner(action) {
    const { op, request_id, name, confirmation } = action;
    if (op === "pending") {
      await this.source.authority();
      return this.pending();
    }
    const r = this.#requests.get(request_id);
    const source = this.source;
    const access = await source.authority();
    const assertCurrent = () =>
      check(r?.scope === digest([source.version, access]) && r.expiry > Date.now(), fresh);
    assertCurrent();
    if (op === "paste_back") {
      check(
        r.status === "running" &&
          r.sendCallback &&
          typeof action.address === "string" &&
          /^https:\/\//.test(action.address) &&
          action.address.length < 8192 &&
          !/[\r\n]/.test(action.address),
      );
      r.sendCallback(action.address);
      delete r.sendCallback;
      return { status: "submitted" };
    }
    if (r.status === "saved") return this.summary(r);
    check(r.status === "pending", fresh);
    if (op === "cancel") {
      r.status = "cancelled";
      clear(r);
      return this.summary(r);
    }
    if (r.workflow) {
      if (action.files) {
        check(
          op === "prepare" &&
            r.named &&
            r.args.pick_files &&
            Array.isArray(action.files) &&
            action.files.length,
        );
        this.stageFiles(r, action.files);
      }
      try {
        return await workflow(source, r, action);
      } finally {
        if (r.status !== "pending" && r.status !== "running") clear(r);
      }
    }
    const { record_id, expected_revision } = r.args;
    const current = await this.checkRecord(r, access);
    assertCurrent();
    check(r.status === "pending" && current.current_revision === expected_revision, fresh);
    if (op === "preview") {
      if (r.private && name === undefined) return { needsName: true, record_id, expected_revision };
      if (r.private) {
        check(typeof name === "string" && name.trim().length && name.length <= 200);
        const original = source.selected.path
          ? await source.local("owner_name", { record_id, expected_revision }, access)
          : (await source.host("/records/" + record_id, { owner: true })).record;
        assertCurrent();
        check(
          r.status === "pending" && (original.revision ?? original.current_revision) === expected_revision,
          fresh,
        );
        r.details = { name };
        r.before = original.data;
        r.preview = [{ field: "name", from: original.data?.name ?? original.name ?? null, to: name }];
      } else r.details = r.args.changes;
      r.approval = id();
      return {
        confirmation: r.approval,
        preview: r.preview,
        record_id,
        expected_revision,
        record: source.selected.label,
      };
    }
    check(op === "confirm" && r.approval && r.approval === confirmation);
    delete r.approval;
    return this.save(r, access, false);
  }
  async save(r, access, receiptOnly) {
    const source = this.source;
    const { subject, client } = source.settings;
    const { request_id, record_id, expected_revision } = r.args;
    const key = digest([subject, client, r.scope, request_id]);
    const fields = r.details;
    r.status = "saving";
    try {
      const write = source.selected.path
        ? await source.local(
            "commit",
            {
              actor: subject,
              client,
              record_id,
              expected_revision,
              request_id: key,
              private: r.private,
              fields,
              fingerprint: digest([r.signature, fields]),
              receipt_only: receiptOnly,
            },
            access,
          )
        : await source.host((r.private ? "/records/" : "/shared/records/") + record_id + "/corrections", {
            method: "POST",
            owner: r.private,
            key,
            epoch: access.epoch,
            receiptOnly,
            data: { expected_revision, data: r.private ? { ...r.before, ...fields } : fields },
          });
      check(write.records.some((x) => x.record_id === record_id && x.revision === expected_revision + 1));
      r.status = "saved";
      clear(r);
      check(r.scope === digest([source.version, await source.authority()]), fresh);
      return this.summary(r);
    } catch (err) {
      if (r.status !== "saved") r.status = "unknown";
      throw err;
    }
  }
}
