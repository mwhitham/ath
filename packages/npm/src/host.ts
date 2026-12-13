/**
 * A connection to an Athletic Standard host (`ath-host`), API version 1 (D266).
 *
 * The caller names the host's address and gives an OAuth access token for the
 * signed-in person. The host checks the token and that person's grants on
 * every request. This client never receives database credentials. It is
 * separate from the local client: database URLs given to `openDatabase` are
 * still refused, as REMOTE-TARGETS.md describes.
 *
 * Every write sends an `Idempotency-Key` header. When the caller gives no key,
 * the client makes a random one. A retry of the same write must send the same
 * key with the same body; the host then returns the first result and writes
 * nothing new. A thrown `HostError` from a write carries the key it used.
 */
import type { CurrentRecordT, RecordRevisionT, RecordTypeT } from "./schema.js";

/**
 * The seven coach permissions of 3.0.0 (D315). From 3.2.0 each converts to data
 * categories with the same reach, and offers still accept them (D348).
 */
export type HostPermission =
  | "read_workout_summaries"
  | "read_workout_details"
  | "read_gps_routes"
  | "read_injury_illness_reports"
  | "read_training_setup"
  | "add_coach_notes"
  | "add_programming";

/** The stable error codes of host API version 1. */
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
 * An error from the host, or from reaching it.
 *
 * `status` is the HTTP status. `code` is one of the host's stable codes, or
 * `unreachable` (status 0) when no reply arrived, or `unexpected_response`
 * when the reply was not a host API error.
 */
