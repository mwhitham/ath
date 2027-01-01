//! The request and response bodies of host API version 1 (D266).
//!
//! Each body is one Rust type with its published shape, declared with the library's
//! `model_object!`. The handlers read and write these types, and the API description
//! in `schema/<version>/host-api.json` is generated from the same shapes, so the two cannot
//! drift apart. Request bodies are checked against their shape before they are read.

use athleticstandard::access::{Category, CategoryPermission, RecipientKind};
use athleticstandard::model::schema::{
    any_string, array_of, boolean, json_value, leak, nonnegative_int, positive_int, string, text, Check, Kind, Schema,
    SchemaRef, Shape,
};
use athleticstandard::model::{
    calendar_date, current_record_schema, record_id, record_revision_schema, utc_timestamp, ErasureReasonCode,
    RecordType,
};
use athleticstandard::{model_enum, model_object};
use serde_json::Value;

use crate::directory::{valid_resource_id, AppConnection, Grant};

model_enum! {
    /// The seven coach permissions of 3.0.0 (D315). From 3.2.0 each converts to
    /// data categories with the same reach (D339, D348); offers still accept them.
    pub enum Permission {
        ReadWorkoutSummaries = "read_workout_summaries",
        /// A workout's data and its recordings, without GPS routes.
        ReadWorkoutDetails = "read_workout_details",
        /// GPS routes: a workout's `route` and its position recordings.
        ReadGpsRoutes = "read_gps_routes",
        ReadInjuryIllnessReports = "read_injury_illness_reports",
        /// Goals, events, intensity references, plans, planned sessions, and saved calculations.
        ReadTrainingSetup = "read_training_setup",
        AddCoachNotes = "add_coach_notes",
        /// Plans and sessions, intensity references, events, and approvals of plans.
        AddProgramming = "add_programming",
    }
}

fn nullable(inner: SchemaRef) -> SchemaRef {
    leak(Schema::new(Kind::Nullable(inner)))
}

fn one_of(values: &'static [&'static str]) -> SchemaRef {
    leak(Schema::new(Kind::Enum(values)))
}

fn described(schema: Schema, description: &'static str) -> SchemaRef {
    leak(schema.describe(description))
}

/// An athlete ID this host issued.
pub fn athlete_id() -> SchemaRef {
    static SCHEMA: std::sync::LazyLock<Schema> = std::sync::LazyLock::new(|| {
        string()
            .check(Check::Pattern {
                source: "^ath_[0-9a-f]{32}$",
                test: valid_resource_id,
                message: "an athlete ID this host issued",
            })
            .describe("An athlete ID: `ath_` and 32 lowercase hexadecimal digits")
    });
    &SCHEMA
}

/// Any JSON object. Record data is checked by the library after the request is read.
pub fn json_object() -> SchemaRef {
    static SCHEMA: std::sync::LazyLock<Schema> =
        std::sync::LazyLock::new(|| Schema::new(Kind::Record { key: any_string(), value: json_value() }));
    &SCHEMA
}

fn record_data(description: &'static str) -> SchemaRef {
    leak(Schema::new(Kind::Record { key: any_string(), value: json_value() }).describe(description))
}

/// A record as a recipient may see it: every part the recipient may not see is
/// left out, so a field the full record requires can be missing (D340).
pub fn filtered_record() -> SchemaRef {
    record_data("A record as the caller may see it. Every part the caller may not see is left out, so a field the full record requires can be missing (D340)")
}

fn revision() -> SchemaRef {
    described(
        Schema::new(Kind::Number { integer: true }).check(Check::Minimum { value: 1.0, inclusive: true }),
        "A record revision, from 1",
    )
}

fn count() -> SchemaRef {
    nonnegative_int()
}

fn sha256() -> SchemaRef {
    described(string(), "A SHA-256 digest as 64 lowercase hexadecimal digits")
}

const STATES: &[&str] = &["active", "frozen", "staged"];
const CHANGE_KINDS: &[&str] = &["revision", "deletion", "erasure"];
const STORAGE: &[&str] = &["directory", "libsql"];
const ROLES: &[&str] = &["owner", "coach", "app", "service", "guardian"];
const APP_STATES: &[&str] = &["connected", "disconnected"];
const CONNECTION_STATES: &[&str] = &["working", "needs_reconnecting", "failing"];
/// Every stable error code of version 1.
pub const ERROR_CODES: &[&str] = &[
    "rate_limited",
    "sign_in_required",
    "permission_denied",
    "app_disconnected",
    "not_found",
    "stale",
    "request_conflict",
    "host_moving",
    "app_limited",
    "guardian_control",
    "limit_reached",
    "invalid",
    "refused",
    "internal",
];

// ---- Requests -------------------------------------------------------------------------

model_object! {
    /// `POST /v1/athletes`. An empty body is allowed.
    pub struct NewAthleteRequest {
        display_name?: String,
        /// An unused athlete invitation, needed when the host has no open enrollment.
        invitation?: String,
        /// A record arriving by a move. It is created staged (D267).
        incoming?: bool,
    }
}

model_object! {
    pub struct CreateRecordRequest {
        record_type: RecordType,
        data: Value = record_data("The record's data, in the shape the package schema gives for `record_type`"),
        record_id?: String = record_id(),
        attachments?: Vec<String> = array_of(described(string(), "An `upload_id` from the uploads route")),
    }
}

