/**
 * A client for an Athletic Standard host (`ath-host`), host API version 1 (D266).
 *
 * A host is an optional program that stores athletes' records and shares parts
 * of them with coaches, apps, and services. Call {@link connectHost} with the
 * host's address and an OAuth access token for the signed-in person. The host
 * checks the token and that person's grants on every request. This client never
 * receives database credentials. It is separate from the local database client,
 * whose `openDatabase` still refuses database addresses.
 *
 * Every write sends an `Idempotency-Key` header, the key that makes a retried
 * write safe. When the caller gives no key, the client makes a random one. To
 * retry a write, send the same key with the same body. The host then returns
 * the first result and writes nothing new. A {@link HostError} from a write
 * carries the key it used.
 */
import type { CurrentRecordT, RecordRevisionT, RecordTypeT } from "./schema.js";

/**
 * The seven coach permission names from format version 3.0.0. From 3.2.0, each
 * converts to data categories with the same reach. Offers and grant changes
 * still accept them (D315, D348).
 *
 * - `read_workout_summaries`: read `completed_workouts` at `summary`.
 * - `read_workout_details`: read `completed_workouts` at `summary` and
 *   `workout_streams` at `detail`. This covers a workout's recordings, without
 *   GPS routes.
 * - `read_gps_routes`: read `location` at `detail`. This covers a workout's
 *   `route` and its position recordings.
 * - `read_injury_illness_reports`: read `injury_illness` at `detail`.
 * - `read_training_setup`: read `planned_workouts`, `goals_and_events`, and
 *   `training_performance` at `detail`.
 * - `add_coach_notes`: add to `coaching_notes` at `summary`.
 * - `add_programming`: add to `planned_workouts`, `goals_and_events`, and
 *   `training_performance` at `detail`.
 */
export type HostPermission =
  | "read_workout_summaries"
  | "read_workout_details"
  | "read_gps_routes"
  | "read_injury_illness_reports"
  | "read_training_setup"
  | "add_coach_notes"
  | "add_programming";

/**
 * The error codes of host API version 1. A code never changes meaning within
 * the version. Each code comes with one HTTP status.
 *
 * - `invalid` (400): the request is malformed, or the record data fails
 *   validation. A route used with the wrong method also gets it (405).
 * - `sign_in_required` (401): there is no token, or the host refused it, for
 *   example because it expired.
 * - `permission_denied` (403): the caller has a role in the record, but this
 *   route or permission is not theirs.
 * - `app_disconnected` (403): the athlete disconnected this app from the
 *   record.
 * - `app_limited` (403): the app reads only what the athlete approved, so it
 *   cannot use a route that needs the whole record.
 * - `guardian_control` (403): a guardian decides who sees this record until
 *   the day the message names.
 * - `not_found` (404): there is no such record or resource, or the caller has
 *   no role in it. Both cases look the same.
 * - `stale` (409): an expected revision is out of date, access changed while
 *   a write waited, or a `since` revision is out of range.
 * - `request_conflict` (409): the `Idempotency-Key` was used before for a
 *   different request.
 * - `host_moving` (409): the record is moving to another host and takes no
 *   writes.
 * - `limit_reached` (413): the request body is larger than the host allows.
 * - `refused` (422): the host's checks refused the change, such as a package
 *   for a record that is not empty.
 * - `internal` (500): the host could not finish. The details stay in the
 *   host's own log.
 */
export type HostErrorCode =
  | "sign_in_required"
  | "permission_denied"
  | "app_disconnected"
  | "app_limited"
  | "guardian_control"
  | "not_found"
  | "stale"
  | "request_conflict"
  | "host_moving"
  | "limit_reached"
  | "invalid"
  | "refused"
  | "internal";

/**
 * An error from the host, or from trying to reach it.
 *
 * Every {@link HostConnection} method rejects with this error when a request
 * fails. Check `code` to decide what to do. `message` holds the host's own
 * explanation, which you can show to the person. `name` is `"HostError"`.
 *
 * ```ts
 * try {
 *   await host.createRecord(athleteId, record, { idempotencyKey });
 * } catch (error) {
 *   if (error instanceof HostError && error.code === "unreachable") {
 *     // Retry later with error.idempotencyKey.
 *   }
 * }
 * ```
 */
export class HostError extends Error {
  /** The HTTP status of the reply, or `0` when no reply arrived. */
  readonly status: number;
  /**
   * One of the host's error codes, described in {@link HostErrorCode}. The
   * client adds two codes of its own. `unreachable` means no reply arrived.
   * `unexpected_response` means the reply was not a host API error, or an
   * export lacked its `x-manifest-digest` header.
   */
  readonly code: HostErrorCode | "unreachable" | "unexpected_response";
  /**
   * The `Idempotency-Key` a write sent, or `undefined` for a read. To retry
   * the same write safely, send this key again with the same body.
   */
  readonly idempotencyKey: string | undefined;

  /**
   * Make a host error. The client makes these itself, so most programs only
   * catch them.
   */
  constructor(
    status: number,
    code: HostErrorCode | "unreachable" | "unexpected_response",
    message: string,
    options: { idempotencyKey?: string; cause?: unknown } = {},
  ) {
    super(message, options.cause === undefined ? undefined : { cause: options.cause });
    this.name = "HostError";
    this.status = status;
    this.code = code;
    this.idempotencyKey = options.idempotencyKey;
  }
}

/** The options for {@link connectHost}. */
export interface HostConnectionOptions {
  /**
   * The host's address, such as `https://records.example.org`. It must start
   * with `https://` or `http://`. The client drops any trailing slash.
   */
  url: string | URL;
  /**
   * The signed-in person's OAuth access token, the short-lived key the host's
   * sign-in gives an app. Give the token, or a function that returns a current
   * one. The function runs before every request, so it can refresh the token.
   */
  token: string | (() => string | Promise<string>);
  /**
   * The function that sends each request. The default is the global `fetch`.
   * Pass your own to add logging or to answer requests in tests.
   */
  fetch?: typeof fetch;
}

/** The options every write method accepts. */
export interface HostWriteOptions {
  /**
   * The `Idempotency-Key` header, the key that makes a retried write safe. It
   * is 1 to 200 characters. When you leave it out, the client makes a random
   * one. To retry a write, send the same key with the same body. The host then
   * returns the first result and writes nothing new. Use a new key for each new
   * write.
   */
  idempotencyKey?: string;
}

/**
 * How much of a data category a permission shows. Each level includes the ones
 * before it (D339).
 *
 * - `status`: only whether data exists and when it last arrived.
 * - `summary`: one value per day or per session.
 * - `detail`: every reading.
 */
export type HostDetailLevel = "status" | "summary" | "detail";

/**
 * What a recipient may do with a data category: `read`, `add`, `change`, or
 * `delete`. `change` and `delete` reach only the records the recipient may
 * change or delete.
 */
export type HostOperation = "read" | "add" | "change" | "delete";

/**
 * One data category in a permission: how much of it the recipient sees, what
 * they may do, and for which days (D339). The data categories reference lists
 * every category and what each covers.
 *
 * ```json
 * { "category": "completed_workouts", "detail": "summary", "operations": ["read"] }
 * ```
 */
export interface HostCategoryPermission {
  /** The data category, such as `completed_workouts`. */
  category: string;
  /** How much of the category the recipient sees. */
  detail: HostDetailLevel;
  /** What the recipient may do with the category. There is at least one. */
  operations: HostOperation[];
  /**
   * The first day of the data window, as `YYYY-MM-DD`. Without it, the window
   * reaches back to the start of the athlete's history. When a new offer or app
   * approval gives neither date, the host sets this to 90 days before.
   */
  window_start?: string;
  /**
   * The last day of the data window, as `YYYY-MM-DD`. Without it, the window
   * takes in everything new.
   */
  window_end?: string;
  /**
   * When this category stops being shared, as a UTC time. A private category,
   * one shared only with one named person, always has one.
   */
  ends_at?: string;
}

/** What a host offers, from the `capabilities` method of {@link HostConnection}. */
export interface HostCapabilities {
  /** The host API version, `1`. */
  api_version: number;
  /** The record format version the host writes, such as `3.3.0`. */
  athleticstandard_version: string;
  /**
   * How the host stores records: `directory` for SQLite files, or `libsql` for
   * libSQL databases.
   */
  storage: "directory" | "libsql";
  /** The seven permission names from format version 3.0.0, which the host still accepts. */
  permissions: HostPermission[];
  /**
   * Who runs the host and its storage, in the operator's words (D264). Show it
   * to the person before they connect.
   */
  operator_disclosure: string;
  /**
   * True when any signed-in person may create a record. When false, creating a
   * record needs an invitation code from the host's operator.
   */
  open_enrollment: boolean;
  /** Every data category. Hosts from version 3.2.0 send it. */
  categories?: string[];
  /**
   * The age at which a guardian's control passes to the athlete. Hosts from
   * version 3.2.0 send it.
   */
  guardian_age?: number;
  /**
   * The hosted connector's addresses, when this host runs one. A host without
   * a connector, or one older than version 3.3.0, leaves it out.
   */
  connector?: HostConnectorCapabilities;
}

