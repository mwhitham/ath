// Direct reads use the shared APIs on both kinds of source. Never run a
// private query and try to redact the answer after it has been calculated.
import { check, id } from "./common.mjs";
import { commands, suggestions } from "./commands.mjs";
import { publicInfo } from "./workflows.mjs";

const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const instant = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/;
const clean = (obj) => Object.fromEntries(Object.entries(obj).filter(([, v]) => v !== undefined));

export async function dispatch(source, name, args, access, scope) {
  const { command } = commands.get(name);
  const shared = (tool, values) => source.call(tool, clean(values));
  if (!args.private_review) {
    switch (name) {
      case "ath":
        if (!args.update) return publicInfo(source, command);
        break;
      case "ath_connect_list":
        return publicInfo(source, command);
      case "ath_sync_status":
      case "ath_connect_status":
        if (source.selected.shareProviders) return publicInfo(source, command);
        break;
      case "ath_stats":
        return shared("get_record_counts", {});
      case "ath_records_list":
        if (args.type && !args.include_deleted && (args.limit ?? 20) <= 100)
          return shared("list_records", { record_type: args.type, limit: args.limit, after: args.after });
        break;
      case "ath_records_show":
        if (!args.links && !args.revision)
          return shared(args.history ? "get_record_history" : "get_record", { record_id: args.record_id });
        break;
      case "ath_lookup":
        if (uuid.test(args.reference)) return shared("get_record", { record_id: args.reference });
        break;
      case "ath_recordings":
        if (
          uuid.test(args.recording) &&
          !args.quantity &&
          !args.from &&
          !args.to &&
          !args.timezone &&
          !args.revision &&
          !args.limit
        )
          return shared("get_recording", { record_id: args.recording });
        break;
      case "ath_series":
        if (
          args.raw &&
          !args.timezone &&
          (args.limit ?? 20) <= 100 &&
          [args.from, args.to].every((v) => !v || instant.test(v))
        )
          return shared("list_measurements", {
            quantity: args.quantity,
            source_id: args.source,
            from: args.from,
            to: args.to,
            limit: args.limit,
            after: args.after,
          });
        if (!args.raw && !args.after && !args.limit && args.timezone)
          return shared("calculate", {
            operation: "summary",
            quantity: args.quantity,
            source_id: args.source,
            time_zone: args.timezone,
            group: "day",
            from: args.from,
            to: args.to,
          });
        break;
      case "ath_calculate":
        return shared("calculate", {
          operation: args.operation,
          quantity: args.quantity,
          record_kind: args.record_kind,
          period_type: args.period_type,
          source_id: args.source,
          compare_source_id: args.compare_source,
          other_quantity: args.other_quantity,
          workout_session_id: args.session,
          from: args.from,
          to: args.to,
          time_zone: args.timezone,
          group: args.group,
        });
      case "ath_correct":
        if (args.changes) {
          check(
            !args.attachments && !args.json && !args.dry_run,
            "Use changes alone to preview a workout correction.",
          );
          return shared("correct_workout", {
            request_id: args.request_id,
            record_id: args.record_id,
            expected_revision: args.revision,
            changes: args.changes,
          });
        }
    }
  }
  check(!args.after, "Use the original shared query and page size with after.");
  check(!(name === "ath" && args.update && args.version), "Choose either version or update.");
  const draft = suggestions(name, args);
  const files = args.attachments ?? (args.upload ? [args.upload] : []);
  return source.reviews.start(
    name,
    {
      command,
      request_id: args.request_id ?? id(),
      draft,
      files,
      manual_workout: !!args.workout,
      pick_files: args.pick_files,
    },
    access,
    scope,
  );
}