model_object! {
    pub struct CorrectionRequest {
        expected_revision: u64 = revision(),
        data: Value = record_data("The complete new data, in the shape the package schema gives for the record's type"),
    }
}

model_object! {
    pub struct DeletionRequest {
        expected_revision: u64 = revision(),
    }
}

model_object! {
    pub struct ErasureRequest {
        expected_revision: u64 = revision(),
        reason_code: ErasureReasonCode,
    }
}

model_object! {
    /// `POST /v1/athletes/{id}/grant-offers`. Give `access` in the 3.2.0 shape, or
    /// `permissions` with 3.0.0 names, which convert with the same reach (D348).
    pub struct GrantOfferRequest {
        /// 3.0.0 permission names. Each converts to data categories.
        permissions?: Vec<Permission>,
        /// What the coach may see and do, by data category (D339).
        access?: Vec<CategoryPermission>,
        /// When the grant ends. A private category needs its own end date too.
        ends_at?: String = utc_timestamp(),
        /// Every restricted category in `access`, confirmed by the athlete (D345).
        confirm_restricted?: Vec<Category>,
        /// Start from another coach's grant: its access is copied, then `access`
        /// is added. The athlete confirms the copy by making the offer (D339).
        copy_from_grant?: String,
        client_id: String = described(string().check(Check::MinLength(1)), "The app the coach must use to accept the offer"),
        coach_label?: String,
        valid_seconds?: i64 = described(
            Schema::new(Kind::Number { integer: true }),
            "How long the code works, from 60 seconds to 30 days. The default is 7 days",
        ),
    }
}

model_object! {
    pub struct AcceptOfferRequest {
        code: String,
    }
}

model_object! {
    pub struct Evidence {
        record_id: String = record_id(),
        revision: u64 = revision(),
    }
}

model_object! {
    pub struct NoteRequest {
        note: String,
        title?: String,
        applies_from?: String,
        applies_to?: String,
        evidence?: Vec<Evidence>,
    }
}

model_object! {
    pub struct ProgramRequest {
        plan: Value = record_data("Training plan data, without `authorship`"),
        sessions?: Vec<Value> = array_of(record_data(
            "Planned session data, without `authorship`, `training_plan_id`, `completion_status`, or `completed_workout_session_id`",
        )),
    }
}

model_object! {
    /// `POST /v1/athletes/{id}/programming`: one intensity reference, event, or
    /// approval of a plan or planned session, without `authorship` (D315).
    pub struct ProgrammingRequest {
        record_type: String = one_of(PROGRAMMING_TYPES),
        data: Value = record_data("The record's data, without `authorship`"),
    }
}

/// The record types `add_programming` adds besides plans and sessions.
pub const PROGRAMMING_TYPES: &[&str] = &["intensity_reference", "event", "approval"];

model_object! {
    /// One record of a staged write: as in `POST /v1/athletes/{id}/records`. A
    /// device recording's blocks and counts are filled from its pieces.
    pub struct StagedRecord {
        record_type: RecordType,
        data: Value = record_data("The record's data. A device recording gives `reading_count` 0 and an empty `blocks` list; its readings follow in pieces"),
        record_id?: String = record_id(),
        /// How many pieces of readings follow: required for a device
        /// recording, and only for one. The commit waits for all of them.
        piece_count?: u64 = positive_int(),
    }
}

model_object! {
    /// `POST /v1/athletes/{id}/staged-writes`: the records of one large write (#62).
    pub struct StagedWriteRequest {
        records: Vec<StagedRecord>,
    }
}

model_object! {
    /// One piece of a recording's readings, in reading order. Pieces join in
    /// number order; the offsets go on rising from one piece to the next.
    pub struct ReadingsPiece {
        offsets_ms: Vec<u64> = array_of(nonnegative_int()),
        values: Vec<Value> = array_of(json_value()),
        durations_ms?: Vec<u64> = array_of(nonnegative_int()),
    }
}

model_object! {
    pub struct PieceRef {
        record_index: u64 = count(),
        piece: u64 = count(),
    }
}

model_object! {
    /// A staged write: nothing in it is in the record until it is committed.
    pub struct StagedWrite {
        write_id: String,
        record_count: u64 = count(),
        pieces: Vec<PieceRef>,
        expires_at: String = utc_timestamp(),
    }
}

model_object! {
    /// What `POST /v1/athletes/{id}/merge` did.
    pub struct MergeResult {
        /// The database revision before the merge. When it is the revision the
        /// sending copy last received, nothing else changed in between.
        from_revision: u64 = nonnegative_int(),
        database_revision: u64 = nonnegative_int(),
        added: u64 = nonnegative_int(),
        changed: u64 = nonnegative_int(),
        deleted: Vec<String>,
        erased: Vec<String>,
    }
}

model_object! {
    /// `PUT /v1/athletes/{id}/grants/{grant_id}/permissions`: the permissions to
    /// keep. Each must already be in the grant; a new one needs a new offer.
    pub struct GrantPermissionsRequest {
        permissions: Vec<Permission>,
    }
}

model_object! {
    /// `PUT /v1/athletes/{id}/grants/{grant_id}/access`: the grant's new access and
    /// end date. Nothing may widen: a wider grant needs a new offer (D348).
    pub struct GrantAccessRequest {
        access: Vec<CategoryPermission>,
        ends_at?: String = utc_timestamp(),
    }
}

