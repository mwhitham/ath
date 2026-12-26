const el = (id) => document.getElementById(id);
let key;
let desktop = false;
async function owner(op, values = {}) {
  const response = await fetch("/owner", {
    method: "POST",
    headers: { "Content-Type": "application/json", authorization: "Bearer " + key },
    body: JSON.stringify({ op, ...values }),
  });
  const data = await response.json();
  if (!response.ok) throw new Error(data.error);
  return data;
}
function on(node, action) {
  node.onclick = async (e) => {
    e.preventDefault();
    node.disabled = true;
    try {
      await action();
    } catch (error) {
      el("message").textContent = error.message;
    } finally {
      node.disabled = false;
    }
  };
}
async function show(data) {
  el("unlock").hidden = true;
  el("picker").hidden = false;
  desktop = data.desktop === true;
  el("client").textContent = data.client;
  el("path").value = data.path ?? "";
  el("revoke").hidden = !data.selected;
  el("requests").hidden = !data.selected;
  el("message").textContent = data.selected ? "Connected to " + data.selected : "No record is shared.";
  el("sources").replaceChildren(...data.sources.map((s, i) => new Option(s, i, false, s === data.selected)));
  el("review").hidden = true;
  el("sharing").hidden = !data.hosted;
  await permissions();
}
on(el("unlock").querySelector("button"), async () => {
  key = el("unlock").querySelector("input").value;
  await show(await owner("settings"));
  el("unlock").reset();
  await review();
});
on(el("select"), async () =>
  show(
    await owner("select", {
      index: Number(el("sources").value),
      ...(desktop && { path: el("path").value, changes: el("changes").checked }),
      shareProviders: el("providers").checked,
      allowed: [...el("permissions").querySelectorAll("input:checked")].map((node) => node.value),
      details: [...el("permissions").querySelectorAll("select")]
        .filter((node) => node.value === "detail")
        .map((node) => node.name),
      confirmRestricted: [...el("permissions").querySelectorAll("input:checked")]
        .filter((node) => node.dataset.restricted)
        .map((node) => node.value),
    }),
  ),
);
on(el("revoke"), async () => {
  history.replaceState(null, "", location.pathname);
  await show(await owner("revoke"));
});
on(el("browse"), async () => {
  const { path } = await owner("browse");
  el("path").value = path;
});

function button(label, action) {
  const node = document.createElement("button");
  node.textContent = label;
  on(node, action);
  return node;
}
on(el("requests"), async () => {
  const pending = await owner("pending");
  const section = el("review");
  section.hidden = false;
  section.replaceChildren(text("h2", pending.length ? "Waiting for review" : "No pending requests"));
  for (const { command, request_id } of pending) {
    section.append(
      button(command + " · " + request_id, async () => {
        history.replaceState(null, "", location.pathname + "#" + request_id);
        await review();
      }),
    );
  }
  section.scrollIntoView();
});
async function review(name) {
  const request_id = location.hash.slice(1);
  if (!request_id) return;
  const data = await owner("preview", { request_id, name });
  if (location.hash.slice(1) !== request_id) return;
  const section = el("review");
  section.hidden = false;
  if (data.form) return task(section, data, request_id);
  const title = document.createElement("h2");
  title.textContent = data.needsName ? "Rename workout" : "Review changes";
  section.replaceChildren(title);
  const context = document.createElement("p");
  context.textContent =
    (data.record ? data.record + " · " : "") + data.record_id + " · revision " + data.expected_revision;
  section.append(context);
  if (data.needsName) {
    const field = document.createElement("input");
    field.placeholder = "New workout name";
    field.maxLength = 200;
    section.append(
      field,
      button("Preview", () => review(field.value)),
    );
  } else if (data.confirmation) {
    for (const change of data.preview) {
      const line = document.createElement("pre");
      line.textContent = change.field + "\n" + (change.from ?? "Unset") + " → " + change.to;
      section.append(line);
    }
    section.append(
      button("Confirm change", async () => {
        const response = await owner("confirm", { request_id, confirmation: data.confirmation });
        section.textContent = "Request " + response.status + ".";
      }),
    );
  } else {
    section.textContent = data.status;
    return;
  }
  section.append(cancel(section, request_id));
}
window.addEventListener("hashchange", () => {
  if (location.hash.startsWith("#unlock=")) return unlockDesktop();
  if (key) review().catch((error) => (el("message").textContent = error.message));
});

