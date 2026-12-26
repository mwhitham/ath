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
      allowed: [...el("permissions").querySelectorAll("input:checked")].map((node) => node.value),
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
async function review(name) {
  const request_id = location.hash.slice(1);
  if (!request_id) return;
  const data = await owner("preview", { request_id, name });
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
function task(section, { form, record, client }, request_id) {
  section.replaceChildren(
    text("h2", form.command),
    text("p", client + " · " + record),
    text("p", form.description),
  );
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
    if (field.type === "checkbox") label.prepend(input);
    else label.append(input);
    if (field.description) label.append(text("small", field.description));
    section.append(label);
    fields.push([field.key, input]);
  }
  section.append(
    button("Review", async () => {
      const values = Object.fromEntries(
        fields
          .map(([key, input]) => [key, input.type === "checkbox" ? input.checked : input.value])
          .filter(([, v]) => v),
      );
      const { confirmation, review } = await owner("prepare", { request_id, values });
      section.replaceChildren(
        text("h2", "Review " + form.command),
        text("p", record + " · " + client),
        text("p", "Destination · " + review.destination),
      );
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
              text(
                "p",
                "Finish signing in to Withings in your browser. Paste the address you landed on here.",
              ),
              address,
              button("Finish sign-in", async () => {
                await owner("paste_back", { request_id, address: address.value });
                address.value = "";
              }),
            );
          }
          const data = await result;
          section.replaceChildren(
            text("h2", "Request " + data.status),
            text("pre", data.receipt.output || JSON.stringify(data.receipt.results, null, 2) || ""),
            text("p", data.receipt.notes ?? ""),
          );
        }),
        cancel(section, request_id),
      );
    }),
    cancel(section, request_id),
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
      label.textContent = labels[permission.category];
      label.prepend(allowed);
      if (permission.category === "completed_workouts") {
        el("changes").checked = !!data.allowed && permission.operations.includes("change");
        allowed.onchange = () => {
          el("changes").disabled = !allowed.checked;
          if (!allowed.checked) el("changes").checked = false;
        };
        allowed.onchange();
      }
      container.append(label);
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