model_object! {
    /// `PUT /v1/athletes/{id}/app-request`: what the calling app asks for (D343).
    pub struct AppAccessRequest {
        access: Vec<CategoryPermission>,
    }
}

model_object! {
    /// `PUT /v1/athletes/{id}/apps/{client_id}/access`: what the athlete approves
    /// for an app, which may trim its request (D343).
    pub struct AppApprovalRequest {
        access: Vec<CategoryPermission>,
        /// Every restricted category in `access`, confirmed by the athlete.
        confirm_restricted?: Vec<Category>,
    }
}

model_object! {
    /// `POST /v1/athletes/{id}/service-grants` (D344).
    pub struct ServiceGrantRequest {
        /// The service's client ID, as the host's sign-in configuration names it.
        client_id: String = described(string().check(Check::MinLength(1)), "The service's client ID"),
        /// The categories it may add measured data in, each with `add` and, where
        /// the provider can send a newer version or a deletion, `change` and `delete`.
        access: Vec<CategoryPermission>,
        /// The providers the service fetches for this record, such as `polar`.
        providers: Vec<String>,
        /// The service serves this athlete only. Garmin needs it (D354).
        single_athlete?: bool,
        label?: String,
    }
}

model_object! {
    /// `PUT /v1/athletes/{id}/connections/{provider}`: a service says how one
    /// provider connection stands (D344).
    pub struct ConnectionStatusRequest {
        state: String = one_of(CONNECTION_STATES),
        reason?: String,
    }
}

model_object! {
    /// `POST /v1/athletes/{id}/access-review`: mark the yearly review done, and
    /// remove anyone in the same request (D345).
    pub struct AccessReviewRequest {
        revoke_grants?: Vec<String>,
        disconnect_apps?: Vec<String>,
    }
}

model_object! {
    /// `POST /v1/athletes/{id}/guardian-invitations` (D346). The birth date is
    /// used once to work out the day control passes; the host does not keep it.
    pub struct GuardianInvitationRequest {
        birth_date: String = calendar_date(),
        valid_seconds?: i64 = described(
            Schema::new(Kind::Number { integer: true }),
            "How long the code works, from 60 seconds to 30 days. The default is 7 days",
        ),
    }
}

model_object! {
    /// `POST /v1/shared/records` and the recipient write routes: one record.
    pub struct SharedRecordRequest {
        record_type: RecordType,
        data: Value = record_data("The record's data. A coach's record leaves out `authorship`, except `authorship.evidence`; the host writes the rest"),
        record_id?: String = record_id(),
        /// For a service: the version of the program that writes, a semantic
        /// version such as `1.2.0`. Its changes are recorded as that tool's.
        tool_version?: String,
    }
}

model_object! {
    /// A recipient's change to a record it may change.
    pub struct SharedCorrectionRequest {
        expected_revision: u64 = revision(),
        data: Value = record_data("The complete new data. A coach's record leaves out `authorship`, except `authorship.evidence`; the host writes the rest"),
        /// For a service: the version of the program that writes.
        tool_version?: String,
    }
}

model_object! {
    /// A recipient deletes a record it may delete.
    pub struct SharedDeletionRequest {
        expected_revision: u64 = revision(),
        /// For a service: the version of the program that writes.
        tool_version?: String,
    }
}

model_object! {
    /// A coach withdraws a record they wrote: a new revision with status `cancelled`.
    pub struct WithdrawalRequest {
        expected_revision: u64 = revision(),
    }
}

model_object! {
    pub struct FreezeRequest {
        destination: String = described(string().check(Check::MinLength(1)), "The destination host's `public_url`"),
    }
}

model_object! {
    pub struct TransferRequest {
        transfer_id: String,
    }
}

model_object! {
    pub struct ActivateRequest {
        source: String = described(string().check(Check::MinLength(1)), "The source host's `public_url`"),
        transfer_id: String,
        activation: String,
    }
}

model_object! {
    pub struct VerifyRequest {
        activation: String,
        destination: String,
        manifest_digest: String = sha256(),
    }
}

// ---- Responses ------------------------------------------------------------------------

model_object! {
    pub struct ErrorDetail {
        code: String = one_of(ERROR_CODES),
        message: String = any_string(),
    }
}

model_object! {
    /// Every error answer.
    pub struct ErrorBody {
        error: ErrorDetail,
    }
}

model_object! {
    /// Protected-resource metadata (RFC 9728).
    pub struct ProtectedResource {
        resource: String,
        authorization_servers: Vec<String>,
        bearer_methods_supported: Vec<String>,
        resource_name: String,
        /// The scopes a chat app asks for, for the hosted connector's resource.
        scopes_supported?: Vec<String>,
    }
}

model_object! {
    /// `GET /v1/health`: the process is up.
    pub struct Health {
        status: String = one_of(&["ok"]),
        /// The `ath-host` version.
        version: String,
    }
}

model_object! {
    /// One check of `GET /v1/ready`.
    pub struct ReadyCheck {
        /// `directory`, `storage`, or `sign_in`.
        name: String = one_of(&["directory", "storage", "sign_in"]),
        ok: bool = boolean(),
        /// What failed, in words. It names no path or address.
        problem?: String,
    }
}

model_object! {
    /// `GET /v1/ready`: whether the host can serve requests now.
    pub struct Ready {
        ready: bool = boolean(),
        checks: Vec<ReadyCheck>,
    }
}