/**
 * The hosted connector of a host, from the `connector` field of
 * {@link HostCapabilities}. Chat apps reach records through it, and computers
 * link to it with `ath mcp link`.
 */
export interface HostConnectorCapabilities {
  /** The connector's address for chat apps, which is also the audience of their tokens. */
  mcp: string;
  /** The address of the connector's protected-resource metadata (RFC 9728). */
  protected_resource: string;
  /** The WebSocket address a linked computer keeps open. */
  links: string;
  /** The version of the messages on a computer link, such as `1`. */
  link_protocol: number;
  /** The athlete's account page: the approved chat apps, the linked computers, and the consents. */
  account: string;
  /**
   * The client ID of the app that `ath mcp link` signs in with. A host that
   * leaves it out links no computer.
   */
  computer_client_id?: string;
}

/** Who the access token belongs to, from the `me` method of {@link HostConnection}. */
export interface HostMe {
  /** The signed-in person's ID at the host. */
  principal_id: string;
  /** The app the token was issued to. Grants name this app. */
  client_id: string;
  /** The ID the host writes into this person's coach notes as the author (D255). */
  coach_id: string;
  /**
   * The athlete IDs of the records this person owns. Records this app was
   * disconnected from are left out.
   */
  athletes: string[];
}

/** One record the signed-in person owns. */
export interface HostAthlete {
  /** The record's athlete ID: `ath_` and 32 lowercase hexadecimal digits. */
  athlete_id: string;
  /** The name shown for the record, or `null` when it has none. */
  display_name: string | null;
  /**
   * `active`; `frozen` while the record moves to another host; or `staged`
   * while it arrives from another host. A frozen or staged record takes no
   * writes.
   */
  state: string;
}

/** One record's state and the caller's role in it. */
export interface HostAthleteSummary {
  /** The record's athlete ID. */
  athlete_id: string;
  /**
   * The caller's role. `owner` is the athlete through a main app. `app` is the
   * athlete through another app.
   */
  role: "owner" | "app" | "coach" | "service" | "guardian";
  /** `active`, `frozen` while the record moves away, or `staged` while it arrives. */
  state: string;
  /** Who runs the host and its storage, in the operator's words. */
  operator_disclosure: string;
  /** The record's current database revision. Only the owner through a main app gets it. */
  database_revision?: number;
  /**
   * When the yearly access review is due, as a UTC time (D345). Only the owner
   * through a main app gets it.
   */
  access_review_due_at?: string;
}

/** A record that the `createAthlete` method of {@link HostConnection} made. */
export interface HostCreatedAthlete {
  /** The new record's athlete ID. */
  athlete_id: string;
  /** The new record's database revision. */
  database_revision: number;
  /** Who runs the host and its storage, in the operator's words. */
  operator_disclosure: string;
}

/** The result of a record write: the new database revision and each record written. */
export interface HostWriteResult {
  /** The database revision after the write. */
  database_revision: number;
  /** Each record the write saved, with its ID and its new revision. */
  records: Array<{ record_id: string; revision: number }>;
}

/** A package downloaded from the host. */
export interface HostExport {
  /** The package as a zip. */
  bytes: Uint8Array;
  /**
   * The SHA-256 digest of the package's manifest file, `export-manifest.json`,
   * in hexadecimal (D263). The host sends it in the `x-manifest-digest` header.
   */
  manifestDigest: string;
}

/** One entry in a record's change log. */
export interface HostChange {
  /** The database revision this change made. */
  database_revision: number;
  /** The ID of the record that changed. */
  record_id: string;
  /** The record's revision after the change. An erasure has `0`. */
  record_revision: number | null;
  /** `revision`, `deletion`, or `erasure`. */
  kind: string;
}

/** The record changes after a database revision, in order. */
export interface HostChanges {
  /** The database revision the list starts after: the `since` you sent. */
  from: number;
  /** The latest database revision in the list. Send it as the next `since`. */
  to: number;
  /**
   * False when the log no longer reaches back to `from`. Download the complete
   * package with `exportPackage` instead.
   */
  complete: boolean;
  /** Each change, oldest first. */
  changes: HostChange[];
}

/** A record for the `createRecord` method of {@link HostConnection}. */
export interface HostNewRecord {
  /** The record type, such as `workout_session`. */
  record_type: RecordTypeT;
  /** The record's data, in the shape the package schema gives for `record_type`. */
  data: Record<string, unknown>;
  /** The ID for the new record. Leave it out and the host makes one. */
  record_id?: string;
  /**
   * The `upload_id` values from earlier `upload` calls. The host stores each
   * file as an attachment record linked to this record.
   */
  attachments?: string[];
}

/** A file the host holds until a new record names it. */
export interface HostUpload {
  /** Name this in the `attachments` of `createRecord` within one hour. */
  upload_id: string;
  /** The file's size in bytes. */
  byte_count: number;
  /** The file's SHA-256 digest as 64 lowercase hexadecimal digits. */
  sha256: string;
  /** The file type the host read from the file's bytes, such as `application/pdf`. */
  media_type: string;
}

/** An attachment's file, downloaded from the host. */
export interface HostAttachment {
  /** The file's bytes. */
  bytes: Uint8Array;
  /** The file's media type from the host's reply, or `null` when the reply gave none. */
  mediaType: string | null;
}

/**
 * An offer of access for one coach, for the `createGrantOffer` method of
 * {@link HostConnection}. Give `access`, or `permissions`, or both.
 */
export interface HostGrantOfferRequest {
  /**
   * Permission names from format version 3.0.0. Each converts to data
   * categories with the same reach and an all-history window (D348).
   */
  permissions?: HostPermission[];
  /** What the coach may see and do, by data category (D339). */
  access?: HostCategoryPermission[];
  /** When the grant ends, as a UTC time in the future. A private category needs its own end date too. */
  ends_at?: string;
  /**
   * Every restricted category in `access`, confirmed by the athlete (D345). A
   * restricted category is off by default, and the athlete confirms what it
   * reveals before sharing it.
   */
  confirm_restricted?: string[];
  /**
   * The ID of another coach's grant to start from. The host copies its access,
   * then adds `access`. Making the offer confirms the copy (D339).
   */
  copy_from_grant?: string;
  /** The app the coach must use to accept the offer. */
  client_id: string;
  /** The coach's name as the athlete gives it. The host uses it as the author name on the coach's records. */
  coach_label?: string;
  /** How long the code works, from 60 seconds to 30 days. The default is 7 days. */
  valid_seconds?: number;
}

/** A grant offer the host made. The athlete gives its `code` to the coach. */
export interface HostGrantOffer {
  /** Give this code to the coach. It works once, and the host never shows it again. */
  code: string;
  /** When the code stops working, as a UTC time. */
  expires_at: string;
  /** The permission names from format version 3.0.0 whose reach the offer fully holds (D348). */
  permissions: HostPermission[];
  /** The app the coach must use to accept the offer. */
  client_id: string;
  /** What the coach may see and do once they accept. */
  access?: HostCategoryPermission[];
  /** When the grant ends, as a UTC time. */
  ends_at?: string;
}

/** A grant: what one coach or service may see and do with one record. */
export interface HostGrant {
  /** The grant's ID. */
  grant_id: string;
  /** The athlete ID of the record the grant is for. */
  resource_id: string;
  /** The recipient's ID at the host: the coach or, for a service grant, the service. */
  coach_principal_id: string;
  /** The app the coach uses, or the service's own client ID. */
  client_id: string;
  /** The permission names from format version 3.0.0 whose reach the grant fully holds (D348). */
  permissions: HostPermission[];
  /** The coach's name as the athlete gave it in the offer, or `null`. */
  coach_label: string | null;
  /** When the grant was made, as a UTC time. */
  created_at: string;
  /** When the grant was revoked, or `null` while it is active. */
  revoked_at: string | null;
  /** `person` for a coach, or `service` for a service. */
  recipient_kind?: "person" | "app" | "service";
  /** What the recipient may see and do, by data category. */
  access?: HostCategoryPermission[];
  /** When the grant ends, as a UTC time. */
  ends_at?: string;
  /** For a service grant: the providers the service fetches, such as `polar` (D344). */
  providers?: string[];
  /** For a service grant: true when the service serves this athlete only (D354). */
  single_athlete?: boolean;
}

/**
 * An app on one record's list (D270, D343): an app the athlete has used with
 * the record, or one the athlete approved ahead, before the app first opened it.
 */