export class HostError extends Error {
  readonly status: number;
  readonly code: HostErrorCode | "unreachable" | "unexpected_response";
  /** The key a write sent. Retry the same write with this key. */
  readonly idempotencyKey: string | undefined;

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

export interface HostConnectionOptions {
  /** The host's address, such as `https://records.example.org`. */
  url: string | URL;
  /**
   * The signed-in person's access token, or a function that returns a current
   * one. The function runs before every request, so it can refresh the token.
   */
  token: string | (() => string | Promise<string>);
  /** The fetch function to use. The default is the global `fetch`. */
  fetch?: typeof fetch;
}

/** Options for every write. */
export interface HostWriteOptions {
  /** 1 to 200 characters. Reuse it to retry the same write safely. */
  idempotencyKey?: string;
}

/** How much of a category a permission shows (D339). Each level includes the ones before it. */
export type HostDetailLevel = "status" | "summary" | "detail";

/** What a recipient may do with a category. */
export type HostOperation = "read" | "add" | "change" | "delete";

/**
 * One data category in a permission (D339).
 * `docs/reference/format/data-categories.mdx` lists every category. A window
 * without dates covers all history.
 */
export interface HostCategoryPermission {
  category: string;
  detail: HostDetailLevel;
  operations: HostOperation[];
  window_start?: string;
  window_end?: string;
  ends_at?: string;
}

export interface HostCapabilities {
  api_version: number;
  athleticstandard_version: string;
  storage: "directory" | "libsql";
  permissions: HostPermission[];
  /** Who runs the host and its storage (D264). Show it before connecting. */
  operator_disclosure: string;
  open_enrollment: boolean;
  /** Every data category (from 3.2.0). */
  categories?: string[];
  /** The age at which a guardian's control passes to the athlete (from 3.2.0). */
  guardian_age?: number;
}

export interface HostMe {
  principal_id: string;
  /** The app the token was issued to. Grants name this app. */
  client_id: string;
  /** The opaque ID the host writes into this person's coach notes (D255). */
  coach_id: string;
  /** The athletes this person owns. */
  athletes: string[];
}

export interface HostAthlete {
  athlete_id: string;
  display_name: string | null;
  state: string;
}

export interface HostAthleteSummary {
  athlete_id: string;
  role: "owner" | "app" | "coach" | "service" | "guardian";
  state: string;
  operator_disclosure: string;
  /** Present for the owner through a main app only. */
  database_revision?: number;
  /** When the yearly access review is due (D345). Owner only. */
  access_review_due_at?: string;
}

export interface HostCreatedAthlete {
  athlete_id: string;
  database_revision: number;
  operator_disclosure: string;
}

/** The result of a write: the new database revision and each record written. */
export interface HostWriteResult {
  database_revision: number;
  records: Array<{ record_id: string; revision: number }>;
}

export interface HostExport {
  /** The complete package as a zip. */
  bytes: Uint8Array;
  /** The SHA-256 of the package manifest, in hexadecimal (D263). */
  manifestDigest: string;
}

export interface HostChange {
  database_revision: number;
  record_id: string;
  record_revision: number | null;
  kind: string;
}

export interface HostChanges {
  from: number;
  to: number;
  /** False when the log no longer reaches back to `from`. Download a full export then. */
  complete: boolean;
  changes: HostChange[];
}

export interface HostNewRecord {
  record_type: RecordTypeT;
  data: Record<string, unknown>;
  record_id?: string;
  /** Upload IDs from `upload`. The host links them to this record. */
  attachments?: string[];
}

export interface HostUpload {
  upload_id: string;
  byte_count: number;
  sha256: string;
  media_type: string;
}

export interface HostAttachment {
  bytes: Uint8Array;
  mediaType: string | null;
}

export interface HostGrantOfferRequest {
  /** 3.0.0 names; each converts to categories with the same reach (D348). */
  permissions?: HostPermission[];
  /** What the coach may see and do, by data category (D339). */
  access?: HostCategoryPermission[];
  ends_at?: string;
  /** Every restricted category in `access`, confirmed by the athlete (D345). */
  confirm_restricted?: string[];
  /** Start from another coach's grant (D339). */
  copy_from_grant?: string;
  /** The app the coach must use to accept the offer. */
  client_id: string;
  coach_label?: string;
  /** How long the code works, from 60 seconds to 30 days. The default is 7 days. */
  valid_seconds?: number;
}

export interface HostGrantOffer {
  /** Give this code to the coach. It works once. */
  code: string;
  expires_at: string;
  /** The 3.0.0 names whose reach the offer fully holds. */
  permissions: HostPermission[];
  client_id: string;
  access?: HostCategoryPermission[];
  ends_at?: string;
}

export interface HostGrant {
  grant_id: string;
  resource_id: string;
  coach_principal_id: string;
  client_id: string;
  /** The 3.0.0 names whose reach the grant fully holds. */
  permissions: HostPermission[];
  coach_label: string | null;
  created_at: string;
  revoked_at: string | null;
  recipient_kind?: "person" | "app" | "service";
  access?: HostCategoryPermission[];
  ends_at?: string;
  /** For a service grant: the providers the service fetches (D344). */
  providers?: string[];
  single_athlete?: boolean;
}

/** An app the athlete has used with one record (D270, D343). */
export interface HostApp {
  client_id: string;
  state: "connected" | "disconnected";
  connected_at: string;
  last_used_at: string;
  disconnected_at: string | null;
  /** True for the app the request came from. */
  this_app: boolean;
  /** A main app has the whole record. */
  main?: boolean;
  access?: HostCategoryPermission[];
  requested?: HostCategoryPermission[];
  requested_at?: string;
  approved_at?: string;
}

export interface HostRosterEntry {
  athlete_id: string;
  display_name: string | null;
  permissions: HostPermission[];
  grant_id: string;
  access?: HostCategoryPermission[];
  ends_at?: string;
}

/** What the caller may see and do with one record. */
export interface HostMyAccess {
  role: "owner" | "app" | "coach" | "service" | "guardian";
  recipient_kind?: "person" | "app" | "service";
  full: boolean;
  permissions: HostCategoryPermission[];
  ends_at?: string;
}

/** When each category last arrived, and how each provider connection stands (D339). */
export interface HostFreshness {
  categories: Array<{ category: string; last_arrived_at: string | null }>;
  connections: Array<{
    provider: string;
    state: "working" | "needs_reconnecting" | "failing";
    reason: string | null;
    updated_at: string;
  }>;
}

/**
 * Records as the caller may see them (D340). A part the caller may not see is
 * left out, so a field the full record requires can be missing.
 */
export interface HostSharedRecordList {
  records: Array<Record<string, unknown>>;
  next: string | null;
}

export interface HostSharedRecord {
  record: Record<string, unknown>;
  revisions: Array<Record<string, unknown>>;
}

export interface HostServiceGrantRequest {
  client_id: string;
  access: HostCategoryPermission[];
  providers: string[];
  single_athlete?: boolean;
  label?: string;
}

export interface HostAccessReview {
  due_at: string;
  reviewed_at: string | null;
  grants: HostGrant[];
  apps: HostApp[];
}

export interface HostAccessLog {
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

export interface HostNotice {
  notice_id: string;
  kind: string;
  actor: string;
  record_id: string | null;
  revision: number | null;
  detail: string;
  created_at: string;
}

export interface HostGuardian {
  athlete_id: string;
  guardian_principal_id: string;
  control_passes_on: string;
  created_at: string;
  ended_at: string | null;
}

/** A workout as the read grant shows it. Nothing else from the workout is sent. */
export interface HostWorkoutSummary {
  record_id: string;
  revision: number;
  start_at: string;
  end_at: string;
  activity_type: string | null;
}

export interface HostWorkoutPage {
  workouts: HostWorkoutSummary[];
  /** Pass this as `after` to read the next page. Null on the last page. */
  next: string | null;
}

export interface HostNoteRequest {
  note: string;
  title?: string;
  applies_from?: string;
  applies_to?: string;
  /** Current workout revisions the coach can read. */
  evidence?: Array<{ record_id: string; revision: number }>;
}

export interface HostProgramRequest {
  /** A training plan without `authorship`. The host writes the coach as author. */
  plan: Record<string, unknown>;
  /** Planned sessions. The host links each to the plan and marks it planned. */
  sessions?: Array<Record<string, unknown>>;
}

/** One method for each operation of host API version 1. */
/** One record of a staged write. A device recording names its `piece_count`. */
export interface HostStagedRecord {
  record_type: RecordTypeT;
  data: Record<string, unknown>;
  record_id?: string;
  piece_count?: number;
}

/** A staged write and the pieces it has received (#62). */
export interface HostStagedWrite {
  write_id: string;
  record_count: number;
  pieces: Array<{ record_index: number; piece: number }>;
  expires_at: string;
}

/** One piece of a recording's readings. A position value is `[latitude, longitude]`. */
export interface HostReadingsPiece {
  offsets_ms: number[];
  values: Array<number | [number, number]>;
  durations_ms?: number[];
}

/** What `POST /merge` did (D313). */
export interface HostMergeResult {
  /** The database revision before the merge. */
  from_revision: number;
  database_revision: number;
  added: number;
  changed: number;
  deleted: string[];
  erased: string[];
}

export interface HostRecordingSummary {
  record_id: string;
  revision: number;
  quantity: string;
  unit: string;
  start_at: string;
  end_at: string;
  reading_count: number;
}

/** A workout and its recordings, under `read_workout_details`. */
export interface HostWorkoutDetail {
  record: CurrentRecordT;
  recordings: HostRecordingSummary[];
}

/** A recording's readings: offsets in milliseconds from `start_at`, and values. */
export interface HostRecordingReadings {
  record_id: string;
  revision: number;
  start_at: string;
  offsets_ms: number[];
  values: Array<number | [number, number]>;
}

/** A threshold, an event, or an approval of plans a coach adds. */
export interface HostProgrammingRequest {
  record_type: "intensity_reference" | "event" | "approval";
  data: Record<string, unknown>;
}

export interface HostConnection {
  /** The host's address, without a trailing slash. */
  readonly url: string;