model_object! {
    /// The hosted connector, when this host runs one (spec section 15).
    pub struct ConnectorCapabilities {
        /// The MCP address for chat apps, which is also the audience of their tokens.
        mcp: String,
        /// The protected-resource metadata of the MCP address (RFC 9728).
        protected_resource: String,
        /// The WebSocket address a linked computer keeps open (`ath mcp link`).
        links: String,
        /// The version of the messages on a computer link.
        link_protocol: u64 = positive_int(),
        /// The athlete's account page: approved chat apps, linked computers, and consents.
        account: String,
        /// The client ID of the public app that `ath mcp link` signs in with.
        computer_client_id?: String,
    }
}

model_object! {
    pub struct Capabilities {
        api_version: u64 = positive_int(),
        athleticstandard_version: String,
        storage: String = one_of(STORAGE),
        permissions: Vec<Permission>,
        operator_disclosure: String = any_string(),
        open_enrollment: bool = boolean(),
        /// Every data category (D339). `docs/reference/format/data-categories/index.mdx` says what each covers.
        categories?: Vec<Category>,
        /// The age at which a guardian's control passes to the athlete (D346).
        guardian_age?: u64 = positive_int(),
        /// The hosted connector, its computer links, and its account page. Absent when this host runs none.
        connector?: ConnectorCapabilities,
    }
}

// ---- The connector's page forms ---------------------------------------------------

/// The access levels the approval page offers (spec section 13.1).
const LEVELS: &[&str] = &["full", "read-only", "choose"];

model_object! {
    /// `POST /account/approve`: the athlete's choice for one chat app, sent as an HTML form.
    pub struct ApproveForm {
        /// The form token of the page session.
        csrf: String,
        /// The code from the approval link.
        request: String,
        /// The record's database ID.
        record: String,
        level: String = one_of(LEVELS),
        /// A data category, repeated for each one, with `level` `choose`.
        share?: Vec<Category>,
        /// `yes` lets the app also add, change, and delete records in the chosen categories.
        changes?: String,
        /// `yes`: the athlete agrees to what the page says.
        consent: String,
    }
}

model_object! {
    /// `POST /account/apps/withdraw`, as an HTML form.
    pub struct WithdrawForm {
        csrf: String,
        client_id: String,
        /// The record's database ID.
        record: String,
    }
}

model_object! {
    /// The forms that act on one linked computer, as HTML forms.
    pub struct ComputerForm {
        csrf: String,
        link_id: String,
    }
}

model_object! {
    /// `POST /account/invitation`, as an HTML form.
    pub struct UseInvitationForm {
        csrf: String,
        /// The invitation code from `ath-host invite`.
        code: String,
    }
}

model_object! {
    /// `POST /account/records/delete`, as an HTML form. It names a copy on
    /// this host by `athlete`, or a record only on a linked computer by
    /// `record`. Two copies on the host can share one database ID.
    pub struct DeleteRecordForm {
        csrf: String,
        /// The athlete ID of a copy on this host.
        athlete?: String,
        /// The record's database ID. Without `athlete`, it names the record's
        /// only copy on this host, or else the record on a linked computer.
        record?: String,
        /// `yes`: the athlete understands that it cannot be undone.
        confirm: String,
    }
}

model_object! {
    /// `POST /account/delete`, as an HTML form.
    pub struct DeleteAccountForm {
        csrf: String,
        /// `yes`: the athlete understands that it cannot be undone.
        confirm: String,
    }
}

model_object! {
    /// `POST /account/sign-out`, as an HTML form.
    pub struct SignOutForm {
        csrf: String,
    }
}

model_object! {
    pub struct Me {
        principal_id: String,
        client_id: String,
        /// The ID written into this person's coach notes (D255).
        coach_id: String,
        athletes: Vec<String> = array_of(athlete_id()),
    }
}

model_object! {
    pub struct CreatedAthlete {
        athlete_id: String = athlete_id(),
        database_revision: u64 = count(),
        operator_disclosure: String = any_string(),
    }
}

model_object! {
    pub struct AthleteEntry {
        athlete_id: String = athlete_id(),
        display_name: Option<String> = nullable(any_string()),
        state: String = one_of(STATES),
    }
}

model_object! {
    pub struct AthleteList {
        athletes: Vec<AthleteEntry>,
    }
}

model_object! {
    pub struct AthleteSummary {
        athlete_id: String = athlete_id(),
        role: String = one_of(ROLES),
        state: String = one_of(STATES),
        operator_disclosure: String = any_string(),
        /// For the owner only.
        database_revision?: u64 = count(),
        /// For the owner only: when the yearly access review is due (D345).
        access_review_due_at?: String = utc_timestamp(),
    }
}

model_object! {
    pub struct DatabaseRevision {
        database_revision: u64 = count(),
    }
}

model_object! {
    pub struct LoggedChange {
        database_revision: u64 = count(),
        record_id: String = record_id(),
        record_revision: u64 = described(Schema::new(Kind::Number { integer: true }).check(Check::Minimum { value: 0.0, inclusive: true }), "0 for an erasure"),
        kind: String = one_of(CHANGE_KINDS),
    }
}

model_object! {
    pub struct ChangeList {
        from: u64 = count(),
        to: u64 = count(),
        /// False when the log does not reach back to `since`; download the export.
        complete: bool = boolean(),
        changes: Vec<LoggedChange>,
    }
}