function text(tag, content) {
  const node = document.createElement(tag);
  node.textContent = content;
  return node;
}
function logPreview(section, preview, values, repeat) {
  const summary = text("div", "");
  summary.className = "log-summary";
  for (const { record_type: type, data } of preview.records) {
    if (type === "attachment") {
      summary.append(
        text("p", "Attached · " + data.file_name + " (" + data.byte_count.toLocaleString() + " bytes)"),
      );
    } else if (type === "workout_session") {
      summary.append(
        text("h3", data.name || data.activity_type?.replace(/^./, (c) => c.toUpperCase()) || "Workout"),
      );
      const start = new Date(data.start_at);
      const end = new Date(data.end_at);
      const time = { hour: "numeric", minute: "2-digit" };
      const same = start.toDateString() === end.toDateString();
      summary.append(
        text(
          "p",
          start.toLocaleDateString(undefined, { dateStyle: "medium" }) +
            " · " +
            start.toLocaleTimeString(undefined, time) +
            " – " +
            (same ? "" : end.toLocaleDateString() + " ") +
            end.toLocaleTimeString(undefined, time),
        ),
      );
      if (data.description) summary.append(text("p", data.description));
      if (data.text_result) summary.append(text("p", data.text_result));
      for (const s of data.sets ?? [])
        summary.append(
          text(
            "p",
            (s.movement || "Set") +
              " · " +
              s.reps +
              " × " +
              s.weight +
              " " +
              s.weight_unit +
              (s.load_basis === "per_implement" ? " each" : ""),
          ),
        );
    } else if (type === "benchmark_result") {
      summary.append(text("h3", values["arg.entry"] ?? preview.interpretation));
      summary.append(text("p", data.input_score_text ?? JSON.stringify(data.score)));
    } else if (type === "athlete_report" && data.note) {
      if (!data.note.startsWith("Attachment for ")) summary.append(text("p", data.note));
    } else summary.append(text("p", type.replaceAll("_", " ")));
  }
  section.append(summary);
  if (preview.questions?.length) {
    const answers = [];
    for (const question of preview.questions) {
      const field = document.createElement(question.choices.length ? "select" : "input");
      if (question.choices.length) {
        field.add(new Option("Leave blank", ""));
        for (const value of question.choices) field.add(new Option(value, value));
      } else field.type = "date";
      const label = text("label", question.question);
      label.append(field);
      section.append(label);
      answers.push([question.id, field]);
    }
    section.append(
      button("Update preview", async () => {
        const supplied = answers
          .filter(([, input]) => input.value)
          .map(([id, input]) => id + "=" + input.value);
        if (supplied.length)
          await repeat({
            ...values,
            "opt.answer": [values["opt.answer"], ...supplied].filter(Boolean).join("\n"),
          });
      }),
    );
  }
  const details = text("details", "");
  details.append(text("summary", "Full preview"), text("pre", JSON.stringify(preview, null, 2)));
  details.open = !preview.records.every((r) =>
    ["attachment", "workout_session", "benchmark_result", "athlete_report"].includes(r.record_type),
  );
  section.append(details);
}
function task(section, { form, record, client }, request_id) {
  section.replaceChildren(
    text("h2", form.title ?? form.command),
    text("p", client + " · " + record),
    text("p", form.description),
  );
  let picker, providerConsent;
  if (form.uploads?.length) section.append(text("p", "Files from chat · " + form.uploads.join(", ")));
  if (form.pick_files) {
    picker = document.createElement("input");
    picker.type = "file";
    picker.multiple = true;
    picker.accept = "image/png,image/jpeg,image/webp,application/pdf";
    const label = text("label", "Choose the original photos or documents");
    label.append(picker);
    section.append(label);
  }
  if (form.share_providers) {
    providerConsent = document.createElement("input");
    providerConsent.type = "checkbox";
    const label = text("label", "Send provider names and schedules to this chat once");
    label.prepend(providerConsent);
    section.append(label);
  }
  const fields = [];
  for (const field of form.fields) {
    const label = text("label", field.label);
    const input = document.createElement(
      field.repeatable || field.type === "textarea" ? "textarea" : "input",
    );
    input.name = field.key;
    input.autocomplete = "off";
    if (input.tagName === "INPUT") input.type = field.type;
    if (field.type === "number") input.min = "1";
    if (field.default != null) input.placeholder = "Default · " + field.default;
    if (field.repeatable) input.placeholder = "One value per line";
    const value = form.values?.[field.key];
    if (value !== undefined) {
      if (field.type === "checkbox") input.checked = value === true;
      else input.value = value;
    }
    if (field.type === "checkbox") label.prepend(input);
    else label.append(input);
    if (field.description) label.append(text("small", field.description));
    section.append(label);
    fields.push([field.key, input]);
  }
  const prepare = button("Review", async () => {
    const values = Object.fromEntries(
      fields
        .map(([key, input]) => [key, input.type === "checkbox" ? input.checked : input.value])
        .filter(([, v]) => v),
    );
    const files = picker?.files.length ? await readFiles([...picker.files]) : undefined;
    const { confirmation, review } = await owner("prepare", {
      request_id,
      values,
      replace: true,
      files,
      shareProviders: providerConsent?.checked,
    });
    if (location.hash.slice(1) !== request_id) return;
    section.replaceChildren(
      text("h2", form.title ?? "Review " + form.command),
      text("p", record + " · " + client),
      ...(!form.title ? [text("p", "Destination · " + review.destination)] : []),
    );
    if (review.shareProviders)
      section.append(text("strong", "This sends the provider names and schedules to your chat."));
    if (review.external) section.append(text("strong", review.external));
    if (review.preview != null) {
      let preview = review.preview;
      if (typeof preview === "string") {
        try {
          preview = JSON.parse(preview);
        } catch {
          /* Some commands return plain text. */
        }
      }
      if (form.title && preview?.records) {
        logPreview(section, preview, values, (next) =>
          task(
            section,
            { form: { ...form, values: next, editing: false, pick_files: false }, record, client },
            request_id,
          ),
        );
      } else
        section.append(
          text(
            "h3",
            form.command === "ath import" || form.command === "ath pull" ? "Import preview" : "Preview",
          ),
          text("pre", typeof preview === "string" ? preview : JSON.stringify(preview, null, 2)),
        );
    }
    const details = text("details", "");
    details.append(
      text("summary", "Inputs and files"),
      ...(form.title ? [text("p", "Destination · " + review.destination)] : []),
      text(
        "pre",
        JSON.stringify({ revision: review.revision, inputs: review.inputs, files: review.files }, null, 2),
      ),
    );
    details.open = review.preview == null;
    section.append(details);
    section.append(
      button("Confirm", async () => {
        const result = owner("confirm", { request_id, confirmation });
        if (form.command === "ath connect withings" && !values.reuse && !values.help) {
          const address = document.createElement("input");
          address.type = "password";
          section.replaceChildren(
            text("p", "Finish signing in to Withings in your browser. Paste the address you landed on here."),
            address,
            button("Finish sign-in", async () => {
              await owner("paste_back", { request_id, address: address.value });
              address.value = "";
            }),
          );
        }
        const data = await result;
        if (location.hash.slice(1) !== request_id) return;
        if (form.title && data.status === "completed" && !values.help) {
          section.replaceChildren(
            text("h2", data.receipt.saved ? "Saved to " + record : "Preview only. Nothing saved."),
          );
          return;
        }
        section.replaceChildren(
          text("h2", "Request " + data.status),
          text("pre", data.receipt.output || JSON.stringify(data.receipt.results, null, 2) || ""),
          text("p", data.receipt.notes ?? ""),
        );
      }),
      button("Edit", () =>
        task(section, { form: { ...form, values, editing: true }, record, client }, request_id),
      ),
      cancel(section, request_id),
    );
  });
  section.append(prepare, cancel(section, request_id));
  if (form.ready && !picker && !form.editing) {
    form.editing = true;
    prepare.click();
  }
}
async function readFiles(files) {
  if (files.length > 8 || files.reduce((n, f) => n + f.size, 0) > 25 * 1024 * 1024)
    throw new Error("Choose up to eight files, 25 MiB in total.");
  return Promise.all(
    files.map(
      (file) =>
        new Promise((resolve, reject) => {
          const reader = new FileReader();
          reader.onerror = () => reject(new Error("Could not read that file."));
          reader.onload = () => resolve({ name: file.name, data_base64: reader.result.split(",")[1] });
          reader.readAsDataURL(file);
        }),
    ),
  );
}
function cancel(section, request_id) {
  const node = button("Cancel", async () => {
    await owner("cancel", { request_id });
    section.textContent = "Cancelled.";
  });
  node.className = "quiet";
  return node;
}