  capabilities(): Promise<HostCapabilities>;
  me(): Promise<HostMe>;

  // The owner's record.
  createAthlete(
    request?: { display_name?: string; invitation?: string },
    options?: HostWriteOptions,
  ): Promise<HostCreatedAthlete>;
  listAthletes(): Promise<{ athletes: HostAthlete[] }>;
  athlete(athleteId: string): Promise<HostAthleteSummary>;
  /** Restore a complete package, as a zip, into the athlete's empty record. */
  putPackage(athleteId: string, zip: Uint8Array, options?: HostWriteOptions): Promise<{ database_revision: number }>;
  exportPackage(athleteId: string): Promise<HostExport>;
  /** The partial package of the records changed after `since`, for a sync (D313). */
  exportChanges(athleteId: string, since: number): Promise<HostExport>;
  /** Merge a partial package of the owner's changes from another copy (D313). */
  mergeChanges(athleteId: string, zip: Uint8Array): Promise<HostMergeResult>;
  /** Start a large write sent in pieces (#62). Nothing is in the record until the commit. */
  startStagedWrite(
    athleteId: string,
    records: HostStagedRecord[],
    options?: HostWriteOptions,
  ): Promise<HostStagedWrite>;
  stagedWrite(athleteId: string, writeId: string): Promise<HostStagedWrite>;
  /** Send one piece. Sending the same piece again changes nothing. */
  putReadingsPiece(
    athleteId: string,
    writeId: string,
    recordIndex: number,
    piece: number,
    readings: HostReadingsPiece,
  ): Promise<HostStagedWrite>;
  /** Write every record and its readings in one change. A repeat with the same key gets the first answer. */
  commitStagedWrite(athleteId: string, writeId: string, options?: HostWriteOptions): Promise<HostWriteResult>;
  changes(athleteId: string, since: number): Promise<HostChanges>;
  listRecords(
    athleteId: string,
    options?: { record_type?: RecordTypeT; limit?: number },
  ): Promise<{ records: CurrentRecordT[] }>;
  getRecord(athleteId: string, recordId: string): Promise<{ record: CurrentRecordT; revisions: RecordRevisionT[] }>;
  createRecord(athleteId: string, record: HostNewRecord, options?: HostWriteOptions): Promise<HostWriteResult>;
  correctRecord(
    athleteId: string,
    recordId: string,
    correction: { expected_revision: number; data: Record<string, unknown> },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  deleteRecord(
    athleteId: string,
    recordId: string,
    deletion: { expected_revision: number },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /** Remove a record and every record that depends on it, permanently. */
  eraseRecord(
    athleteId: string,
    recordId: string,
    erasure: { expected_revision: number; reason_code: string },
    options?: HostWriteOptions,
  ): Promise<{ database_revision: number }>;
  /** Stage a PNG, JPEG, WebP, or PDF file for `createRecord`'s `attachments`. */
  upload(athleteId: string, bytes: Uint8Array, options?: HostWriteOptions): Promise<HostUpload>;
  downloadAttachment(athleteId: string, attachmentRecordId: string): Promise<HostAttachment>;

  // The owner's grants (D262).
  createGrantOffer(
    athleteId: string,
    offer: HostGrantOfferRequest,
    options?: HostWriteOptions,
  ): Promise<HostGrantOffer>;
  listGrants(athleteId: string): Promise<{ grants: HostGrant[] }>;
  revokeGrant(
    athleteId: string,
    grantId: string,
    options?: HostWriteOptions,
  ): Promise<{ revoked: string; access_epoch: number }>;
  /** Keep only these permissions of a grant. Adding one needs a new offer. */
  narrowGrant(
    athleteId: string,
    grantId: string,
    permissions: HostPermission[],
    options?: HostWriteOptions,
  ): Promise<{ grant: HostGrant; access_epoch: number }>;

  // The owner's apps (D270). An app connects on its first use with a record.
  listApps(athleteId: string): Promise<{ apps: HostApp[] }>;
  /**
   * Disconnect an app from the record. Its next request is refused with
   * `app_disconnected`. Another app must stay connected.
   */
  disconnectApp(
    athleteId: string,
    clientId: string,
    options?: HostWriteOptions,
  ): Promise<{ app: HostApp; access_epoch: number }>;
  /** Connect a disconnected app again. Call this from an app that is still connected. */
  connectApp(athleteId: string, clientId: string, options?: HostWriteOptions): Promise<{ app: HostApp }>;
  /** The calling app asks for categories; the athlete approves them from a main app (D343). */
  requestAppAccess(athleteId: string, access: HostCategoryPermission[], options?: HostWriteOptions): Promise<HostApp>;
  /** Approve, or trim, what an app may see and do. */
  approveApp(
    athleteId: string,
    clientId: string,
    approval: { access: HostCategoryPermission[]; confirm_restricted?: string[] },
    options?: HostWriteOptions,
  ): Promise<HostApp>;
  /** Make an app a main app, with the whole record. */
  makeMainApp(athleteId: string, clientId: string, options?: HostWriteOptions): Promise<HostApp>;
  /** Remove the main-app mark. The last connected main app keeps it. */
  removeMainApp(athleteId: string, clientId: string, options?: HostWriteOptions): Promise<HostApp>;

  // Access in the 3.2.0 shape (D339–D348).
  /** Narrow a grant. Nothing may widen; a wider grant needs a new offer. */
  setGrantAccess(
    athleteId: string,
    grantId: string,
    change: { access: HostCategoryPermission[]; ends_at?: string },
    options?: HostWriteOptions,
  ): Promise<{ grant: HostGrant; access_epoch: number }>;
  createServiceGrant(athleteId: string, grant: HostServiceGrantRequest, options?: HostWriteOptions): Promise<HostGrant>;
  listServiceGrants(athleteId: string): Promise<{ grants: HostGrant[] }>;
  accessReview(athleteId: string): Promise<HostAccessReview>;
  completeAccessReview(
    athleteId: string,
    removals?: { revoke_grants?: string[]; disconnect_apps?: string[] },
    options?: HostWriteOptions,
  ): Promise<HostAccessReview>;
  accessLog(athleteId: string, options?: { from?: string; to?: string }): Promise<HostAccessLog>;
  notices(athleteId: string): Promise<{ notices: HostNotice[] }>;
  createGuardianInvitation(
    athleteId: string,
    invitation: { birth_date: string; valid_seconds?: number },
    options?: HostWriteOptions,
  ): Promise<{ code: string; expires_at: string; control_passes_on: string }>;
  acceptGuardianInvitation(code: string, options?: HostWriteOptions): Promise<HostGuardian>;
  guardians(athleteId: string): Promise<{ guardians: HostGuardian[] }>;

  // Any recipient: the owner through any app, a coach, or a service (D340).
  myAccess(athleteId: string): Promise<HostMyAccess>;
  freshness(athleteId: string): Promise<HostFreshness>;
  sharedRecords(
    athleteId: string,
    options?: { record_type?: RecordTypeT; limit?: number; after?: string },
  ): Promise<HostSharedRecordList>;
  sharedRecord(athleteId: string, recordId: string): Promise<HostSharedRecord>;
  sharedRecording(athleteId: string, recordingId: string): Promise<HostRecordingReadings>;
  addSharedRecord(
    athleteId: string,
    record: { record_type: RecordTypeT; data: Record<string, unknown>; record_id?: string; tool_version?: string },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  changeSharedRecord(
    athleteId: string,
    recordId: string,
    change: { expected_revision: number; data: Record<string, unknown>; tool_version?: string },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /** A coach withdraws a record they wrote. Every version is kept. */
  withdrawSharedRecord(
    athleteId: string,
    recordId: string,
    withdrawal: { expected_revision: number },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  deleteSharedRecord(
    athleteId: string,
    recordId: string,
    deletion: { expected_revision: number; tool_version?: string },
    options?: HostWriteOptions,
  ): Promise<HostWriteResult>;
  /** A service says how one provider connection stands (D344). */
  setConnectionStatus(
    athleteId: string,
    provider: string,
    status: { state: "working" | "needs_reconnecting" | "failing"; reason?: string },
    options?: HostWriteOptions,
  ): Promise<{ provider: string; state: string; reason: string | null; updated_at: string }>;

  // A coach.
  /** Accept an athlete's offer. The token must be issued to the app the offer names. */
  acceptGrantOffer(code: string, options?: HostWriteOptions): Promise<{ grant: HostGrant }>;
  roster(): Promise<{ athletes: HostRosterEntry[] }>;
  workouts(athleteId: string, options?: { limit?: number; after?: string }): Promise<HostWorkoutPage>;
  addNote(athleteId: string, note: HostNoteRequest, options?: HostWriteOptions): Promise<HostWriteResult>;
  addProgram(athleteId: string, program: HostProgramRequest, options?: HostWriteOptions): Promise<HostWriteResult>;
  /** Under `read_workout_details`; without `read_gps_routes` the route and position recordings are left out. */
  workout(athleteId: string, workoutId: string): Promise<HostWorkoutDetail>;
  recording(athleteId: string, recordingId: string): Promise<HostRecordingReadings>;
  /** Injury and illness reports, under `read_injury_illness_reports`. */
  problemReports(athleteId: string): Promise<{ records: CurrentRecordT[] }>;
  /** Goals, events, thresholds, plans, sessions, and saved results, under `read_training_setup`. */
  trainingSetup(athleteId: string): Promise<{ records: CurrentRecordT[] }>;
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
 * Connect to a host. Nothing is sent until the first call.
 *
 * ```ts
 * const host = connectHost({ url: "https://records.example.org", token });
 * const { athletes } = await host.roster();
 * ```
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