export interface HostApp {
  /** The app's client ID at the host's sign-in. */
  client_id: string;
  /** Whether the app may still use the record. */
  state: "connected" | "disconnected";
  /**
   * When the app joined the record's list, by its first use or by an approval
   * ahead, or when it was last connected again, as a UTC time.
   */
  connected_at: string;
  /**
   * When the app last used the record. The host updates it at most once an
   * hour. For an app with `used` false, the same as `connected_at`: when the
   * app joined the list, or was last connected again.
   */
  last_used_at: string;
  /** When the athlete disconnected the app, or `null`. */
  disconnected_at: string | null;
  /** True for the app the request came from. */
  this_app: boolean;
  /** True for a main app, which has the whole record. */
  main?: boolean;
  /** What the athlete approved for an app that is not a main app. */
  access?: HostCategoryPermission[];
  /** What the app asked for with `requestAppAccess`. */
  requested?: HostCategoryPermission[];
  /** When the app asked, as a UTC time. */
  requested_at?: string;
  /** When the athlete approved, as a UTC time. */
  approved_at?: string;
  /**
   * False for an app the athlete approved ahead that has not used this record
   * yet. Such an app never counts as the athlete's last way in. Hosts before
   * version 3.3.0 leave it out, and every app they list has used the record.
   */
  used?: boolean;
}

/** One record that shared access with the coach, from the `roster` method of {@link HostConnection}. */
export interface HostRosterEntry {
  /** The record's athlete ID. */
  athlete_id: string;
  /** The name shown for the record, or `null`. */
  display_name: string | null;
  /** The permission names from format version 3.0.0 whose reach the grant fully holds. */
  permissions: HostPermission[];
  /** The ID of the coach's grant for this record. */
  grant_id: string;
  /** What the coach may see and do, by data category. */
  access?: HostCategoryPermission[];
  /** When the grant ends, as a UTC time. */
  ends_at?: string;
}

/** What the caller may see and do with one record. */
export interface HostMyAccess {
  /** The caller's role. `owner` is the athlete through a main app. `app` is the athlete through another app. */
  role: "owner" | "app" | "coach" | "service" | "guardian";
  /**
   * `person` for a coach, `app` for an app that is not a main app, or
   * `service`. It is absent when `full` is true.
   */
  recipient_kind?: "person" | "app" | "service";
  /** True for the owner through a main app, which has the whole record. */
  full: boolean;
  /** What the caller may see and do, by data category. */
  permissions: HostCategoryPermission[];
  /** When the caller's access ends, as a UTC time. */
  ends_at?: string;
}

/**
 * When data in each category the caller may see last arrived, and how each
 * provider connection stands. It names no devices (D339).
 */
export interface HostFreshness {
  /** Each category the caller may see, with when its data last arrived, or `null` when it has none. */
  categories: Array<{ category: string; last_arrived_at: string | null }>;
  /**
   * Each provider a service fetches for this record. `state` is `working`,
   * `needs_reconnecting`, or `failing`, and `reason` may say why.
   */
  connections: Array<{
    provider: string;
    state: "working" | "needs_reconnecting" | "failing";
    reason: string | null;
    updated_at: string;
  }>;
}

/**
 * A page of records as the caller may see them (D340). The host leaves out
 * every part the caller may not see, so a field the full record requires can
 * be missing.
 */
export interface HostSharedRecordList {
  /** The records, oldest first. */
  records: Array<Record<string, unknown>>;
  /** Pass this as `after` to read the next page. It is `null` on the last page. */
  next: string | null;
}

/**
 * One record and its revisions as the caller may see them. The host leaves out
 * every part the caller may not see.
 */
export interface HostSharedRecord {
  /** The record's current state. */
  record: Record<string, unknown>;
  /** Every revision of the record. */
  revisions: Array<Record<string, unknown>>;
}

/** A service grant, for the `createServiceGrant` method of {@link HostConnection}. */
export interface HostServiceGrantRequest {
  /** The service's client ID, as the host's sign-in setup names it. */
  client_id: string;
  /**
   * The categories the service may add measured data in. Each has `add`, and
   * `change` and `delete` where the provider can send a newer version or a
   * deletion. `read` is refused.
   */
  access: HostCategoryPermission[];
  /** The providers the service fetches for this record, such as `polar`. */
  providers: string[];
  /** True when the service serves this athlete only. A service for Garmin needs it (D354). */
  single_athlete?: boolean;
  /** A name for the service. The grant shows it as `coach_label`. */
  label?: string;
}

/** The yearly access review: who can see what, and when the review is due (D345). */
export interface HostAccessReview {
  /** When the review is due, as a UTC time. */
  due_at: string;
  /** When the athlete last completed the review, or `null`. */
  reviewed_at: string | null;
  /** The active grants for coaches and services. */
  grants: HostGrant[];
  /** The connected apps. */
  apps: HostApp[];
}

/**
 * Who read what: read counts by recipient, app, data category, and day (D345).
 * The host keeps only counts, never what was read.
 */
export interface HostAccessLog {
  /** One entry for each recipient, app, category, and day, newest day first. */
  entries: Array<{
    recipient_kind: string;
    recipient_id: string;
    client_id: string;
    category: string;
    day: string;
    reads: number;
    last_read_at: string;
  }>;
}

/** Something the owner is told about the record (D346, D347). */
export interface HostNotice {
  /** The notice's ID. */
  notice_id: string;
  /** `coach_changed`, `coach_withdrew`, or `guardian_control_passed`. */
  kind: string;
  /** Who acted: the coach's name, or `host`. */
  actor: string;
  /** The record the notice is about, or `null`. */
  record_id: string | null;
  /** The record's revision the notice is about, or `null`. */
  revision: number | null;
  /** The notice in words, ready to show to the athlete. */
  detail: string;
  /** When the host made the notice, as a UTC time. */
  created_at: string;
}

/** A guardian of a record (D346). */
export interface HostGuardian {
  /** The athlete ID of the record. */
  athlete_id: string;
  /** The guardian's ID at the host. */
  guardian_principal_id: string;
  /** The day control passes to the athlete, as `YYYY-MM-DD`. */
  control_passes_on: string;
  /** When the guardian accepted, as a UTC time. */
  created_at: string;
  /** When the guardian's control ended, or `null` while it lasts. */
  ended_at: string | null;
}

/**
 * A workout as a coach's summary access shows it. The host sends only these
 * fields.
 */
export interface HostWorkoutSummary {
  /** The workout's record ID. */
  record_id: string;
  /** The workout's current revision. */
  revision: number;
  /** When the workout started, as a UTC time. */
  start_at: string;
  /** When the workout ended, as a UTC time. */
  end_at: string;
  /** The kind of workout, or `null` when the record gives none. */
  activity_type: string | null;
}

/** A page of workout summaries, newest start first. */
export interface HostWorkoutPage {
  /** The workouts on this page. */
  workouts: HostWorkoutSummary[];
  /** Pass this as `after` to read the next page. It is `null` on the last page. */
  next: string | null;
}

/** A coaching note, for the `addNote` method of {@link HostConnection}. */
export interface HostNoteRequest {
  /** The note's text. It cannot be empty. */
  note: string;
  /** The note's title. */
  title?: string;
  /** The first day the note applies to, as `YYYY-MM-DD`. */
  applies_from?: string;
  /** The last day the note applies to, as `YYYY-MM-DD`. */
  applies_to?: string;
  /**
   * The workouts the note is based on. Each must be the current revision of a
   * workout the coach may see.
   */
  evidence?: Array<{ record_id: string; revision: number }>;
}

/** A training plan and its sessions, for the `addProgram` method of {@link HostConnection}. */
export interface HostProgramRequest {
  /** The training plan's data, without `authorship`. The host writes the coach as the author. */
  plan: Record<string, unknown>;
  /**
   * The planned sessions' data. Leave out `authorship`, `training_plan_id`,
   * `completion_status`, and `completed_workout_session_id`. The host links each
   * session to the plan and marks it planned.
   */
  sessions?: Array<Record<string, unknown>>;
}

/** One record of a staged write. */
export interface HostStagedRecord {
  /** The record type, such as `device_recording`. */
  record_type: RecordTypeT;
  /**
   * The record's data. A device recording gives `reading_count` `0` and an
   * empty `blocks` list, because its readings follow in pieces.
   */
  data: Record<string, unknown>;
  /** The ID for the new record. Leave it out and the host makes one. */
  record_id?: string;
  /**
   * How many pieces of readings follow. A device recording needs it, and no
   * other record may have it.
   */
  piece_count?: number;
}

/** A staged write and the pieces it has received. Nothing in it is in the record until the commit. */
export interface HostStagedWrite {
  /** The staged write's ID. */
  write_id: string;
  /** How many records the staged write holds. */
  record_count: number;
  /** Each piece received so far, by the recording's position in `records` and the piece number. */
  pieces: Array<{ record_index: number; piece: number }>;
  /** When the host removes the staged write if it is not committed, as a UTC time. */
  expires_at: string;
}