model_object! {
    pub struct RecordList {
        records: Vec<Value> = array_of(current_record_schema()),
    }
}

model_object! {
    /// Records a recipient may see, each filtered by the core filter (D340).
    pub struct FilteredRecordList {
        records: Vec<Value> = array_of(filtered_record()),
    }
}

model_object! {
    pub struct RecordWithHistory {
        record: Value = current_record_schema(),
        revisions: Vec<Value> = array_of(record_revision_schema()),
    }
}

model_object! {
    pub struct WrittenRecord {
        record_id: String = record_id(),
        revision: u64 = revision(),
    }
}

model_object! {
    /// The result of a record write.
    pub struct WriteResult {
        database_revision: u64 = count(),
        records: Vec<WrittenRecord>,
    }
}

model_object! {
    pub struct Upload {
        upload_id: String,
        byte_count: u64 = count(),
        sha256: String = sha256(),
        media_type: String,
    }
}

model_object! {
    pub struct GrantOffer {
        /// Give this code to the coach. It works once and is never shown again.
        code: String,
        expires_at: String = utc_timestamp(),
        /// The 3.0.0 names whose reach the offer fully holds (D348).
        permissions: Vec<Permission>,
        client_id: String,
        access?: Vec<CategoryPermission>,
        ends_at?: String = utc_timestamp(),
    }
}

model_object! {
    pub struct PendingOffer {
        offer_id: String,
        permissions: Vec<Permission>,
        access?: Vec<CategoryPermission>,
        ends_at?: String = utc_timestamp(),
        client_id: String,
        coach_label: Option<String> = nullable(any_string()),
        created_at: String = utc_timestamp(),
        expires_at: String = utc_timestamp(),
    }
}

model_object! {
    pub struct PendingOffers {
        offers: Vec<PendingOffer>,
    }
}

model_object! {
    pub struct CancelledOffer {
        cancelled: String,
    }
}

model_object! {
    pub struct GrantView {
        grant_id: String,
        resource_id: String = athlete_id(),
        /// The recipient: a coach or, for a service grant, the service.
        coach_principal_id: String,
        client_id: String,
        /// The 3.0.0 names whose reach the grant fully holds (D348).
        permissions: Vec<Permission>,
        coach_label: Option<String> = nullable(any_string()),
        created_at: String = utc_timestamp(),
        revoked_at: Option<String> = nullable(utc_timestamp()),
        recipient_kind?: RecipientKind,
        access?: Vec<CategoryPermission>,
        ends_at?: String = utc_timestamp(),
        /// For a service grant: the providers the service fetches (D344).
        providers?: Vec<String>,
        /// For a service grant: it serves this athlete only (D354).
        single_athlete?: bool,
    }
}

impl From<&Grant> for GrantView {
    fn from(grant: &Grant) -> GrantView {
        let service = grant.recipient_kind == RecipientKind::Service;
        GrantView {
            grant_id: grant.grant_id.clone(),
            resource_id: grant.resource_id.clone(),
            coach_principal_id: grant.coach_principal_id.clone(),
            client_id: grant.client_id.clone(),
            permissions: grant.permissions.clone(),
            coach_label: grant.coach_label.clone(),
            created_at: grant.created_at.clone(),
            revoked_at: grant.revoked_at.clone(),
            recipient_kind: Some(grant.recipient_kind),
            access: Some(grant.access.clone()),
            ends_at: grant.ends_at.clone(),
            providers: service.then(|| grant.providers.clone()),
            single_athlete: service.then_some(grant.single_athlete),
        }
    }
}

model_object! {
    pub struct GrantList {
        grants: Vec<GrantView>,
    }
}

model_object! {
    pub struct AcceptedGrant {
        grant: GrantView,
    }
}

model_object! {
    pub struct ChangedGrant {
        grant: GrantView,
        access_epoch: u64 = count(),
    }
}

model_object! {
    pub struct RevokedGrant {
        revoked: String,
        access_epoch: u64 = count(),
    }
}

model_object! {
    /// An app on one record's list (D270): an app the owner has used with the
    /// record, or one the athlete approved ahead, before its first use.
    pub struct AppView {
        client_id: String,
        state: String = one_of(APP_STATES),
        /// When the app joined the list, by its first use or by an approval
        /// ahead, or when it was last connected again.
        connected_at: String = utc_timestamp(),
        /// Updated at most once an hour. For an app with `used` false, the same
        /// as `connected_at`: when the app joined the list, or was last
        /// connected again.
        last_used_at: String = utc_timestamp(),
        disconnected_at: Option<String> = nullable(utc_timestamp()),
        /// True for the app that made the request.
        this_app: bool = boolean(),
        /// A main app has the whole record (D343).
        main?: bool,
        /// What the athlete approved for an app that is not a main app.
        access?: Vec<CategoryPermission>,
        /// What the app asked for.
        requested?: Vec<CategoryPermission>,
        requested_at?: String = utc_timestamp(),
        approved_at?: String = utc_timestamp(),
        /// False for an app the athlete approved ahead that has not used this
        /// record yet. Such an app never counts as the owner's last way in.
        /// Hosts before 3.3.0 leave it out, and every app they list has used
        /// the record.
        used?: bool,
    }
}

