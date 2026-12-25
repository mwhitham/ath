import { check, digest, id } from "./common.mjs";

import { catalogue, workflow } from "./workflows.mjs";

const fresh = "The record or permission changed. Start a new review.";
const lifetime = 5 * 60_000;

function clear(r) {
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
  summary(r) {
    const data = { request_id: r.args.request_id, status: r.status };
    if (r.status === "pending") data.review_url = this.source.ownerUrl + "#" + r.args.request_id;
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
      return this.summary(existing);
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
    if (name === "start_workflow") {
      await catalogue(args.command);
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
      clear(r);
      if (r.status === "pending") r.status = "expired";
    }, lifetime);
    timer.unref();
    return this.summary(r);
  }
  async owner(action) {
    const { op, request_id, name, confirmation } = action;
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
    if (r.workflow) return workflow(source, r, action);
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