/**
 * One piece of a device recording's readings, in reading order. The offsets
 * keep rising from one piece to the next.
 */
export interface HostReadingsPiece {
  /** Each reading's time, in milliseconds from the recording's `start_at`. */
  offsets_ms: number[];
  /** Each reading's value. A position is `[latitude, longitude]`. */
  values: Array<number | [number, number]>;
  /** Each reading's duration in milliseconds. Leave it out when no reading has a duration. */
  durations_ms?: number[];
}

/** What a merge did, from the `mergeChanges` method of {@link HostConnection} (D313). */
export interface HostMergeResult {
  /**
   * The database revision before the merge. When it is the revision your copy
   * last received, nothing else changed on the host in between.
   */
  from_revision: number;
  /** The database revision after the merge. Use it as the next `since`. */
  database_revision: number;
  /** How many records the merge added. */
  added: number;
  /** How many records got new revisions. */
  changed: number;
  /** The IDs of the records the merge deleted. */
  deleted: string[];
  /** The IDs of the records the merge erased. */
  erased: string[];
}

/** One device recording of a workout, without its readings. */
export interface HostRecordingSummary {
  /** The recording's record ID. */
  record_id: string;
  /** The recording's current revision. */
  revision: number;
  /** What the recording measures, such as `heart_rate`. */
  quantity: string;
  /** The unit of the readings, such as `bpm`. */
  unit: string;
  /** When the recording starts, as a UTC time. */
  start_at: string;
  /** When the recording ends, as a UTC time. */
  end_at: string;
  /** How many readings the recording holds. */
  reading_count: number;
}

/**
 * A workout and the device recordings the coach may see. The host leaves out
 * every part the coach may not see, so a field the full record requires can be
 * missing.
 */
export interface HostWorkoutDetail {
  /** The workout record. */
  record: CurrentRecordT;
  /** The workout's device recordings, without their readings. */
  recordings: HostRecordingSummary[];
}

/** A device recording's current readings. */
export interface HostRecordingReadings {
  /** The recording's record ID. */
  record_id: string;
  /** The recording's current revision. */
  revision: number;
  /** When the recording starts, as a UTC time. */
  start_at: string;
  /** Each reading's time, in milliseconds from `start_at`. */
  offsets_ms: number[];
  /** Each reading's value. A position is `[latitude, longitude]`. */
  values: Array<number | [number, number]>;
}

/**
 * An intensity reference, an event, or an approval that a coach adds, for the
 * `addProgramming` method of {@link HostConnection}.
 */
export interface HostProgrammingRequest {
  /** `intensity_reference`, such as a threshold; `event`; or `approval` of a training plan or planned session. */
  record_type: "intensity_reference" | "event" | "approval";
  /** The record's data, without `authorship`. The host writes the coach as the author. */
  data: Record<string, unknown>;
}

/**
 * A connection to one host, made by {@link connectHost}. Each method calls one
 * operation of host API version 1 and returns a promise.
 *
 * The promise rejects with a {@link HostError} when the host refuses the
 * request or cannot be reached. A caller with no role in a record gets
 * `not_found`, the same answer as for a record that does not exist.
 *
 * Each method says who may call it:
 *
 * - **The owner** is the athlete who owns the record. Most owner methods need a
 *   main app, an app the athlete marked to have the whole record. Through
 *   another app, the host answers `app_limited`.
 * - **A guardian** manages sharing for a young athlete until the athlete
 *   reaches the host's age of control. Meanwhile, the owner's sharing changes
 *   get `guardian_control`.
 * - **A coach** is a person with an active grant, using the app the grant
 *   names.
 * - **A service** is a program that signs in as itself, such as a sync
 *   service, with an active service grant.
 *
 * Every write sends an `Idempotency-Key` header, the key that makes a retried
 * write safe. See {@link HostWriteOptions}.
 */
export interface HostConnection {
  /** The host's address, without a trailing slash. */
  readonly url: string;

  /**
   * Read what the host offers: its API version, record format version,
   * storage, data categories, enrollment rule, and hosted connector.
   *
   * Anyone may call it. The host needs no sign-in for it. Show
   * `operator_disclosure` to the person before they connect.
   */
  capabilities(): Promise<HostCapabilities>;
  /**
   * Read who the access token belongs to: the person, the app, and the records
   * they own that this app may use.
   *
   * Any signed-in person may call it.
   */
  me(): Promise<HostMe>;