impl AppView {
    pub fn new(app: &AppConnection, caller_client_id: &str) -> AppView {
        AppView {
            client_id: app.client_id.clone(),
            state: if app.disconnected_at.is_some() { "disconnected" } else { "connected" }.to_string(),
            connected_at: app.connected_at.clone(),
            last_used_at: app.last_used_at.clone(),
            disconnected_at: app.disconnected_at.clone(),
            this_app: app.client_id == caller_client_id,
            main: Some(app.main),
            access: app.access.clone(),
            requested: app.requested.clone(),
            requested_at: app.requested_at.clone(),
            approved_at: app.approved_at.clone(),
            used: Some(app.used()),
        }
    }
}

model_object! {
    pub struct AppList {
        apps: Vec<AppView>,
    }
}

model_object! {
    pub struct DisconnectedApp {
        app: AppView,
        access_epoch: u64 = count(),
    }
}

model_object! {
    pub struct ConnectedApp {
        app: AppView,
    }
}

model_object! {
    pub struct RosterEntry {
        athlete_id: String = athlete_id(),
        display_name: Option<String> = nullable(any_string()),
        permissions: Vec<Permission>,
        grant_id: String,
        access?: Vec<CategoryPermission>,
        ends_at?: String = utc_timestamp(),
    }
}

model_object! {
    /// What the caller may see and do with one record.
    pub struct MyAccess {
        role: String = one_of(ROLES),
        recipient_kind?: RecipientKind,
        /// True for the owner through a main app: the whole record.
        full: bool = boolean(),
        permissions: Vec<CategoryPermission>,
        ends_at?: String = utc_timestamp(),
    }
}

model_object! {
    /// Records the caller may see, each filtered by the core filter (D340). A
    /// filtered record leaves out every part the caller may not see, so it can
    /// lack fields the full record requires.
    pub struct SharedRecordList {
        records: Vec<Value> = array_of(filtered_record()),
        /// The value to send as `after` for the next page, or null on the last page.
        next: Option<String> = nullable(text()),
    }
}

model_object! {
    /// One record the caller may see and its revisions, each filtered.
    pub struct SharedRecord {
        record: Value = filtered_record(),
        revisions: Vec<Value> = array_of(filtered_record()),
    }
}

model_object! {
    pub struct ServiceGrantList {
        grants: Vec<GrantView>,
    }
}

model_object! {
    pub struct AccessLogEntryView {
        recipient_kind: String,
        recipient_id: String,
        client_id: String,
        category: String,
        day: String = calendar_date(),
        reads: u64 = count(),
        last_read_at: String = utc_timestamp(),
    }
}

model_object! {
    /// Who read what, grouped by recipient, category, and day (D345).
    pub struct AccessLog {
        entries: Vec<AccessLogEntryView>,
    }
}

model_object! {
    /// The yearly review: who can see what (D345).
    pub struct AccessReview {
        due_at: String = utc_timestamp(),
        reviewed_at: Option<String> = nullable(utc_timestamp()),
        grants: Vec<GrantView>,
        apps: Vec<AppView>,
    }
}

model_object! {
    pub struct NoticeView {
        notice_id: String,
        kind: String,
        actor: String,
        record_id: Option<String> = nullable(record_id()),
        revision: Option<u64> = nullable(revision()),
        detail: String,
        created_at: String = utc_timestamp(),
    }
}

model_object! {
    /// What the owner is told: coach changes, and a guardian's setup when control
    /// passes (D346, D347).
    pub struct Notices {
        notices: Vec<NoticeView>,
    }
}

model_object! {
    pub struct GuardianInvitation {
        /// Give this code to the guardian. It works once and is never shown again.
        code: String,
        expires_at: String = utc_timestamp(),
        control_passes_on: String = calendar_date(),
    }
}

model_object! {
    pub struct GuardianView {
        athlete_id: String = athlete_id(),
        guardian_principal_id: String,
        control_passes_on: String = calendar_date(),
        created_at: String = utc_timestamp(),
        ended_at: Option<String> = nullable(utc_timestamp()),
    }
}

model_object! {
    pub struct GuardianList {
        guardians: Vec<GuardianView>,
    }
}

model_object! {
    pub struct CategoryFreshness {
        category: Category,
        /// When data in this category last arrived, or null when it has none.
        last_arrived_at: Option<String> = nullable(utc_timestamp()),
    }
}

model_object! {
    pub struct ConnectionView {
        provider: String,
        state: String = one_of(CONNECTION_STATES),
        reason: Option<String> = nullable(any_string()),
        updated_at: String = utc_timestamp(),
    }
}

model_object! {
    /// `data_freshness`: when each category the caller may see last arrived, and
    /// whether a connection needs attention. No device names (D339).
    pub struct Freshness {
        categories: Vec<CategoryFreshness>,
        connections: Vec<ConnectionView>,
    }
}

model_object! {
    pub struct Roster {
        athletes: Vec<RosterEntry>,
    }
}

model_object! {
    /// Exactly these fields of a workout, under the read grant (D262).
    pub struct WorkoutSummary {
        record_id: String = record_id(),
        revision: u64 = revision(),
        start_at: String = utc_timestamp(),
        end_at: String = utc_timestamp(),
        activity_type: Option<String> = nullable(any_string()),
    }
}

model_object! {
    /// One device recording of a workout, without its readings.
    pub struct RecordingSummary {
        record_id: String = record_id(),
        revision: u64 = revision(),
        quantity: String,
        unit: String,
        start_at: String = utc_timestamp(),
        end_at: String = utc_timestamp(),
        reading_count: u64 = count(),
    }
}

