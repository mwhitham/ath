// A workflow request names a task. Only the authenticated owner provides
// arguments, sees output or authorizes a call to the native program.
import { readFile, lstat, realpath, readdir } from "node:fs/promises";
import { createReadStream } from "node:fs";
import { createHash } from "node:crypto";
import { dirname, resolve } from "node:path";
import { bridge, check, digest, id, privateText } from "./common.mjs";

const inventory = bridge({ op: "inventory" });
const byName = async (name) => (await inventory).find((row) => row.command === name);
const external = new Set(["ath predict", "ath backtest"]);
const readOnly = new Set([
  "ath check",
  "ath stats",
  "ath series",
  "ath recordings",
  "ath calculate",
  "ath lookup",
  "ath records list",
  "ath records show",
  "ath share",
  "ath conflicts show",
  "ath connect list",
  "ath connect status",
  "ath sync status",
  "ath host status",
  "ath key",
  "ath skill",
]);
const physical = new Set([
  "ath import",
  "ath log",
  "ath link",
  "ath apply",
  "ath predict",
  "ath grade",
  "ath correct",
  "ath delete",
  "ath erase",
  "ath conflicts resolve",
  "ath pull",
]);
const hidden = new Set(["file", "yes", "base_url"]);
const providerSignIn = (name) => name.startsWith("ath connect ") && !readOnly.has(name);
function group(name) {
  if (/^(ath (connect|disconnect|sync|host|pull)\b)/.test(name)) return "Connections and sharing";
  if (/^(ath (predict|grade|backtest|share)\b)/.test(name)) return "Predictions and grades";
  if (/^(ath (log|link|correct|delete|erase|conflicts|import|export)\b)/.test(name))
    return "Changes and backups";
  if (/^(ath (records|series|recordings|calculate|apply|stats|lookup)\b)/.test(name))
    return "Records and calculations";
  return "Setup and maintenance";
}
export async function catalogue(name) {
  if (!name)
    return {
      workflows: (await inventory).map((row) => ({
        command: row.command,
        group: group(row.command),
        description: row.description,
      })),
    };
  const row = await byName(name);
  check(row);
  return {
    ...row,
    group: group(name),
    approval:
      "The owner enters values, reviews and confirms on this computer. Only status returns to the client.",
    result: "Private command output and files are available to the owner.",
    destinations: ["local", "hosted working copy"],
  };
}
function form(row) {
  const fields = [];
  for (const a of row.arguments) {
    if (a.name !== "file")
      fields.push({ ...a, key: "arg." + a.name, label: a.name, type: "text", repeatable: a.variadic });
  }
  for (const o of row.options) {
    if (!hidden.has(o.name))
      fields.push({
        ...o,
        key: "opt." + o.name,
        label: o.flag,
        type: o.value ? (o.parser === "PositiveInteger" ? "number" : "text") : "checkbox",
      });
  }
  const extra = (key, label, type = "text", description = "") =>
    fields.push({ key, label, type, description });
  const name = row.command;
  if (name === "ath key set" || providerSignIn(name))
    extra("secret", "Key or client secret", "password", "Used on this device only.");
  if (providerSignIn(name))
    extra(
      "reuse",
      "Reuse a login from another approved record",
      "text",
      "Optional. Enter the exact record label or computer for this computer’s saved login. This shares a login, but keeps schedules separate.",
    );
  if (name === "ath sync on")
    extra(
      "until",
      "Stop this schedule on",
      "date",
      "Every six hours until this date at midnight UTC. Stop earlier with the sync off form.",
    );
  if (name === "ath init")
    extra(
      "destination",
      "New database path",
      "text",
      "Choose a new file. Existing records cannot be replaced.",
    );
  if (name === "ath log" || name === "ath correct") extra("stdin", "Pasted input for -", "textarea");
  if (name === "ath disconnect")
    extra(
      "revokeLogin",
      "Revoke the login for every linked record",
      "checkbox",
      "Review all affected records and schedules before confirming. Leave unchecked to unlink just this record.",
    );
  if (name === "ath sync off")
    extra("allJobs", "Stop this provider on every record on this computer", "checkbox");
  extra("help", "Show command help only", "checkbox");
  return { command: name, description: row.description, fields };
}
function words(value, repeatable) {
  const values = repeatable ? value.split("\n").filter(Boolean) : [value];
  check(
    values.every((v) => typeof v === "string" && (v === "-" || !v.startsWith("-")) && !v.includes("\0")),
    "Enter a value without a leading option.",
  );
  return values;
}
function build(row, values, path) {
  const argv = row.command.split(" ").slice(1);
  if (values.help || !row.action) return [...argv, "--help"];
  const fields = form(row).fields;
  check(Object.keys(values).every((k) => fields.some((f) => f.key === k)));
  for (const field of fields) {
    const v = values[field.key];
    if (v == null || v === "" || v === false) {
      check(!field.required || (values.reuse && providerSignIn(row.command)), "Enter " + field.label + ".");
      continue;
    }
    if (field.type === "checkbox") {
      check(v === true);
      if (field.flag) argv.push(field.flag);
    } else {
      check(typeof v === "string");
      if (field.key.startsWith("arg.")) argv.push(...words(v, field.repeatable));
      if (field.flag) for (const word of words(v, field.repeatable)) argv.push(field.flag, word);
    }
  }
  if (row.options.some((o) => o.name === "file")) argv.push("--file", path);
  return argv;
}
async function stamp(path) {
  const file = await lstat(path, { bigint: true });
  check(file.isFile() && path === (await realpath(path)));
  return [file.dev, file.ino, file.birthtimeNs].join("/");
}
async function hostCopy(src) {
  check(src.copy, "Connect a working copy on this device first.");
  const state = JSON.parse(await readFile(src.copy + ".host.json", "utf8"));
  check(
    state.host_url === src.host && state.athlete_id === src.athlete && state.client_id === src.ownerClient,
  );
  return state;
}
async function snapshot(source, src, command) {
  check(src === source.selected);
  const path = src.path ?? src.copy;
  check(path, "This host needs an owner working copy.");
  const local = await bridge({ op: "identity", path });
  const file = await stamp(path);
  if (src.path) {
    check(file === src.file && local.id === src.database_id);
    return { path, file, ...local };
  }
  const state = await hostCopy(src);
  const remote = await source.host("", { owner: true });
  check(remote.role === "owner" && state.database_id === local.id);
  if (!command.startsWith("ath host "))
    check(
      state.received_revision === remote.database_revision &&
        state.local_revision === local.revision &&
        !state.held?.length,
      "Sync the selected working copy and resolve conflicts first.",
    );
  return { path, file, ...local, remote: remote.database_revision };
}
async function run(source, src, request, onPrompt) {
  check(src === source.selected);
  const input = { ...request, op: "workflow" };
  if (src.host) {
    if (
      ["ath host sync", "ath host status", "ath host resolve", "ath host disconnect"].includes(
        request.command,
      )
    ) {
      await hostCopy(src);
      input.host_token = privateText(src.ownerTokenFile).trim();
    }
    input.owner_token_file = src.ownerTokenFile;
  }
  return bridge(input, src.controller?.signal, onPrompt);
}
// An import can be a package directory. A directory timestamp alone
// doesn't change when the contents of one existing file are edited.
async function inputDigest(path) {
  const hash = createHash("sha256");
  async function visit(file) {
    const stat = await lstat(file);
    check(!stat.isSymbolicLink(), "Choose a file or folder without symbolic links.");
    hash.update(JSON.stringify([file, stat.size, stat.dev, stat.ino]));
    if (stat.isDirectory()) {
      for (const item of (await readdir(file)).sort()) await visit(resolve(file, item));
    } else {
      check(stat.isFile());
      for await (const chunk of createReadStream(file)) hash.update(chunk);
    }
  }
  await visit(path);
  return hash.digest("hex");
}
async function fileInputs(values, path) {
  const files = [];
  for (const key of ["arg.path", "opt.mapping", "opt.attachment", "opt.share"]) {
    if (!values[key]) continue;
    for (const name of values[key].split("\n").filter(Boolean)) {
      const file = await realpath(resolve(dirname(path), name));
      files.push({ file, digest: await inputDigest(file) });
    }
  }
  return files;
}
export async function workflow(source, r, action) {
  const command = r.args.command;
  const src = source.selected;
  const row = await byName(command);
  check(row && r.status === "pending");
  const current = async () => {
    const access = await source.authority();
    check(
      src === source.selected &&
        r.scope === digest([source.version, access]) &&
        r.expiry > Date.now() &&
        r.status === "pending",
      "The record or permission changed. Start again.",
    );
  };
  if (action.op === "preview") return { form: form(row), record: src.label, client: source.settings.client };
  if (action.op === "prepare") {
    delete r.approval;
    delete r.plan;
    const values = action.values ?? {};
    const snapshotBefore = await snapshot(source, src, command);
    const path = snapshotBefore.path;
    const argv = build(row, values, path);
    const help = argv.includes("--help");
    const plan = { path, command, argv };
    const files = await fileInputs(values, path);
    if (!help) {
      if (command === "ath predict" && !values["opt.as_of"]) argv.push("--as-of", new Date().toISOString());
      if (command === "ath connect withings" && !values.reuse) plan.paste_back = true;
      if (providerSignIn(command) && !values.reuse)
        check(values.secret && !/[\r\n]/.test(values.secret), "Enter a key or client secret.");
      if (command === "ath init") {
        check(values.destination && values.destination.endsWith(".ath.sqlite"));
        argv[argv.indexOf("--file") + 1] = resolve(dirname(path), values.destination);
        check(argv.at(-1) !== path);
      }
      if (values.secret) plan.stdin = values.secret + "\n";
      if (values.stdin) plan.stdin = values.stdin;
      if (values.until) {
        plan.until = Date.parse(values.until + "T00:00:00Z") / 1000;
        check(plan.until > Date.now() / 1000);
      }
      if (values.reuse) {
        const other = source.settings.sources.find((s) => s.label === values.reuse);
        check(values.reuse === "computer" || (other && other.label !== src.label));
        plan.reuse = values.reuse === "computer" ? "computer" : (other.path ?? other.copy);
        plan.account = await bridge({ op: "reuse", provider: command.split(" ").at(-1), reuse: plan.reuse });
      }
    }
    let preview = plan.account
      ? { user: plan.account.user, connected_at: plan.account.connected_at, source: values.reuse }
      : undefined;
    if (!help && command === "ath pull") {
      const response = await run(source, src, plan);
      check(response.status === 0 && response.results?.length, "Check the provider and pull dates.");
      plan.approved = response.results;
      preview = response.results.map((item) => item.report);
    } else if (!help && command === "ath disconnect" && values.revokeLogin) {
      plan.impact = await bridge({ op: "impact", path, provider: values["arg.provider"] });
      preview = { revoke_login_and_stop_schedules: plan.impact };
    } else if (!help && command === "ath sync off" && values.allJobs) {
      const jobs = await bridge({ op: "jobs", path, provider: values["arg.provider"] });
      check(jobs.length > 0);
      plan.jobs = jobs;
      preview = { stop_on_all_listed_records: jobs };
    } else if (!help && command === "ath sync on") {
      check(plan.until, "Choose when scheduled pulls should stop.");
      const status = await run(source, src, {
        path,
        command: "ath connect status",
        argv: ["connect", "status"],
      });
      const account = status.results.find((a) => a.provider === values["arg.provider"]);
      check(account, "Connect this provider first.");
      preview = {
        account,
        frequency: "Every six hours",
        data: "All data kinds this provider supplies",
        until: values.until,
        stop: "Open sync off for this destination.",
      };
      plan.connection = account.connection;
    } else if (!help && command === "ath backtest") {
      preview = await bridge({ op: "backtest_inputs", path });
    } else if (
      !help &&
      (command === "ath predict" ||
        command === "ath import" ||
        (command === "ath apply" && values["opt.save"]) ||
        row.options.some((o) => o.name === "dry_run"))
    ) {
      const response = await run(source, src, {
        ...plan,
        review_only: true,
        argv: [...argv.filter((s) => s !== "--json" && s !== "--dry-run"), "--json"],
      });
      check(response.status === 0, response.notes || "Check your entries.");
      preview = response.output;
    }
    if (
      !help &&
      !values["opt.json"] &&
      !values["opt.dry_run"] &&
      (command !== "ath apply" || values["opt.save"]) &&
      row.options.some((o) => o.name === "yes")
    )
      argv.push("--yes");
    await current();
    check(digest(snapshotBefore) === digest(await snapshot(source, src, command)));
    r.plan = { request: plan, snapshotBefore, files, values };
    r.approval = id();
    const safe = { ...values };
    delete safe.secret;
    return {
      confirmation: r.approval,
      review: {
        record: src.label,
        destination: path,
        revision: snapshotBefore.revision,
        command,
        inputs: safe,
        files,
        preview,
        external:
          !help && external.has(command) && !(command === "ath predict" && values["opt.json"])
            ? "The selected model provider will receive the evidence shown here."
            : undefined,
      },
    };
  }
  check(action.op === "confirm" && r.approval && r.approval === action.confirmation);
  delete r.approval;
  const { request, snapshotBefore, files, values } = r.plan;
  delete r.plan;
  check(
    digest(snapshotBefore) === digest(await snapshot(source, src, command)) &&
      digest(files) === digest(await fileInputs(values, request.path)),
    "The database or input file changed. Review it again.",
  );
  await current();
  r.status = "running";
  try {
    const receipt = await run(
      source,
      src,
      request,
      request.paste_back
        ? (send) => {
            r.sendCallback = send;
          }
        : undefined,
    );
    delete r.sendCallback;
    if (receipt.status === 0 && src.host && physical.has(command) && !request.argv.includes("--help")) {
      const after = await bridge({ op: "identity", path: request.path });
      if (after.revision !== snapshotBefore.revision) {
        const sync = await run(source, src, {
          command: "ath host sync",
          path: request.path,
          argv: ["host", "sync", "--file", request.path, "--json"],
        });
        check(sync.status === 0, "Check the working copy. The host did not confirm the change.");
        const report = JSON.parse(sync.output);
        check(!report.host_moved_on && !report.held?.length, "Resolve the held changes on this computer.");
      }
    }
    r.status = receipt.status === 0 ? "completed" : "failed";
    return { status: r.status, receipt };
  } catch (e) {
    delete r.sendCallback;
    r.status = "unknown";
    throw e;
  }
}