async function permissions() {
  const container = el("permissions");
  el("select").disabled = true;
  container.replaceChildren();
  const index = Number(el("sources").value);
  el("personal").hidden = !desktop || index !== 1;
  el("corrections").hidden = !desktop;
  el("changes").checked = false;
  el("providers").checked = false;
  const data = await owner("permissions", { index });
  if (index !== Number(el("sources").value)) return;
  el("select").disabled = false;
  container.append(
    text(
      "small",
      data.local ? "Choose which categories to share." : "The host controls this app’s permissions.",
    ),
  );
  const labels = {
    completed_workouts: "Workout summaries",
    daily_heart: "Daily heart readings",
    workout_streams: "Workout recordings",
  };
  const more = text("details", "");
  more.append(text("summary", "Other training and health data"));
  const restricted = text("details", "");
  restricted.append(text("summary", "Sensitive data"));
  for (const permission of data.permissions) {
    const label = text("label", permission.category.replaceAll("_", " ") + " · " + permission.detail);
    const allowed = document.createElement("input");
    allowed.type = "checkbox";
    allowed.checked = data.allowed
      ? data.allowed.includes(permission.category)
      : !desktop || permission.category === "completed_workouts";
    allowed.disabled = !data.local;
    allowed.value = permission.category;
    if (desktop) {
      const info = data.categories?.find((c) => c.category === permission.category);
      label.textContent =
        labels[permission.category] ??
        permission.category.replaceAll("_", " ").replace(/^./, (c) => c.toUpperCase());
      if (!labels[permission.category] && info) label.append(text("small", info.covers));
      if (info?.summary && info.detail === "detail") {
        const select = document.createElement("select");
        select.name = permission.category;
        select.add(new Option("Summary", "summary"));
        select.add(new Option("All readings", "detail"));
        select.value = permission.detail;
        label.append(select);
      }
      if (info?.restricted) {
        allowed.dataset.restricted = "yes";
        label.append(text("small", info.reveals));
        allowed.onchange = () => {
          if (
            allowed.checked &&
            !window.confirm("Share " + permission.category.replaceAll("_", " ") + "? " + info.reveals)
          )
            allowed.checked = false;
        };
      }
      label.prepend(allowed);
      if (permission.category === "completed_workouts") {
        el("changes").checked = !!data.allowed && permission.operations.includes("change");
        allowed.onchange = () => {
          el("changes").disabled = !allowed.checked;
          if (!allowed.checked) el("changes").checked = false;
        };
        allowed.onchange();
      }
      (labels[permission.category] ? container : info?.restricted ? restricted : more).append(label);
      continue;
    }
    label.prepend(allowed);
    label.append(
      text(
        "small",
        [
          permission.operations.join(", "),
          permission.window_start && "From " + permission.window_start,
          permission.window_end && "Through " + permission.window_end,
          (permission.ends_at || data.ends_at) && "Expires " + (permission.ends_at || data.ends_at),
        ]
          .filter(Boolean)
          .join(" · "),
      ),
    );
    container.append(label);
  }
  if (desktop) container.append(more, restricted);
}
el("sources").onchange = () => permissions().catch((error) => (el("message").textContent = error.message));
on(el("sharing"), async () => {
  const current = await owner("sharing");
  const section = el("review");
  section.hidden = false;
  const select = document.createElement("select");
  for (const [kind, label] of [
    ["app", "Change app access"],
    ["disconnect", "Disconnect an app"],
    ["grant", "Change a grant"],
    ["revoke", "Revoke a grant"],
    ["service", "Add a service"],
  ])
    select.add(new Option(label, kind));
  const target = document.createElement("input");
  target.placeholder = "App, grant or service ID";
  const access = document.createElement("textarea");
  access.placeholder = "Permissions as a JSON list";
  const providers = document.createElement("input");
  providers.placeholder = "Providers separated by commas";
  const restricted = document.createElement("input");
  restricted.placeholder = "Restricted categories, separated by commas";
  const single = document.createElement("input");
  single.type = "checkbox";
  const singleLabel = text("label", "This service serves this athlete only");
  singleLabel.prepend(single);
  select.onchange = () => {
    singleLabel.hidden = select.value !== "service";
    restricted.hidden = select.value !== "app";
    access.hidden = ["disconnect", "revoke"].includes(select.value);
    providers.hidden = select.value !== "service";
  };
  select.onchange();
  section.replaceChildren(
    text("h2", "Sharing"),
    text("pre", JSON.stringify(current, null, 2)),
    select,
    target,
    access,
    providers,
    singleLabel,
    restricted,
    button("Review access", async () => {
      const change = await owner("review_access", {
        target: target.value,
        kind: select.value,
        permissions: access.hidden ? undefined : JSON.parse(access.value),
        providers: providers.value
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        single_athlete: single.checked,
        confirm_restricted: restricted.value
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
      });
      section.replaceChildren(
        text("h2", change.record),
        text("pre", JSON.stringify(change.change, null, 2)),
        button("Confirm access change", async () => {
          await owner("save_access", { confirmation: change.confirmation });
          section.textContent = "Access changed.";
        }),
        button("Cancel", async () => {
          await owner("cancel_access", { confirmation: change.confirmation });
          section.hidden = true;
        }),
      );
    }),
  );
});

// Never put the owner key in a link, browser storage or the agent's reply.
if (location.hash.startsWith("#unlock=")) await unlockDesktop();
else if (location.pathname === "/local") {
  el("unlock").hidden = true;
  el("message").textContent = "Ask your agent to reopen record access in your browser.";
}

async function unlockDesktop() {
  const params = new URLSearchParams(location.hash.slice(1));
  const request = params.get("request");
  history.replaceState(null, "", location.pathname + (request ? "#" + encodeURIComponent(request) : ""));
  el("unlock").hidden = true;
  try {
    const response = await fetch("/unlock", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ticket: params.get("unlock") }),
    });
    if (!response.ok) throw new Error("This link expired. Ask your agent to reopen record access.");
    key = (await response.json()).key;
    await show(await owner("settings"));
    await review();
    if (request) el("review").scrollIntoView();
  } catch (error) {
    el("message").textContent = error.message;
  }
}