model_object! {
    /// A workout and its recordings, each as the coach's permission shows it. A
    /// route needs `location`; a part the coach may not see is left out (D340).
    pub struct WorkoutDetail {
        record: Value = filtered_record(),
        recordings: Vec<RecordingSummary>,
    }
}

model_object! {
    /// A recording's readings: offsets in milliseconds from `start_at`, and values.
    pub struct RecordingReadings {
        record_id: String = record_id(),
        revision: u64 = revision(),
        start_at: String = utc_timestamp(),
        offsets_ms: Vec<u64> = array_of(nonnegative_int()),
        values: Vec<Value> = array_of(json_value()),
    }
}

model_object! {
    pub struct WorkoutPage {
        workouts: Vec<WorkoutSummary>,
        /// The value to send as `after` for the next page, or null on the last page.
        next: Option<String> = nullable(text()),
    }
}

model_object! {
    pub struct FrozenRecord {
        transfer_id: String,
        manifest_digest: Option<String> = nullable(sha256()),
    }
}

model_object! {
    pub struct RetiredRecord {
        transfer_id: String,
        /// A single-use code bound to this transfer, the destination, and the digest.
        activation: String,
        manifest_digest: Option<String> = nullable(sha256()),
    }
}

model_object! {
    pub struct ReopenedRecord {
        state: String = one_of(&["active"]),
    }
}

model_object! {
    pub struct ActivatedRecord {
        state: String = one_of(&["active"]),
        manifest_digest: String = sha256(),
    }
}

model_object! {
    pub struct VerifiedTransfer {
        verified: bool = boolean(),
    }
}

/// Every named shape in the API description, in the order it lists them. Each
/// request and response body is one of these; the description refuses a body
/// without a name.
pub fn named() -> Vec<(&'static str, SchemaRef)> {
    vec![
        ("NewAthleteRequest", NewAthleteRequest::schema()),
        ("CreateRecordRequest", CreateRecordRequest::schema()),
        ("CorrectionRequest", CorrectionRequest::schema()),
        ("DeletionRequest", DeletionRequest::schema()),
        ("ErasureRequest", ErasureRequest::schema()),
        ("GrantOfferRequest", GrantOfferRequest::schema()),
        ("AcceptOfferRequest", AcceptOfferRequest::schema()),
        ("Evidence", Evidence::schema()),
        ("NoteRequest", NoteRequest::schema()),
        ("ProgramRequest", ProgramRequest::schema()),
        ("FreezeRequest", FreezeRequest::schema()),
        ("TransferRequest", TransferRequest::schema()),
        ("ActivateRequest", ActivateRequest::schema()),
        ("VerifyRequest", VerifyRequest::schema()),
        ("Error", ErrorBody::schema()),
        ("ErrorDetail", ErrorDetail::schema()),
        ("ProtectedResource", ProtectedResource::schema()),
        ("Capabilities", Capabilities::schema()),
        ("Health", Health::schema()),
        ("ReadyCheck", ReadyCheck::schema()),
        ("Ready", Ready::schema()),
        ("ConnectorCapabilities", ConnectorCapabilities::schema()),
        ("ApproveForm", ApproveForm::schema()),
        ("WithdrawForm", WithdrawForm::schema()),
        ("ComputerForm", ComputerForm::schema()),
        ("SignOutForm", SignOutForm::schema()),
        ("UseInvitationForm", UseInvitationForm::schema()),
        ("DeleteRecordForm", DeleteRecordForm::schema()),
        ("DeleteAccountForm", DeleteAccountForm::schema()),
        ("Me", Me::schema()),
        ("CreatedAthlete", CreatedAthlete::schema()),
        ("AthleteEntry", AthleteEntry::schema()),
        ("AthleteList", AthleteList::schema()),
        ("AthleteSummary", AthleteSummary::schema()),
        ("DatabaseRevision", DatabaseRevision::schema()),
        ("LoggedChange", LoggedChange::schema()),
        ("ChangeList", ChangeList::schema()),
        ("RecordList", RecordList::schema()),
        ("FilteredRecordList", FilteredRecordList::schema()),
        ("RecordWithHistory", RecordWithHistory::schema()),
        ("WrittenRecord", WrittenRecord::schema()),
        ("WriteResult", WriteResult::schema()),
        ("Upload", Upload::schema()),
        ("GrantOffer", GrantOffer::schema()),
        ("PendingOffer", PendingOffer::schema()),
        ("PendingOffers", PendingOffers::schema()),
        ("CancelledOffer", CancelledOffer::schema()),
        ("Grant", GrantView::schema()),
        ("GrantList", GrantList::schema()),
        ("AcceptedGrant", AcceptedGrant::schema()),
        ("RevokedGrant", RevokedGrant::schema()),
        ("App", AppView::schema()),
        ("AppList", AppList::schema()),
        ("DisconnectedApp", DisconnectedApp::schema()),
        ("ConnectedApp", ConnectedApp::schema()),
        ("RosterEntry", RosterEntry::schema()),
        ("Roster", Roster::schema()),
        ("WorkoutSummary", WorkoutSummary::schema()),
        ("WorkoutPage", WorkoutPage::schema()),
        ("RecordingSummary", RecordingSummary::schema()),
        ("WorkoutDetail", WorkoutDetail::schema()),
        ("RecordingReadings", RecordingReadings::schema()),
        ("ProgrammingRequest", ProgrammingRequest::schema()),
        ("GrantPermissionsRequest", GrantPermissionsRequest::schema()),
        ("ChangedGrant", ChangedGrant::schema()),
        ("StagedRecord", StagedRecord::schema()),
        ("StagedWriteRequest", StagedWriteRequest::schema()),
        ("ReadingsPiece", ReadingsPiece::schema()),
        ("PieceRef", PieceRef::schema()),
        ("StagedWrite", StagedWrite::schema()),
        ("MergeResult", MergeResult::schema()),
        ("FrozenRecord", FrozenRecord::schema()),
        ("RetiredRecord", RetiredRecord::schema()),
        ("ReopenedRecord", ReopenedRecord::schema()),
        ("ActivatedRecord", ActivatedRecord::schema()),
        ("VerifiedTransfer", VerifiedTransfer::schema()),
        ("Permission", Permission::schema()),
        ("Category", Category::schema()),
        ("RecipientKind", RecipientKind::schema()),
        ("CategoryPermission", CategoryPermission::schema()),
        ("GrantAccessRequest", GrantAccessRequest::schema()),
        ("AppAccessRequest", AppAccessRequest::schema()),
        ("AppApprovalRequest", AppApprovalRequest::schema()),
        ("ServiceGrantRequest", ServiceGrantRequest::schema()),
        ("ServiceGrantList", ServiceGrantList::schema()),
        ("ConnectionStatusRequest", ConnectionStatusRequest::schema()),
        ("AccessReviewRequest", AccessReviewRequest::schema()),
        ("AccessReview", AccessReview::schema()),
        ("GuardianInvitationRequest", GuardianInvitationRequest::schema()),
        ("GuardianInvitation", GuardianInvitation::schema()),
        ("Guardian", GuardianView::schema()),
        ("GuardianList", GuardianList::schema()),
        ("SharedRecordRequest", SharedRecordRequest::schema()),
        ("SharedCorrectionRequest", SharedCorrectionRequest::schema()),
        ("WithdrawalRequest", WithdrawalRequest::schema()),
        ("SharedDeletionRequest", SharedDeletionRequest::schema()),
        ("SharedRecordList", SharedRecordList::schema()),
        ("SharedRecord", SharedRecord::schema()),
        ("MyAccess", MyAccess::schema()),
        ("AccessLogEntry", AccessLogEntryView::schema()),
        ("AccessLog", AccessLog::schema()),
        ("Notice", NoticeView::schema()),
        ("Notices", Notices::schema()),
        ("CategoryFreshness", CategoryFreshness::schema()),
        ("Connection", ConnectionView::schema()),
        ("Freshness", Freshness::schema()),
        ("RecordType", RecordType::schema()),
        ("ErasureReasonCode", ErasureReasonCode::schema()),
    ]
}