  // The owner's record.
  /**
   * Create an empty record owned by the signed-in person. The app that creates
   * it becomes its first main app.
   *
   * On a host without open enrollment, it needs an unused invitation code from
   * the host's operator. Without one, the host answers `permission_denied`. A
   * service also gets `permission_denied`, because a service never owns a
   * record.
   *
   * @param request The name shown for the record, and the invitation code.
   * Both are optional.
   */
  createAthlete(
    request?: { display_name?: string; invitation?: string },
    options?: HostWriteOptions,
  ): Promise<HostCreatedAthlete>;
  /**
   * List the records the signed-in person owns.
   *
   * Records moved to another host, and records this app was disconnected from,
   * are left out.
   */
  listAthletes(): Promise<{ athletes: HostAthlete[] }>;
  /**
   * Read one record's state and the caller's role in it.
   *
   * The owner, a coach, a service, or a guardian may call it. Only the owner
   * through a main app also gets `database_revision` and
   * `access_review_due_at`.
   */
  athlete(athleteId: string): Promise<HostAthleteSummary>;
  /**
   * Restore a complete package into an empty record. Use it to bring a record
   * the athlete already keeps elsewhere to this host.
   *
   * The owner calls it through a main app. A record that is not empty gets
   * `refused`.
   *
   * @param zip The files `ath export` writes, zipped with the files at the root.
   */
  putPackage(athleteId: string, zip: Uint8Array, options?: HostWriteOptions): Promise<{ database_revision: number }>;
  /**
   * Download the record's complete package as a zip.
   *
   * The owner calls it through a main app. The result also carries
   * `manifestDigest`, the SHA-256 digest of the package's manifest file.
   */
  exportPackage(athleteId: string): Promise<HostExport>;
  /**
   * Download a partial package of the records changed after database revision
   * `since`, each with its complete history (D313).
   *
   * Use it with `changes` and `mergeChanges` to keep a local copy in step with
   * the host. The owner calls it through a main app. A `since` the change log
   * no longer reaches gets `stale`. Download the complete package instead.
   */
  exportChanges(athleteId: string, since: number): Promise<HostExport>;
  /**
   * Merge a partial package of the owner's changes from another copy of this
   * record (D313).
   *
   * The owner calls it through a main app. When a record in the package also
   * changed on the host, the host answers `stale` and changes nothing. Sending
   * the same package again changes nothing, so this method sends no
   * `Idempotency-Key`.
   */
  mergeChanges(athleteId: string, zip: Uint8Array): Promise<HostMergeResult>;
  /**
   * Start a large write whose device recording readings arrive in pieces, such
   * as a long ride's recordings.
   *
   * The host checks each record now. Nothing is in the record until
   * `commitStagedWrite`. The host removes a staged write that is not committed
   * within 24 hours. The owner calls it through a main app.
   */
  startStagedWrite(
    athleteId: string,
    records: HostStagedRecord[],
    options?: HostWriteOptions,
  ): Promise<HostStagedWrite>;
  /**
   * Read which pieces a staged write has received.
   *
   * After an interrupted upload, send only the pieces it does not list. The
   * owner calls it through a main app.
   */
  stagedWrite(athleteId: string, writeId: string): Promise<HostStagedWrite>;
  /**
   * Send one piece of a device recording's readings to a staged write.
   *
   * Sending the same piece again changes nothing, so this method sends no
   * `Idempotency-Key`. A different piece under the same number gets
   * `request_conflict`. A reading that does not fit the recording gets
   * `refused`. A piece number outside the recording's count gets `not_found`.
   *
   * @param recordIndex The recording's position in the staged write's
   * `records`, counted from 0.
   * @param piece The piece number, from 0 to the recording's `piece_count`
   * minus 1. Pieces join in number order.
   */
  putReadingsPiece(
    athleteId: string,
    writeId: string,
    recordIndex: number,
    piece: number,
    readings: HostReadingsPiece,
  ): Promise<HostStagedWrite>;
  /**
   * Write every record of a staged write, with all its readings, in one change.
   *
   * Until every piece of every recording has arrived, the host answers
   * `refused` and names the first missing piece. A repeat with the same
   * `Idempotency-Key` gets the first answer, even after the staged pieces are
   * gone. The owner calls it through a main app.
   */
  commitStagedWrite(athleteId: string, writeId: string, options?: HostWriteOptions): Promise<HostWriteResult>;
  /**
   * List the record changes after database revision `since`, oldest first.
   *
   * Send the result's `to` as the next `since`. When `complete` is false,
   * download the complete package with `exportPackage` instead. The owner calls
   * it through a main app. A `since` beyond the current revision gets `stale`.
   */
  changes(athleteId: string, since: number): Promise<HostChanges>;
  /**
   * List the record's current records, oldest first.
   *
   * It returns at most `limit` records. The default and the maximum are the
   * host's page size, and there is no next page. To read every record, use
   * `exportPackage`. The owner calls it through a main app.
   */
  listRecords(
    athleteId: string,
    options?: { record_type?: RecordTypeT; limit?: number },
  ): Promise<{ records: CurrentRecordT[] }>;
  /**
   * Read one record and every revision in its history.
   *
   * The owner calls it through a main app.
   */
  getRecord(athleteId: string, recordId: string): Promise<{ record: CurrentRecordT; revisions: RecordRevisionT[] }>;
  /**
   * Create a record as the athlete, with any files uploaded for it first.
   *
   * The owner calls it through a main app. The host checks the data as it
   * checks any record. A measured record needs a `source` reference, and an
   * athlete report cannot have one. Data that fails gets `invalid`.
   *
   * The result lists new attachment records first, then the record. Only an
   * athlete report or a nutrition entry can have attachments.
   */
  createRecord(athleteId: string, record: HostNewRecord, options?: HostWriteOptions): Promise<HostWriteResult>;
  /**
   * Correct a record by saving complete new data as a new revision.
   *
   * The owner calls it through a main app. When `expected_revision` is not the
   * record's current revision, the host answers `stale`. Keep the person's
   * version so they can review it.
   */
  correctRecord(
    athleteId: string,
    recordId: string,
    correction: { expected_revision: number; data: Record<string, unknown> },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /**
   * Delete a record. Its history of revisions stays.
   *
   * The owner calls it through a main app. When `expected_revision` is not the
   * record's current revision, the host answers `stale`.
   */
  deleteRecord(
    athleteId: string,
    recordId: string,
    deletion: { expected_revision: number },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /**
   * Erase a record for privacy, with every record that depends on it, their
   * revisions, and their attachment files.
   *
   * Each erased record leaves only a marker with its ID, the time, and the
   * reason code. The owner calls it through a main app. A repeat without the
   * same `Idempotency-Key` fails, because the record is gone.
   *
   * @param erasure `reason_code` is `athlete_request`, `legal_requirement`,
   * `recorded_in_error`, or `other`.
   */
  eraseRecord(
    athleteId: string,
    recordId: string,
    erasure: { expected_revision: number; reason_code: string },
    options?: HostWriteOptions,
  ): Promise<{ database_revision: number }>;
  /**
   * Upload a PNG, JPEG, WebP, or PDF file to attach to a new record.
   *
   * Name the result's `upload_id` in the `attachments` of `createRecord` within
   * one hour. The host reads the file type from the bytes, and any other type
   * gets `refused`. The owner calls it through a main app.
   */
  upload(athleteId: string, bytes: Uint8Array, options?: HostWriteOptions): Promise<HostUpload>;
  /**
   * Download an attachment's file and its media type.
   *
   * The owner calls it through a main app.
   *
   * @param attachmentRecordId The ID of the attachment record, not of the record
   * it belongs to.
   */
  downloadAttachment(athleteId: string, attachmentRecordId: string): Promise<HostAttachment>;

  // The owner's grants (D262).
  /**
   * Offer a coach access to chosen data categories through one app. The athlete
   * gives the result's `code` to the coach.
   *
   * The owner calls it through a main app, or a guardian while they have
   * control. The host never shows the code again. A repeat makes a second
   * offer, even with the same `Idempotency-Key`.
   *
   * A restricted category missing from `confirm_restricted` gets `refused`. So
   * does a private category without an end date.
   */
  createGrantOffer(
    athleteId: string,
    offer: HostGrantOfferRequest,
    options?: HostWriteOptions,
  ): Promise<HostGrantOffer>;
  /**
   * List every grant for the record, including revoked grants and service
   * grants.
   *
   * The owner calls it through a main app, or a guardian while they have
   * control.
   */
  listGrants(athleteId: string): Promise<{ grants: HostGrant[] }>;
  /**
   * Revoke a grant. The recipient's next request gets `not_found`, and a write
   * of theirs already waiting fails with `stale`.
   *
   * The owner calls it through a main app, or a guardian while they have
   * control. A grant that is unknown or already revoked gets `not_found`. The
   * result's `access_epoch` is a counter the host raises on every access
   * change.
   */
  revokeGrant(
    athleteId: string,
    grantId: string,
    options?: HostWriteOptions,
  ): Promise<{ revoked: string; access_epoch: number }>;
  /**
   * Narrow a grant to the named permissions from format version 3.0.0. Only the
   * data categories they cover stay.
   *
   * Each name must already be in the grant. Another name gets `refused`, and
   * adding one needs a new offer. A coach write already waiting fails. The
   * owner calls it through a main app, or a guardian while they have control.
   */
  narrowGrant(
    athleteId: string,
    grantId: string,
    permissions: HostPermission[],
    options?: HostWriteOptions,
  ): Promise<{ grant: HostGrant; access_epoch: number }>;

  // The owner's apps. An app joins a record's list on its first use, or when
  // the athlete approves it ahead (D270, D343).
  /**
   * List the apps on this record's list: each app the owner has used with it,
   * and each app approved ahead that has not used it yet, with `used` false.
   * Coach apps are not listed here, because they appear in the grants.
   *
   * The owner calls it through a main app, or a guardian while they have
   * control.
   */
  listApps(athleteId: string): Promise<{ apps: HostApp[] }>;
  /**
   * Disconnect an app from the record. The app's next request for this record
   * gets `app_disconnected`, and an owner write from it already waiting fails.
   *
   * The record's last connected main app that has used it cannot be
   * disconnected, and the host answers `refused`. A main app approved ahead
   * that has not used the record does not count. The owner calls it through a
   * main app, or a guardian while they have control.
   */
  disconnectApp(
    athleteId: string,
    clientId: string,
    options?: HostWriteOptions,
  ): Promise<{ app: HostApp; access_epoch: number }>;
  /**
   * Connect a disconnected app to the record again.
   *
   * Call it from a main app that is still connected. A guardian with control
   * may also call it. A disconnected app cannot connect itself again. It gets
   * `app_disconnected`. An app that is not on the record's list gets
   * `not_found`.
   */
  connectApp(athleteId: string, clientId: string, options?: HostWriteOptions): Promise<{ app: HostApp }>;
  /**
   * Ask the athlete for access to data categories for the calling app. Nothing
   * changes until the athlete approves from a main app (D343).
   *
   * The owner calls it through any app that is not disconnected. A private
   * category gets `refused`, because apps are never offered one.
   *
   * @param access The categories the app asks for.
   */
  requestAppAccess(athleteId: string, access: HostCategoryPermission[], options?: HostWriteOptions): Promise<HostApp>;
  /**
   * Approve what an app that is not a main app may see and do. The approval may
   * trim what the app asked for.
   *
   * The app need not have opened the record yet. Approved ahead, its first
   * sign-in reads what the athlete chose. This is for apps that use the host
   * API; chat apps on a hosted connector are approved on the host's approval
   * page. For an app the record does not list yet, a client ID the host does
   * not accept gets `not_found`, and a service or the host's own pages gets
   * `refused`. A record lists at most 20 apps that have not used it, and one
   * more gets `refused`. A disconnected app that has not used the record still
   * counts.
   *
   * List every restricted category in `access` in `confirm_restricted`. The
   * owner calls it through a main app, or a guardian while they have control.
   */
  approveApp(
    athleteId: string,
    clientId: string,
    approval: { access: HostCategoryPermission[]; confirm_restricted?: string[] },
    options?: HostWriteOptions,
  ): Promise<HostApp>;
  /**
   * Mark an app as a main app, which has the whole record.
   *
   * The app need not have opened the record yet. Marked ahead, its first
   * sign-in gets the whole record. This is for apps that use the host API;
   * chat apps on a hosted connector are approved on the host's approval page.
   * For an app the record does not list yet, a client ID the host does not
   * accept gets `not_found`, and a service or the host's own pages gets
   * `refused`. A record lists at most 20 apps that have not used it, and one
   * more gets `refused`. A disconnected app that has not used the record still
   * counts.
   *
   * A disconnected app that is not a main app gets `refused` until it is
   * connected again. A disconnected main app is returned unchanged, with
   * `state` `"disconnected"`.
   *
   * The owner calls it through a main app, or a guardian while they have
   * control.
   */
  makeMainApp(athleteId: string, clientId: string, options?: HostWriteOptions): Promise<HostApp>;
  /**
   * Remove the main-app mark from an app. The app then reads only what the
   * athlete approved for it.
   *
   * The record's last connected main app that has used it keeps its mark, and
   * the host answers `refused`. A main app approved ahead that has not used the
   * record does not count. The owner calls it through a main app, or a
   * guardian while they have control.
   */
  removeMainApp(athleteId: string, clientId: string, options?: HostWriteOptions): Promise<HostApp>;

  // Access by data category (D339–D348).
  /**
   * Narrow a grant's data categories or its end date.
   *
   * A lower level, fewer operations, a shorter window, or an earlier end date
   * are allowed. Anything wider gets `refused`, and a wider grant needs a new
   * offer. The owner calls it through a main app, or a guardian while they have
   * control.
   */
  setGrantAccess(
    athleteId: string,
    grantId: string,
    change: { access: HostCategoryPermission[]; ends_at?: string },
    options?: HostWriteOptions,
  ): Promise<{ grant: HostGrant; access_epoch: number }>;
  /**
   * Let a service add measured data in chosen data categories, for the
   * providers it fetches (D344).
   *
   * The host adds read access to `data_freshness`. A permission with `read`
   * gets `refused`, because a service reads nothing else. A service for Garmin
   * needs `single_athlete`. The owner calls it through a main app, or a
   * guardian while they have control.
   */
  createServiceGrant(athleteId: string, grant: HostServiceGrantRequest, options?: HostWriteOptions): Promise<HostGrant>;
  /**
   * List the active service grants, each with the providers the service
   * fetches.
   *
   * The owner calls it through a main app, or a guardian while they have
   * control.
   */
  listServiceGrants(athleteId: string): Promise<{ grants: HostGrant[] }>;
  /**
   * Read the yearly access review: the active grants, the connected apps, and
   * when the review is due (D345).
   *
   * The owner calls it through a main app, or a guardian while they have
   * control.
   */
  accessReview(athleteId: string): Promise<HostAccessReview>;
  /**
   * Mark the yearly access review done. The next review is due a year later.
   *
   * The same request can revoke grants and disconnect apps. The result is the
   * review after those removals. The owner calls it through a main app, or a
   * guardian while they have control.
   *
   * @param removals The grant IDs to revoke and the client IDs of the apps to
   * disconnect.
   */
  completeAccessReview(
    athleteId: string,
    removals?: { revoke_grants?: string[]; disconnect_apps?: string[] },
    options?: HostWriteOptions,
  ): Promise<HostAccessReview>;
  /**
   * Read who read what: read counts by recipient, app, data category, and day,
   * newest day first (D345).
   *
   * The host keeps only counts, never what was read. Reads by the owner through
   * a main app are not counted. The owner calls it through a main app, or a
   * guardian while they have control.
   *
   * @param options `from` and `to` are days as `YYYY-MM-DD`. The default is the
   * last 90 days.
   */
  accessLog(athleteId: string, options?: { from?: string; to?: string }): Promise<HostAccessLog>;
  /**
   * List what the owner is told, newest first (D346, D347).
   *
   * A notice says that a coach changed or withdrew a record they wrote. It can
   * also list a guardian's setup when control passes to the athlete. The owner
   * calls it through a main app, or a guardian while they have control.
   */
  notices(athleteId: string): Promise<{ notices: HostNotice[] }>;
  /**
   * Invite a guardian, who manages the record's sharing until the athlete
   * reaches the host's age of control (D346).
   *
   * Until then, the guardian makes offers, approves apps and services, and
   * revokes them. A guardian reads no records. The owner calls it through a
   * main app.
   *
   * The host never shows the code again. A repeat makes a second invitation,
   * even with the same `Idempotency-Key`. An athlete already at the age of
   * control gets `refused`.
   *
   * @param invitation `birth_date` is the athlete's birth date as
   * `YYYY-MM-DD`. The host uses it once to work out the day control passes,
   * and does not keep it. `valid_seconds` is how long the code works, from 60
   * seconds to 30 days. The default is 7 days.
   */
  createGuardianInvitation(
    athleteId: string,
    invitation: { birth_date: string; valid_seconds?: number },
    options?: HostWriteOptions,
  ): Promise<{ code: string; expires_at: string; control_passes_on: string }>;
  /**
   * Accept a guardian invitation as the signed-in person.
   *
   * A code that is unknown, used, expired, or the caller's own gets
   * `not_found`.
   */
  acceptGuardianInvitation(code: string, options?: HostWriteOptions): Promise<HostGuardian>;
  /**
   * List the record's guardians, past and present.
   *
   * The owner calls it through a main app, or a guardian while they have
   * control.
   */
  guardians(athleteId: string): Promise<{ guardians: HostGuardian[] }>;

  // Any recipient: the owner through any app, a coach, or a service (D340).
  /**
   * Read what the caller may see and do with this record.
   *
   * The owner through any app, a coach, or a service may call it.
   */
  myAccess(athleteId: string): Promise<HostMyAccess>;
  /**
   * Read when data in each category the caller may see last arrived, and how
   * each provider connection stands. It names no devices.
   *
   * The owner through any app, a coach, or a service may call it.
   */
  freshness(athleteId: string): Promise<HostFreshness>;
  /**
   * List the current records the caller may see, oldest first.
   *
   * The host leaves out every part of a record the caller may not see, so a
   * field the full record requires can be missing. Pass the result's `next` as
   * `after` to read the next page. The owner through any app, a coach, or a
   * service may call it. Reads by anyone but the owner through a main app go
   * into the access log.
   */
  sharedRecords(
    athleteId: string,
    options?: { record_type?: RecordTypeT; limit?: number; after?: string },
  ): Promise<HostSharedRecordList>;
  /**
   * Read one record the caller may see, with its revisions.
   *
   * The host leaves out every part the caller may not see. A record the caller
   * may not see gets `not_found`. The owner through any app, a coach, or a
   * service may call it.
   */
  sharedRecord(athleteId: string, recordId: string): Promise<HostSharedRecord>;
  /**
   * Read a device recording's current readings, when the caller may see the
   * recording.
   *
   * The owner through any app, a coach, or a service may call it.
   */
  sharedRecording(athleteId: string, recordingId: string): Promise<HostRecordingReadings>;
  /**
   * Add a record within the caller's data categories: a coach's notes and
   * programming, an app's records, or a service's measured data.
   *
   * A write outside the caller's categories or operations gets
   * `permission_denied`. So does an app's record dated outside the app's data
   * window. A coach leaves out `authorship`, except
   * `authorship.evidence`, and the host writes the rest. A service must give
   * `tool_version`, and each measured record needs its `source` reference.
   *
   * @param record `tool_version` is the version of the service's program, such
   * as `1.2.0`. Only a service gives it.
   */
  addSharedRecord(
    athleteId: string,
    record: { record_type: RecordTypeT; data: Record<string, unknown>; record_id?: string; tool_version?: string },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /**
   * Change a record by saving complete new data as a new revision.
   *
   * A coach changes only what they wrote, and the owner is told. A service
   * changes only what it added, and must give `tool_version`. An app that
   * moves a record to a day outside its data window gets `permission_denied`.
   * When `expected_revision` is not the current revision, the host answers
   * `stale`.
   */
  changeSharedRecord(
    athleteId: string,
    recordId: string,
    change: { expected_revision: number; data: Record<string, unknown>; tool_version?: string },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /**
   * Withdraw a record the calling coach wrote, by saving a new revision with
   * status `cancelled`.
   *
   * Every version is kept, and the owner is told. A coach withdraws a record
   * instead of deleting it.
   */
  withdrawSharedRecord(
    athleteId: string,
    recordId: string,
    withdrawal: { expected_revision: number },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /**
   * Delete a record the caller may delete.
   *
   * A service deletes only what it added, and must give `tool_version`. An app
   * needs `delete` on the record's data category. A coach cannot delete, and
   * uses `withdrawSharedRecord` instead.
   */
  deleteSharedRecord(
    athleteId: string,
    recordId: string,
    deletion: { expected_revision: number; tool_version?: string },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /**
   * Report, as a service, how one provider connection stands: `working`,
   * `needs_reconnecting`, or `failing` (D344).
   *
   * The provider must be named in the service's grant. The result is the
   * connection as the host stored it.
   */
  setConnectionStatus(
    athleteId: string,
    provider: string,
    status: { state: "working" | "needs_reconnecting" | "failing"; reason?: string },
    options?: HostWriteOptions,
  ): Promise<{ provider: string; state: string; reason: string | null; updated_at: string }>;

  // A coach.
  /**
   * Accept an athlete's grant offer as a coach.
   *
   * Use a token issued to the app the offer names. A code that is unknown,
   * used, cancelled, expired, for another app, or the caller's own offer gets
   * `not_found`. A service gets `permission_denied`.
   */
  acceptGrantOffer(code: string, options?: HostWriteOptions): Promise<{ grant: HostGrant }>;
  /**
   * List each record that granted the signed-in person access through this
   * app, with what each grant allows.
   */
  roster(): Promise<{ athletes: HostRosterEntry[] }>;
  /**
   * List workout summaries, newest start first.
   *
   * Each holds only `record_id`, `revision`, `start_at`, `end_at`, and
   * `activity_type`. Pass the result's `next` as `after` to read the next
   * page. A coach whose grant covers `read_workout_summaries` may call it.
   */
  workouts(athleteId: string, options?: { limit?: number; after?: string }): Promise<HostWorkoutPage>;
  /**
   * Add a coaching note as the calling coach. The host writes the coach as the
   * author.
   *
   * Each `evidence` item must be the current revision of a workout the coach
   * may see. Otherwise the host answers `refused`. A coach whose grant covers
   * `add_coach_notes` may call it.
   */
  addNote(athleteId: string, note: HostNoteRequest, options?: HostWriteOptions): Promise<HostWriteResult>;
  /**
   * Add a training plan and its planned sessions as the calling coach.
   *
   * The host writes the coach as the author, links each session to the plan,
   * and marks it planned. The result lists the plan, then its sessions. A coach
   * whose grant covers `add_programming` may call it.
   */
  addProgram(athleteId: string, program: HostProgramRequest, options?: HostWriteOptions): Promise<HostWriteResult>;
  /**
   * Read one workout and the device recordings the coach may see.
   *
   * A coach whose grant covers `read_workout_details` may call it. The route
   * and position recordings also need `read_gps_routes`. The host leaves out
   * every part the coach may not see.
   */
  workout(athleteId: string, workoutId: string): Promise<HostWorkoutDetail>;
  /**
   * Read a device recording's current readings as a coach.
   *
   * A coach whose grant covers `read_workout_details` may call it. A recording
   * the coach may not see gets `permission_denied`.
   */
  recording(athleteId: string, recordingId: string): Promise<HostRecordingReadings>;
  /**
   * List the athlete's current injury and illness reports, oldest first.
   *
   * A coach whose grant covers `read_injury_illness_reports` may call it. The
   * host leaves out every part the coach may not see, so a field the full
   * record requires can be missing.
   */
  problemReports(athleteId: string): Promise<{ records: CurrentRecordT[] }>;
  /**
   * List the current goals, events, intensity references, training plans,
   * planned sessions, and saved calculation results the coach may see.
   *
   * A coach whose grant covers `read_training_setup` may call it. A saved
   * calculation shows only when the coach may see every input. The host leaves
   * out every part the coach may not see.
   */
  trainingSetup(athleteId: string): Promise<{ records: CurrentRecordT[] }>;
  /**
   * Add an intensity reference, an event, or an approval of a training plan or
   * planned session, as the calling coach.
   *
   * The host writes the coach as the author. An approval that names anything
   * else gets `refused`. A coach whose grant covers `add_programming` may call
   * it.
   */
  addProgramming(
    athleteId: string,
    programming: HostProgrammingRequest,
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
}

type CallBody = { json: unknown } | { bytes: Uint8Array; contentType: string } | undefined;

interface HostCall {
  method: "GET" | "POST" | "PUT" | "DELETE";
  path: string;
  query?: Record<string, string | number | undefined>;
  body?: CallBody;
  /** Present for a write: the key to send, or undefined to make one. */
  write?: HostWriteOptions;
}

/**
 * Connect to a host. The client sends nothing until the first method call.
 *
 * Give the host's address and the signed-in person's OAuth access token, the
 * short-lived key the host's sign-in gives an app. The host checks the token
 * and that person's grants on every request.
 *
 * Every write sends an `Idempotency-Key` header, the key that makes a retried
 * write safe. The client makes a random key unless you pass one in
 * {@link HostWriteOptions}. Two writes are never answered from memory, because
 * their answers carry one-time codes: `createGrantOffer` and
 * `createGuardianInvitation`. A repeat of either makes a new code.
 *
 * ```ts
 * const host = connectHost({ url: "https://records.example.org", token });
 * const { athletes } = await host.roster();
 * ```
 *
 * @throws TypeError when `url` does not start with `https://` or `http://`.
 */
export function connectHost(options: HostConnectionOptions): HostConnection {
  const url = String(options.url).replace(/\/+$/, "");
  if (!/^https?:\/\//i.test(url)) {
    throw new TypeError(`A host address starts with https:// or http://, got ${url}`);
  }
  const send = options.fetch ?? globalThis.fetch;
  const token = options.token;

  async function call(request: HostCall): Promise<Response> {
    const target = new URL(url + request.path);
    for (const [name, value] of Object.entries(request.query ?? {})) {
      if (value !== undefined) target.searchParams.set(name, String(value));
    }
    const key = request.write === undefined ? undefined : (request.write.idempotencyKey ?? newKey());
    const headers: Record<string, string> = {
      authorization: `Bearer ${typeof token === "function" ? await token() : token}`,
      accept: "application/json",
    };
    if (key !== undefined) headers["idempotency-key"] = key;
    let body: string | Uint8Array | undefined;
    if (request.body !== undefined && "json" in request.body) {
      headers["content-type"] = "application/json";
      body = JSON.stringify(request.body.json);
    } else if (request.body !== undefined) {
      headers["content-type"] = request.body.contentType;
      body = request.body.bytes;
    }
    const keyOption = key === undefined ? {} : { idempotencyKey: key };
    let response: Response;
    try {
      response = await send(target, { method: request.method, headers, ...(body === undefined ? {} : { body }) });
    } catch (cause) {
      throw new HostError(0, "unreachable", `No reply from ${url}: ${String(cause)}`, { ...keyOption, cause });
    }
    if (!response.ok) {
      throw await errorFrom(response, keyOption);
    }
    return response;
  }

  async function json<T>(request: HostCall): Promise<T> {
    return (await (await call(request)).json()) as T;
  }

  const athletePath = (athleteId: string, rest = "") => `/v1/athletes/${encodeURIComponent(athleteId)}${rest}`;
  const recordPath = (athleteId: string, recordId: string, rest = "") =>
    athletePath(athleteId, `/records/${encodeURIComponent(recordId)}${rest}`);

  return {
    url,
    capabilities: () => json({ method: "GET", path: "/v1/capabilities" }),
    me: () => json({ method: "GET", path: "/v1/me" }),

    createAthlete: (request = {}, options = {}) =>
      json({ method: "POST", path: "/v1/athletes", body: { json: request }, write: options }),
    listAthletes: () => json({ method: "GET", path: "/v1/athletes" }),
    athlete: (athleteId) => json({ method: "GET", path: athletePath(athleteId) }),
    putPackage: (athleteId, zip, options = {}) =>
      json({
        method: "PUT",
        path: athletePath(athleteId, "/package"),
        body: { bytes: zip, contentType: "application/zip" },
        write: options,
      }),
    exportPackage: async (athleteId) => {
      const response = await call({ method: "GET", path: athletePath(athleteId, "/export") });
      const manifestDigest = response.headers.get("x-manifest-digest");
      if (manifestDigest === null) {
        throw new HostError(response.status, "unexpected_response", "The export has no x-manifest-digest header");
      }
      return { bytes: new Uint8Array(await response.arrayBuffer()), manifestDigest };
    },
    exportChanges: async (athleteId, since) => {
      const response = await call({ method: "GET", path: athletePath(athleteId, "/export"), query: { since } });
      const manifestDigest = response.headers.get("x-manifest-digest");
      if (manifestDigest === null) {
        throw new HostError(response.status, "unexpected_response", "The export has no x-manifest-digest header");
      }
      return { bytes: new Uint8Array(await response.arrayBuffer()), manifestDigest };
    },
    mergeChanges: (athleteId, zip) =>
      json({ method: "POST", path: athletePath(athleteId, "/merge"), body: { bytes: zip, contentType: "application/zip" } }),
    startStagedWrite: (athleteId, records, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/staged-writes"), body: { json: { records } }, write: options }),
    stagedWrite: (athleteId, writeId) =>
      json({ method: "GET", path: athletePath(athleteId, `/staged-writes/${encodeURIComponent(writeId)}`) }),
    putReadingsPiece: (athleteId, writeId, recordIndex, piece, readings) =>
      json({
        method: "PUT",
        path: athletePath(athleteId, `/staged-writes/${encodeURIComponent(writeId)}/pieces/${recordIndex}/${piece}`),
        body: { json: readings },
      }),
    commitStagedWrite: (athleteId, writeId, options = {}) =>
      json({
        method: "POST",
        path: athletePath(athleteId, `/staged-writes/${encodeURIComponent(writeId)}/commit`),
        write: options,
      }),
    changes: (athleteId, since) =>
      json({ method: "GET", path: athletePath(athleteId, "/changes"), query: { since } }),
    listRecords: (athleteId, options = {}) =>
      json({
        method: "GET",
        path: athletePath(athleteId, "/records"),
        query: { record_type: options.record_type, limit: options.limit },
      }),
    getRecord: (athleteId, recordId) => json({ method: "GET", path: recordPath(athleteId, recordId) }),
    createRecord: (athleteId, record, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/records"), body: { json: record }, write: options }),
    correctRecord: (athleteId, recordId, correction, options = {}) =>
      json({
        method: "POST",
        path: recordPath(athleteId, recordId, "/corrections"),
        body: { json: correction },
        write: options,
      }),
    deleteRecord: (athleteId, recordId, deletion, options = {}) =>
      json({
        method: "POST",
        path: recordPath(athleteId, recordId, "/deletion"),
        body: { json: deletion },
        write: options,
      }),
    eraseRecord: (athleteId, recordId, erasure, options = {}) =>
      json({
        method: "POST",
        path: recordPath(athleteId, recordId, "/erasure"),
        body: { json: erasure },
        write: options,
      }),
    upload: (athleteId, bytes, options = {}) =>
      json({
        method: "POST",
        path: athletePath(athleteId, "/uploads"),
        body: { bytes, contentType: "application/octet-stream" },
        write: options,
      }),
    downloadAttachment: async (athleteId, attachmentRecordId) => {
      const response = await call({
        method: "GET",
        path: athletePath(athleteId, `/attachments/${encodeURIComponent(attachmentRecordId)}`),
      });
      return { bytes: new Uint8Array(await response.arrayBuffer()), mediaType: response.headers.get("content-type") };
    },

    createGrantOffer: (athleteId, offer, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/grant-offers"), body: { json: offer }, write: options }),
    listGrants: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/grants") }),
    revokeGrant: (athleteId, grantId, options = {}) =>
      json({
        method: "DELETE",
        path: athletePath(athleteId, `/grants/${encodeURIComponent(grantId)}`),
        write: options,
      }),

    narrowGrant: (athleteId, grantId, permissions, options = {}) =>
      json({
        method: "PUT",
        path: athletePath(athleteId, `/grants/${encodeURIComponent(grantId)}/permissions`),
        body: { json: { permissions } },
        write: options,
      }),

    listApps: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/apps") }),
    disconnectApp: (athleteId, clientId, options = {}) =>
      json({ method: "DELETE", path: athletePath(athleteId, `/apps/${encodeURIComponent(clientId)}`), write: options }),
    connectApp: (athleteId, clientId, options = {}) =>
      json({ method: "PUT", path: athletePath(athleteId, `/apps/${encodeURIComponent(clientId)}`), write: options }),
    requestAppAccess: (athleteId, access, options = {}) =>
      json({ method: "PUT", path: athletePath(athleteId, "/app-request"), body: { json: { access } }, write: options }),
    approveApp: (athleteId, clientId, approval, options = {}) =>
      json({
        method: "PUT",
        path: athletePath(athleteId, `/apps/${encodeURIComponent(clientId)}/access`),
        body: { json: approval },
        write: options,
      }),
    makeMainApp: (athleteId, clientId, options = {}) =>
      json({
        method: "PUT",
        path: athletePath(athleteId, `/apps/${encodeURIComponent(clientId)}/main`),
        write: options,
      }),
    removeMainApp: (athleteId, clientId, options = {}) =>
      json({
        method: "DELETE",
        path: athletePath(athleteId, `/apps/${encodeURIComponent(clientId)}/main`),
        write: options,
      }),

    setGrantAccess: (athleteId, grantId, change, options = {}) =>
      json({
        method: "PUT",
        path: athletePath(athleteId, `/grants/${encodeURIComponent(grantId)}/access`),
        body: { json: change },
        write: options,
      }),
    createServiceGrant: (athleteId, grant, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/service-grants"), body: { json: grant }, write: options }),
    listServiceGrants: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/service-grants") }),
    accessReview: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/access-review") }),
    completeAccessReview: (athleteId, removals = {}, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/access-review"), body: { json: removals }, write: options }),
    accessLog: (athleteId, options = {}) =>
      json({ method: "GET", path: athletePath(athleteId, "/access-log"), query: { from: options.from, to: options.to } }),
    notices: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/notices") }),
    createGuardianInvitation: (athleteId, invitation, options = {}) =>
      json({
        method: "POST",
        path: athletePath(athleteId, "/guardian-invitations"),
        body: { json: invitation },
        write: options,
      }),
    acceptGuardianInvitation: (code, options = {}) =>
      json({ method: "POST", path: "/v1/guardian-invitations/accept", body: { json: { code } }, write: options }),
    guardians: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/guardians") }),

    myAccess: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/access") }),
    freshness: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/freshness") }),
    sharedRecords: (athleteId, options = {}) =>
      json({
        method: "GET",
        path: athletePath(athleteId, "/shared/records"),
        query: { record_type: options.record_type, limit: options.limit, after: options.after },
      }),
    sharedRecord: (athleteId, recordId) =>
      json({ method: "GET", path: athletePath(athleteId, `/shared/records/${encodeURIComponent(recordId)}`) }),
    sharedRecording: (athleteId, recordingId) =>
      json({ method: "GET", path: athletePath(athleteId, `/shared/recordings/${encodeURIComponent(recordingId)}`) }),
    addSharedRecord: (athleteId, record, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/shared/records"), body: { json: record }, write: options }),
    changeSharedRecord: (athleteId, recordId, change, options = {}) =>
      json({
        method: "POST",
        path: athletePath(athleteId, `/shared/records/${encodeURIComponent(recordId)}/corrections`),
        body: { json: change },
        write: options,
      }),
    withdrawSharedRecord: (athleteId, recordId, withdrawal, options = {}) =>
      json({
        method: "POST",
        path: athletePath(athleteId, `/shared/records/${encodeURIComponent(recordId)}/withdrawal`),
        body: { json: withdrawal },
        write: options,
      }),
    deleteSharedRecord: (athleteId, recordId, deletion, options = {}) =>
      json({
        method: "POST",
        path: athletePath(athleteId, `/shared/records/${encodeURIComponent(recordId)}/deletion`),
        body: { json: deletion },
        write: options,
      }),
    setConnectionStatus: (athleteId, provider, status, options = {}) =>
      json({
        method: "PUT",
        path: athletePath(athleteId, `/connections/${encodeURIComponent(provider)}`),
        body: { json: status },
        write: options,
      }),

    acceptGrantOffer: (code, options = {}) =>
      json({ method: "POST", path: "/v1/grant-offers/accept", body: { json: { code } }, write: options }),
    roster: () => json({ method: "GET", path: "/v1/roster" }),
    workouts: (athleteId, options = {}) =>
      json({
        method: "GET",
        path: athletePath(athleteId, "/workouts"),
        query: { limit: options.limit, after: options.after },
      }),
    addNote: (athleteId, note, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/notes"), body: { json: note }, write: options }),
    addProgram: (athleteId, program, options = {}) =>
      json({ method: "POST", path: athletePath(athleteId, "/programs"), body: { json: program }, write: options }),
    workout: (athleteId, workoutId) =>
      json({ method: "GET", path: athletePath(athleteId, `/workouts/${encodeURIComponent(workoutId)}`) }),
    recording: (athleteId, recordingId) =>
      json({ method: "GET", path: athletePath(athleteId, `/recordings/${encodeURIComponent(recordingId)}`) }),
    problemReports: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/problem-reports") }),
    trainingSetup: (athleteId) => json({ method: "GET", path: athletePath(athleteId, "/training-setup") }),
    addProgramming: (athleteId, programming, options = {}) =>
      json({
        method: "POST",
        path: athletePath(athleteId, "/programming"),
        body: { json: programming },
        write: options,
      }),
  };
}

function newKey(): string {
  return globalThis.crypto.randomUUID();
}

const CODES: ReadonlySet<string> = new Set<HostErrorCode>([
  "sign_in_required",
  "permission_denied",
  "app_disconnected",
  "app_limited",
  "guardian_control",
  "not_found",
  "stale",
  "request_conflict",
  "host_moving",
  "limit_reached",
  "invalid",
  "refused",
  "internal",
]);

/** The HostError for a reply that is not a success. */
async function errorFrom(response: Response, options: { idempotencyKey?: string }): Promise<HostError> {
  const text = await response.text().catch(() => "");
  try {
    const parsed = JSON.parse(text) as { error?: { code?: unknown; message?: unknown } };
    const code = parsed.error?.code;
    const message = parsed.error?.message;
    if (typeof code === "string" && CODES.has(code) && typeof message === "string") {
      return new HostError(response.status, code as HostErrorCode, message, options);
    }
  } catch {
    // Not JSON: reported below.
  }
  const detail = text.trim().slice(0, 200);
  return new HostError(
    response.status,
    "unexpected_response",
    `The host answered ${response.status}${detail === "" ? "" : `: ${detail}`}`,
    options,
  );
}
