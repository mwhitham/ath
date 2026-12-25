// Only the authenticated owner screen can inspect or change sharing.
// Role decisions, including guardian control, remain with the host.
import { check, digest, id } from "./common.mjs";

export async function sharing(source, action) {
  const src = source.selected;
  check(src?.host);
  const version = source.version;
  const control = (path) => source.host(path, { owner: true });
  if (action.op === "sharing") {
    const apps = await control("/apps");
    const grants = await control("/grants");
    const services = await control("/service-grants");
    check(source.version === version);
    return { apps, grants, services };
  }
  const access = await source.authority();
  const scope = digest([version, access]);
  check(version === source.version && access.epoch != null);
  if (action.op === "review_access") {
    const { target, kind, permissions, providers } = action;
    check(
      typeof target === "string" && /^[a-zA-Z0-9_.-]{1,160}$/.test(target) && ![".", ".."].includes(target),
    );
    const change = { target, kind };
    if (!["disconnect", "revoke"].includes(kind)) {
      check(Array.isArray(permissions));
      change.access = permissions;
    }
    if (kind === "service") {
      check(Array.isArray(providers) && providers.every((p) => typeof p === "string"));
      change.providers = providers;
    }
    check(["app", "disconnect", "grant", "revoke", "service"].includes(kind));
    const confirmation = id();
    src.shareReview = { confirmation, change, scope, expires: Date.now() + 300000 };
    return { confirmation, record: src.label, change };
  }
  const reviewed = src.shareReview;
  check(
    action.op === "save_access" &&
      reviewed &&
      reviewed.scope === scope &&
      action.confirmation === reviewed.confirmation &&
      reviewed.expires > Date.now(),
  );
  delete src.shareReview;
  const { target, kind, access: permissions, providers } = reviewed.change;
  const options = { owner: true, key: id(), epoch: access.epoch };
  if (kind === "service")
    return source.host("/service-grants", {
      ...options,
      method: "POST",
      data: { client_id: target, access: permissions, providers },
    });
  const app = kind === "app" || kind === "disconnect";
  const path = (app ? "/apps/" : "/grants/") + encodeURIComponent(target);
  if (kind === "disconnect" || kind === "revoke") return source.host(path, { ...options, method: "DELETE" });
  return source.host(path + "/access", { ...options, method: "PUT", data: { access: permissions } });
}