/// The published package schema file. The description sits in `schema/<version>/`
/// beside it (D324).
pub const PACKAGE_SCHEMA_FILE: &str = "athleticstandard.schema.json";

/// The published measurement-series schema file, beside the package schema.
pub const SERIES_SCHEMA_FILE: &str = "measurement-series.schema.json";

/// The record shapes, which the description points to in the published package
/// schemas instead of copying them. Measurement samples are in the series schema.
pub fn external() -> Vec<(&'static str, SchemaRef, Value)> {
    let package = PACKAGE_SCHEMA_FILE;
    let series = SERIES_SCHEMA_FILE;
    vec![
        (
            "CurrentRecord",
            current_record_schema(),
            serde_json::json!({
                "description": "A current record, as in `records` of the package schema, or a measurement sample, as in `records` of the measurement-series schema.",
                "anyOf": [
                    { "$ref": format!("{package}#/properties/records/items") },
                    { "$ref": format!("{series}#/properties/records/items") }
                ]
            }),
        ),
        (
            "RecordRevision",
            record_revision_schema(),
            serde_json::json!({
                "description": "One revision of a record, as in `record_revisions` of the package schema or of the measurement-series schema.",
                "anyOf": [
                    { "$ref": format!("{package}#/properties/record_revisions/items") },
                    { "$ref": format!("{series}#/properties/record_revisions/items") }
                ]
            }),
        ),
    ]
}

/// Read a JSON request body: check it against its shape, then decode it.
pub fn read<T: Shape + serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, String> {
    let value: Value =
        serde_json::from_slice(body).map_err(|error| format!("The request body is not JSON: {error}"))?;
    athleticstandard::model::schema::decode::<T>(&value)
        .map_err(|error| format!("The request body is not valid: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_is_checked_against_its_shape() {
        assert!(read::<NoteRequest>(br#"{"note": "Well done."}"#).is_ok());
        assert!(read::<NoteRequest>(br#"{"note": ""}"#).is_err(), "an empty note");
        assert!(read::<NoteRequest>(br#"{"note": "x", "extra": 1}"#).is_err(), "an unknown field");
        assert!(read::<DeletionRequest>(br#"{"expected_revision": 0}"#).is_err(), "revisions start at 1");
        let offer: GrantOfferRequest =
            read(br#"{"permissions": ["add_coach_notes"], "client_id": "coach-app"}"#).unwrap();
        assert_eq!(offer.permissions, Some(vec![Permission::AddCoachNotes]));
    }
}
