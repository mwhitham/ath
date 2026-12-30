//! Every operation of host API version 1, in one table (D266).
//!
//! Each entry names its method, path, caller, bodies, and handler. The router is built
//! from this table, and so is the API description in `schema/<version>/host-api.json` (D324). An
//! operation cannot be served without being described, or described without being
//! served.

use athleticstandard::model::schema::{nonnegative_int, positive_int, text, SchemaRef, Shape};
use athleticstandard::model::RecordType;
use axum::routing::{on, MethodFilter, MethodRouter};

use crate::access_routes as access;
use crate::api::{self, Shared};
use crate::connector::{self, account, links, pages};
use crate::health;
use crate::moves;
use crate::shapes::{self, Permission};

/// Who may call an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// No token needed.
    Anyone,
    /// Any accepted token.
    SignedIn,
    /// The record's owner, through an app not disconnected from the record (D270).
    Owner,
    /// The owner, or a coach with any active grant through this app.
    OwnerOrCoach,
    /// A coach with an active grant through this app whose categories cover what the
    /// 3.0.0 permission covered (D348).
    Coach(Permission),
    /// The owner through any app, a coach, or a service. What each sees goes
    /// through the core filter (D340).
    Recipient,
    /// The owner through a main app, or the record's guardian while they have
    /// control (D343, D346).
    Controller,
    /// The owner through any app, main or not (D343).
    OwnerApp,
    /// A service with an active service grant (D344).
    Service,
    /// Anyone holding the single-use activation code. The destination host calls it.
    CodeHolder,
    /// A person signed in to a chat app, with a token whose audience is the `/mcp`
    /// address. Any app the sign-in provider registered may call (spec section 15.1).
    ChatApp,
    /// A person in a browser, signed in on the host's pages, with the session
    /// cookie (spec section 15.5).
    Page,
}

/// A request or response body.
#[derive(Clone, Copy)]
pub enum Body {
    Empty,
    /// JSON with a named shape. `required` is false when an empty body is allowed.
    Json {
        schema: fn() -> SchemaRef,
        required: bool,
    },
    /// A zip of a complete package folder.
    Zip,
    /// An attachment file: PNG, JPEG, WebP, or PDF.
    File,
    /// A JSON-RPC message of the Model Context Protocol. An answer is JSON or an
    /// event stream.
    Mcp,
    /// A page for a person in a browser.
    Html,
    /// An HTML form, with the fields its shape names.
    Form {
        schema: fn() -> SchemaRef,
    },
    /// A WebSocket the client keeps open.
    WebSocket,
    /// A redirect to another address, in `Location`.
    Redirect,
}

const fn form(schema: fn() -> SchemaRef) -> Body {
    Body::Form { schema }
}

const fn json(schema: fn() -> SchemaRef) -> Body {
    Body::Json { schema, required: true }
}

/// How a repeated request is answered (D261).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Reads, which change nothing.
    None,
    /// An `Idempotency-Key` is required. The record keeps a receipt.
    Required,
    /// A key is optional. With one, a repeat gets the first answer.
    Optional,
    /// The answer carries a one-time code, which is never stored, so a repeat is not
    /// answered from memory. The operation says what a repeat does.
    NotRemembered,
}

pub struct Query {
    pub name: &'static str,
    pub required: bool,
    pub schema: fn() -> SchemaRef,
    pub description: &'static str,
}

pub struct Operation {
    pub method: &'static str,
    pub path: &'static str,
    pub id: &'static str,
    pub tag: &'static str,
    /// The operation's title, which the docs site uses as the page title and the
    /// menu label: a verb phrase of two to five words in sentence case, with no full
    /// stop, such as "Restore a package". Every title is different.
    pub summary: &'static str,
    /// What the operation does, in full sentences. The description of the API adds
    /// who may call after it.
    pub description: &'static str,
    pub who: Who,
    pub query: &'static [Query],
    pub request: Body,
    pub status: u16,
    pub response: Body,
    pub key: Key,
}

pub struct Route {
    pub operation: Operation,
    pub handler: MethodRouter<Shared>,
}

/// One table entry. The method names both the description and the route, so they
/// cannot differ.
macro_rules! operation {
    ($method:ident $path:literal => $handler:path, $id:literal, $tag:literal, $summary:literal, $description:literal, {
        who: $who:expr, request: $request:expr, status: $status:literal, response: $response:expr, key: $key:expr
        $(, query: $query:expr)? $(,)?
    }) => {
        Route {
            operation: Operation {
                method: stringify!($method),
                path: $path,
                id: $id,
                tag: $tag,
                summary: $summary,
                description: $description,
                who: $who,
                query: operation!(@query $($query)?),
                request: $request,
                status: $status,
                response: $response,
                key: $key,
            },
            handler: on(MethodFilter::$method, $handler),
        }
    };
    (@query $query:expr) => { $query };
    (@query) => { &[] };
}

fn record_type_shape() -> SchemaRef {
    RecordType::schema()
}

const SINCE: &[Query] = &[Query {
    name: "since",
    required: true,
    schema: nonnegative_int,
    description: "The database revision the device last verified.",
}];

const EXPORT_SINCE: &[Query] = &[Query {
    name: "since",
    required: false,
    schema: nonnegative_int,
    description: "Only the records changed after this database revision, each with its complete history: a partial package for a sync (D313).",
}];

const RECORD_QUERY: &[Query] = &[
    Query {
        name: "record_type",
        required: false,
        schema: record_type_shape,
        description: "Only records of this type.",
    },
    Query {
        name: "limit",
        required: false,
        schema: positive_int,
        description: "At most this many records. The default and maximum are the host's `page_size`.",
    },
];

const SHARED_QUERY: &[Query] = &[
    Query {
        name: "record_type",
        required: false,
        schema: record_type_shape,
        description: "Only records of this type.",
    },
    Query {
        name: "limit",
        required: false,
        schema: positive_int,
        description: "At most this many records. The default and maximum are the host's `page_size`.",
    },
    Query {
        name: "after",
        required: false,
        schema: text,
        description: "A `next` value from an earlier page. Treat it as opaque.",
    },
];

const LOG_QUERY: &[Query] = &[
    Query {
        name: "from",
        required: false,
        schema: text,
        description: "The first day, `YYYY-MM-DD`. The default is 90 days ago.",
    },
    Query {
        name: "to",
        required: false,
        schema: text,
        description: "The last day, `YYYY-MM-DD`. The default is today.",
    },
];

const SIGN_IN_QUERY: &[Query] = &[Query {
    name: "next",
    required: false,
    schema: text,
    description: "The account page to show after the sign-in, such as `/account/approve?request=…`.",
}];

const CALLBACK_QUERY: &[Query] = &[
    Query { name: "code", required: false, schema: text, description: "The code the sign-in provider gives." },
    Query {
        name: "state",
        required: false,
        schema: text,
        description: "The value the host sent with the sign-in, which ties the reply to it.",
    },
    Query {
        name: "iss",
        required: false,
        schema: text,
        description: "The sign-in provider that answered (RFC 9207). A reply from another one is refused.",
    },
    Query { name: "error", required: false, schema: text, description: "Why the sign-in did not finish." },
];

const APPROVE_QUERY: &[Query] = &[Query {
    name: "request",
    required: true,
    schema: text,
    description: "The code from the approval link a chat app's first call returned.",
}];

const WORKOUT_QUERY: &[Query] = &[
    Query {
        name: "limit",
        required: false,
        schema: positive_int,
        description: "At most this many workouts. The default and maximum are the host's `page_size`.",
    },
    Query {
        name: "after",
        required: false,
        schema: text,
        description: "A `next` value from an earlier page. Treat it as opaque.",
    },
];

/// Every operation, in the order the description lists them.
pub fn routes() -> Vec<Route> {
    use Body::{Empty, File, Html, Mcp, Redirect, WebSocket, Zip};
    use Who::*;
    vec![
        // ---- Discovery and account
        operation!(GET "/.well-known/oauth-protected-resource" => api::protected_resource,
            "getProtectedResource", "discovery", "Get sign-in metadata",
            "Get the host's protected-resource metadata, the public facts defined by RFC 9728, an internet standard. It names the sign-in provider that gives apps their access tokens for this host.",
            { who: Anyone, request: Empty, status: 200, response: json(shapes::ProtectedResource::schema), key: Key::None }),
        operation!(GET "/v1/capabilities" => api::capabilities,
            "getCapabilities", "discovery", "Get capabilities",
            "Get what this host supports: the host API version, the record format version, the kind of storage, and whether people need an invitation to create a record.",
            { who: Anyone, request: Empty, status: 200, response: json(shapes::Capabilities::schema), key: Key::None }),
        operation!(GET "/v1/health" => health::health,
            "getHealth", "discovery", "Check the host is up",
            "Answer while the process runs. A service manager, a container platform, or a load balancer asks it to learn that the host is up. It needs no sign-in and checks nothing else; `/v1/ready` checks storage and the sign-in provider.",
            { who: Anyone, request: Empty, status: 200, response: json(shapes::Health::schema), key: Key::None }),
        operation!(GET "/v1/ready" => health::ready,
            "getReady", "discovery", "Check the host can serve",
            "Check that the host can read its directory, can write where it keeps records, and can read the sign-in provider's signing keys. With folder storage, the storage check writes and removes a small file in the records folder. With libSQL storage, it shows that the libSQL server of the directory answers, and that the host can write its working copies in its data folder. It does not reach each record's database or the bucket, which can be on other servers. It answers `200` when every check passes, and `503` with the same body when one fails, so a load balancer sends requests only to a host that can serve them. A problem names no path or address.",
            { who: Anyone, request: Empty, status: 200, response: json(shapes::Ready::schema), key: Key::None }),
        operation!(GET "/.well-known/oauth-protected-resource/mcp" => connector::protected_resource,
            "getConnectorResource", "discovery", "Get connector sign-in metadata",
            "Get the hosted connector's protected-resource metadata (RFC 9728). It names the `/mcp` address as the resource, the sign-in provider as its only authorization server, and the scopes a chat app asks for. A host without the connector answers `404`.",
            { who: Anyone, request: Empty, status: 200, response: json(shapes::ProtectedResource::schema), key: Key::None }),
        operation!(GET "/v1/me" => api::me,
            "getMe", "discovery", "Get the signed-in person",
            "Get the signed-in person, the app their access token was issued to, and the records they own that this app may see.",
            { who: SignedIn, request: Empty, status: 200, response: json(shapes::Me::schema), key: Key::None }),
        // ---- Records the caller owns
        operation!(POST "/v1/athletes" => api::create_athlete,
            "createAthlete", "athletes", "Create an athlete record",
            "Create an empty record for an athlete. Unless the host lets anyone join, the request needs an unused invitation. With `incoming`, the host holds the new record ready to receive a record that is moving here from another host.",
            { who: SignedIn, request: Body::Json { schema: shapes::NewAthleteRequest::schema, required: false }, status: 201, response: json(shapes::CreatedAthlete::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes" => api::list_athletes,
            "listAthletes", "athletes", "List athlete records",
            "List the records the caller owns. Retired records, which moved to another host, are left out, and so are records this app was disconnected from.",
            { who: SignedIn, request: Empty, status: 200, response: json(shapes::AthleteList::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}" => api::athlete_summary,
            "getAthlete", "athletes", "Get an athlete record",
            "Get the caller's role for a record and the record's state. The owner also gets the database revision, a counter that goes up by one each time anything in the record changes.",
            { who: OwnerOrCoach, request: Empty, status: 200, response: json(shapes::AthleteSummary::schema), key: Key::None }),
        operation!(PUT "/v1/athletes/{id}/package" => api::put_package,
            "restorePackage", "records", "Restore a package",
            "Restore a complete package into an empty record, to send an existing record to the host for the first time. A package is the complete copy of a record that `ath export` writes.",
            { who: Owner, request: Zip, status: 200, response: json(shapes::DatabaseRevision::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes/{id}/export" => api::export,
            "exportPackage", "records", "Export a package",
            "Download the complete package as a zip file. With `since`, download a partial package instead: only what changed after that database revision. The `x-manifest-digest` header holds the SHA-256 hash of the package's manifest, its list of files. If `since` is older than the oldest change the host still lists, the answer is `409 stale`.",
            { who: Owner, request: Empty, status: 200, response: Zip, key: Key::None, query: EXPORT_SINCE }),
        operation!(POST "/v1/athletes/{id}/merge" => api::merge,
            "mergeChanges", "records", "Merge owner changes",
            "Merge a partial package of the owner's changes, made in another copy of this record (D313). If a record in the package also changed here, the answer is `409 stale`, and nothing changes. Sending the same package again changes nothing.",
            { who: Owner, request: Zip, status: 200, response: json(shapes::MergeResult::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/changes" => api::changes,
            "listChanges", "records", "List changes",
            "List the record changes since a database revision, in the order they happened (D263). When `complete` is false, the list does not reach back that far, so download the export instead.",
            { who: Owner, request: Empty, status: 200, response: json(shapes::ChangeList::schema), key: Key::None, query: SINCE }),
        operation!(GET "/v1/athletes/{id}/records" => api::list_records,
            "listRecords", "records", "List records",
            "List the current records, oldest first.",
            { who: Owner, request: Empty, status: 200, response: json(shapes::RecordList::schema), key: Key::None, query: RECORD_QUERY }),
        operation!(POST "/v1/athletes/{id}/records" => api::create_record,
            "createRecord", "records", "Create a record",
            "Create a record, with any attachment files uploaded for it. The result lists the new attachment records first.",
            { who: Owner, request: json(shapes::CreateRecordRequest::schema), status: 201, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(GET "/v1/athletes/{id}/records/{record_id}" => api::get_record,
            "getRecord", "records", "Get a record",
            "Get one record and its complete history: every revision, or saved version, of the record.",
            { who: Owner, request: Empty, status: 200, response: json(shapes::RecordWithHistory::schema), key: Key::None }),
        operation!(POST "/v1/athletes/{id}/records/{record_id}/corrections" => api::correct_record,
            "correctRecord", "records", "Correct a record",
            "Correct a record by saving a new revision. If `expected_revision` is not the record's newest revision, the answer is `409 stale`, because the record changed in the meantime.",
            { who: Owner, request: json(shapes::CorrectionRequest::schema), status: 200, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(POST "/v1/athletes/{id}/records/{record_id}/deletion" => api::delete_record,
            "deleteRecord", "records", "Delete a record",
            "Delete a record. Its history stays in the record.",
            { who: Owner, request: json(shapes::DeletionRequest::schema), status: 200, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(POST "/v1/athletes/{id}/records/{record_id}/erasure" => api::erase,
            "eraseRecord", "records", "Erase a record",
            "Erase a record and its whole history, for privacy (D107). This cannot be undone. Without an `Idempotency-Key`, a repeat fails, because the record is gone.",
            { who: Owner, request: json(shapes::ErasureRequest::schema), status: 200, response: json(shapes::DatabaseRevision::schema), key: Key::Optional }),
        operation!(POST "/v1/athletes/{id}/staged-writes" => api::start_staged_write,
            "startStagedWrite", "records", "Start a staged write",
            "Start a large write that is sent in pieces, such as the recordings of a long ride. The host holds the pieces, and nothing is in the record until the commit.",
            { who: Owner, request: json(shapes::StagedWriteRequest::schema), status: 201, response: json(shapes::StagedWrite::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes/{id}/staged-writes/{write_id}" => api::staged_write,
            "getStagedWrite", "records", "Get a staged write",
            "Get the pieces a staged write has received, so an interrupted upload can send only the missing ones.",
            { who: Owner, request: Empty, status: 200, response: json(shapes::StagedWrite::schema), key: Key::None }),
        operation!(PUT "/v1/athletes/{id}/staged-writes/{write_id}/pieces/{record_index}/{piece}" => api::put_piece,
            "putReadingsPiece", "records", "Send a piece of readings",
            "Send one piece of a recording's readings, the values a device measured over time. Sending the same piece again changes nothing. A different piece under the same number gets `409 request_conflict`.",
            { who: Owner, request: json(shapes::ReadingsPiece::schema), status: 200, response: json(shapes::StagedWrite::schema), key: Key::Optional }),
        operation!(POST "/v1/athletes/{id}/staged-writes/{write_id}/commit" => api::commit_staged_write,
            "commitStagedWrite", "records", "Commit a staged write",
            "Write every record of a staged write, with its readings, in one change. A repeat with the same `Idempotency-Key` gets the first answer.",
            { who: Owner, request: Empty, status: 201, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(POST "/v1/athletes/{id}/uploads" => api::upload,
            "uploadAttachment", "records", "Upload an attachment",
            "Upload an attachment file, such as a photo or a PDF. Name its `upload_id` in the record you create, within one hour.",
            { who: Owner, request: File, status: 201, response: json(shapes::Upload::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes/{id}/attachments/{record_id}" => api::download_attachment,
            "downloadAttachment", "records", "Download an attachment",
            "Download an attachment's file, with its media type.",
            { who: Owner, request: Empty, status: 200, response: File, key: Key::None }),
        // ---- Grants (D262)
        operation!(POST "/v1/athletes/{id}/grant-offers" => api::create_grant_offer,
            "createGrantOffer", "grants", "Offer a coach access",
            "Offer a coach access to the record through one app. The offer names data categories (D339), or version 3.0.0 permission names, which the host turns into the categories with the same reach (D348). The answer holds a code for the coach, shown only once. A repeat makes a second offer.",
            { who: Controller, request: json(shapes::GrantOfferRequest::schema), status: 201, response: json(shapes::GrantOffer::schema), key: Key::NotRemembered }),
        operation!(GET "/v1/athletes/{id}/grant-offers/pending" => api::pending_offers,
            "listPendingOffers", "grants", "List pending offers",
            "List the offers that nobody has accepted and that have not expired. Their codes are never shown again.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::PendingOffers::schema), key: Key::None }),
        operation!(DELETE "/v1/athletes/{id}/grant-offers/{offer_id}" => api::cancel_offer,
            "cancelGrantOffer", "grants", "Cancel an offer",
            "Cancel a pending offer, one that nobody has accepted yet.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::CancelledOffer::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes/{id}/grants" => api::list_grants,
            "listGrants", "grants", "List grants",
            "List every grant for the record, revoked ones included.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::GrantList::schema), key: Key::None }),
        operation!(DELETE "/v1/athletes/{id}/grants/{grant_id}" => api::revoke_grant,
            "revokeGrant", "grants", "Revoke a grant",
            "Revoke a grant. The coach's next request fails, and a coach write that is already waiting fails too.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::RevokedGrant::schema), key: Key::Optional }),
        operation!(PUT "/v1/athletes/{id}/grants/{grant_id}/permissions" => api::narrow_grant,
            "narrowGrant", "grants", "Remove grant permissions",
            "Switch off version 3.0.0 permissions in a grant, so it keeps only the categories that the named permissions cover. Each permission you keep must already be in the grant. A coach write that is already waiting fails.",
            { who: Controller, request: json(shapes::GrantPermissionsRequest::schema), status: 200, response: json(shapes::ChangedGrant::schema), key: Key::Optional }),
        operation!(PUT "/v1/athletes/{id}/grants/{grant_id}/access" => api::set_grant_access,
            "setGrantAccess", "grants", "Narrow a grant",
            "Narrow a grant: a lower level of detail, fewer operations, a shorter time window, or an earlier end. Nothing may widen. A wider grant needs a new offer (D348).",
            { who: Controller, request: json(shapes::GrantAccessRequest::schema), status: 200, response: json(shapes::ChangedGrant::schema), key: Key::Optional }),
        operation!(POST "/v1/athletes/{id}/service-grants" => access::create_service_grant,
            "createServiceGrant", "grants", "Grant a service access",
            "Let a service add measured data in some data categories, for the providers it fetches from (D344). Garmin needs a service that serves this athlete only (D354).",
            { who: Controller, request: json(shapes::ServiceGrantRequest::schema), status: 201, response: json(shapes::GrantView::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes/{id}/service-grants" => access::list_service_grants,
            "listServiceGrants", "grants", "List service grants",
            "List the active service grants, each with the providers the service fetches from.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::ServiceGrantList::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/access-review" => access::access_review,
            "getAccessReview", "grants", "Get the access review",
            "Get the yearly access review: who can see what, and when the next review is due (D345).",
            { who: Controller, request: Empty, status: 200, response: json(shapes::AccessReview::schema), key: Key::None }),
        operation!(POST "/v1/athletes/{id}/access-review" => access::complete_review,
            "completeAccessReview", "grants", "Complete the access review",
            "Mark the yearly access review done. Grants and apps named in the same request are revoked or disconnected at the same time.",
            { who: Controller, request: Body::Json { schema: shapes::AccessReviewRequest::schema, required: false }, status: 200, response: json(shapes::AccessReview::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes/{id}/access-log" => access::access_log,
            "getAccessLog", "grants", "Get the access log",
            "Get the access log: who read what, as counts of reads by recipient, data category, and day (D345). A recipient is a coach, app, or service that reads the record.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::AccessLog::schema), key: Key::None, query: LOG_QUERY }),
        operation!(GET "/v1/athletes/{id}/notices" => access::notices,
            "listNotices", "grants", "List owner notices",
            "List what the owner is told: a coach's changes and withdrawals, and a guardian's setup when control passes to the athlete (D346, D347).",
            { who: Controller, request: Empty, status: 200, response: json(shapes::Notices::schema), key: Key::None }),
        operation!(POST "/v1/athletes/{id}/guardian-invitations" => access::create_guardian_invitation,
            "createGuardianInvitation", "grants", "Invite a guardian",
            "Invite a guardian, who approves and removes coaches, apps, and services until the athlete reaches the host's age of control (D346). The answer holds an invitation code, shown only once.",
            { who: Owner, request: json(shapes::GuardianInvitationRequest::schema), status: 201, response: json(shapes::GuardianInvitation::schema), key: Key::NotRemembered }),
        operation!(POST "/v1/guardian-invitations/accept" => access::accept_guardian_invitation,
            "acceptGuardianInvitation", "grants", "Accept a guardian invitation",
            "Accept a guardian invitation with its code.",
            { who: SignedIn, request: json(shapes::AcceptOfferRequest::schema), status: 200, response: json(shapes::GuardianView::schema), key: Key::Optional }),
        operation!(GET "/v1/athletes/{id}/guardians" => access::list_guardians,
            "listGuardians", "grants", "List guardians",
            "List the record's guardians, past and present.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::GuardianList::schema), key: Key::None }),
        operation!(POST "/v1/grant-offers/accept" => api::accept_grant_offer,
            "acceptGrantOffer", "grants", "Accept a grant offer",
            "Accept a grant offer with its code, through the app the offer names.",
            { who: SignedIn, request: json(shapes::AcceptOfferRequest::schema), status: 200, response: json(shapes::AcceptedGrant::schema), key: Key::Optional }),
        // ---- Apps (D270)
        operation!(GET "/v1/athletes/{id}/apps" => api::list_apps,
            "listApps", "apps", "List apps",
            "List the apps on this record's list: each app the owner has used with the record, and each app approved ahead that has not used it yet, which has `used` false.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::AppList::schema), key: Key::None }),
        operation!(DELETE "/v1/athletes/{id}/apps/{client_id}" => api::disconnect_app,
            "disconnectApp", "apps", "Disconnect an app",
            "Disconnect an app from this record. The app's next request gets `403 app_disconnected`. The last connected main app that has used the record cannot be disconnected. A main app approved ahead that has not used the record does not count, so it never stands in for the owner's way in.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::DisconnectedApp::schema), key: Key::Optional }),
        operation!(PUT "/v1/athletes/{id}/apps/{client_id}" => api::connect_app,
            "connectApp", "apps", "Reconnect an app",
            "Connect a disconnected app again. The request must come from an app that is still connected.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::ConnectedApp::schema), key: Key::Optional }),
        operation!(PUT "/v1/athletes/{id}/app-request" => access::request_app_access,
            "requestAppAccess", "apps", "Request app access",
            "Ask for data categories for the calling app. The athlete approves them, or trims them, from a main app (D343). Private categories are never offered to an app.",
            { who: OwnerApp, request: json(shapes::AppAccessRequest::schema), status: 200, response: json(shapes::AppView::schema), key: Key::Optional }),
        operation!(PUT "/v1/athletes/{id}/apps/{client_id}/access" => access::approve_app,
            "approveApp", "apps", "Approve an app's access",
            "Approve what an app may see and do. The approval may trim what the app asked for (D343). The athlete may also approve an app ahead, before the app first opens the record, so its first sign-in reads what the athlete chose. This route is for apps that use the host API; chat apps on the hosted connector are approved on the host's approval page. For an app the record does not list yet, a client ID the host does not accept gets `404`, and a service or the host's own pages gets `422 refused`. A record lists at most 20 apps that have not used it, and one more gets `422 refused`. A disconnected app that has not used the record still counts.",
            { who: Controller, request: json(shapes::AppApprovalRequest::schema), status: 200, response: json(shapes::AppView::schema), key: Key::Optional }),
        operation!(PUT "/v1/athletes/{id}/apps/{client_id}/main" => access::make_main,
            "makeMainApp", "apps", "Give main-app status",
            "Mark an app as a main app, which gets the whole record (D343). The athlete may do this ahead, before the app first opens the record, so its first sign-in gets the whole record. This route is for apps that use the host API; chat apps on the hosted connector are approved on the host's approval page. For an app the record does not list yet, a client ID the host does not accept gets `404`, and a service or the host's own pages gets `422 refused`. A record lists at most 20 apps that have not used it, and one more gets `422 refused`. A disconnected app that has not used the record still counts. A disconnected app that is not a main app gets `422 refused` until it is connected again. A disconnected main app is answered unchanged, with `state` `disconnected`.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::AppView::schema), key: Key::Optional }),
        operation!(DELETE "/v1/athletes/{id}/apps/{client_id}/main" => access::unmake_main,
            "removeMainApp", "apps", "Remove main-app status",
            "Remove the main-app mark from an app. The last connected main app that has used the record keeps its mark. A main app approved ahead that has not used the record does not count, so it never stands in for the owner's way in.",
            { who: Controller, request: Empty, status: 200, response: json(shapes::AppView::schema), key: Key::Optional }),
        // ---- Recipients (D340)
        operation!(GET "/v1/athletes/{id}/access" => access::my_access,
            "getMyAccess", "shared", "Get the caller's access",
            "Get what the caller may see and do with this record.",
            { who: Recipient, request: Empty, status: 200, response: json(shapes::MyAccess::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/freshness" => access::freshness,
            "getFreshness", "shared", "Get data freshness",
            "Get when data last arrived in each data category the caller may see, and how each provider connection stands. Device names are left out (D339).",
            { who: Recipient, request: Empty, status: 200, response: json(shapes::Freshness::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/shared/records" => access::shared_records,
            "listSharedRecords", "shared", "List shared records",
            "List the current records the caller may see, oldest first. The host filters each record, and leaves out any part the caller may not see (D340).",
            { who: Recipient, request: Empty, status: 200, response: json(shapes::SharedRecordList::schema), key: Key::None, query: SHARED_QUERY }),
        operation!(POST "/v1/athletes/{id}/shared/records" => access::add_shared,
            "addSharedRecord", "shared", "Add a shared record",
            "Add a record within the caller's data categories (D343, D344, D347). A coach adds notes and programming, the training the coach plans. An app adds its own records, and a service adds measured data. An app's record must be dated inside the app's data window, and a saved calculation inside the window of each input's category, or the host answers `403` (D415).",
            { who: Recipient, request: json(shapes::SharedRecordRequest::schema), status: 201, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(GET "/v1/athletes/{id}/shared/records/{record_id}" => access::shared_record,
            "getSharedRecord", "shared", "Get a shared record",
            "Get one record the caller may see, with its revisions. The host filters each revision.",
            { who: Recipient, request: Empty, status: 200, response: json(shapes::SharedRecord::schema), key: Key::None }),
        operation!(POST "/v1/athletes/{id}/shared/records/{record_id}/corrections" => access::change_shared,
            "changeSharedRecord", "shared", "Change a shared record",
            "Change a record. A coach may change only what they wrote, and a service only what it added. An app may change only a record it can see. Any other gets the answer a missing record gets, `404` for a well-formed request, whatever data it sends. Each part the app cannot read keeps its stored value (D374). An app that moves a record to a day outside its data window, or so that a part it reads would be hidden or a hidden part shown, gets `403` (D415). The owner is told of a coach's change (D347).",
            { who: Recipient, request: json(shapes::SharedCorrectionRequest::schema), status: 200, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(POST "/v1/athletes/{id}/shared/records/{record_id}/withdrawal" => access::withdraw_shared,
            "withdrawSharedRecord", "shared", "Withdraw a shared record",
            "Withdraw a record the calling coach wrote. The host saves a new revision with status `cancelled`. Every version is kept, and the owner is told (D347).",
            { who: Recipient, request: json(shapes::WithdrawalRequest::schema), status: 200, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(POST "/v1/athletes/{id}/shared/records/{record_id}/deletion" => access::delete_shared,
            "deleteSharedRecord", "shared", "Delete a shared record",
            "Delete a record. A service may delete only what it added. An app may delete only a record it can see, and any other gets `404`, as a missing record does. A deletion takes every part of the record, extensions too, so the app needs `read` and `delete` on the category of each part, at that part's level. A coach withdraws a record instead.",
            { who: Recipient, request: json(shapes::SharedDeletionRequest::schema), status: 200, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(GET "/v1/athletes/{id}/shared/recordings/{record_id}" => access::shared_recording,
            "getSharedRecording", "shared", "Get a shared recording",
            "Get a recording's current readings, the values a device measured over time, when the caller may see the recording.",
            { who: Recipient, request: Empty, status: 200, response: json(shapes::RecordingReadings::schema), key: Key::None }),
        operation!(PUT "/v1/athletes/{id}/connections/{provider}" => access::set_connection,
            "setConnectionStatus", "shared", "Report a connection status",
            "Report how one provider connection stands: working, needs reconnecting, or failing (D344). A service calls this for each provider it fetches from.",
            { who: Service, request: json(shapes::ConnectionStatusRequest::schema), status: 200, response: json(shapes::ConnectionView::schema), key: Key::Optional }),
        // ---- Coaches
        operation!(GET "/v1/roster" => api::roster,
            "getRoster", "coaching", "Get the roster",
            "Get the coach's roster: each record that granted the caller access through this app.",
            { who: SignedIn, request: Empty, status: 200, response: json(shapes::Roster::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/workouts" => api::workout_summaries,
            "listWorkouts", "coaching", "List workouts",
            "List workout summaries, newest start time first. Each summary holds exactly the fields the read grant allows.",
            { who: Coach(Permission::ReadWorkoutSummaries), request: Empty, status: 200, response: json(shapes::WorkoutPage::schema), key: Key::None, query: WORKOUT_QUERY }),
        operation!(GET "/v1/athletes/{id}/workouts/{record_id}" => api::workout_detail,
            "getWorkoutDetail", "coaching", "Get a workout's detail",
            "Get a workout and its recordings. The host filters each one by the coach's grant (D340). A route, the GPS path of the workout, needs the `location` category.",
            { who: Coach(Permission::ReadWorkoutDetails), request: Empty, status: 200, response: json(shapes::WorkoutDetail::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/recordings/{record_id}" => api::recording_readings,
            "getRecordingReadings", "coaching", "Get recording readings",
            "Get a recording's current readings, the values a device measured over time, when the coach may see the recording (D340).",
            { who: Coach(Permission::ReadWorkoutDetails), request: Empty, status: 200, response: json(shapes::RecordingReadings::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/problem-reports" => api::problem_reports,
            "listProblemReports", "coaching", "List injury and illness reports",
            "List the current injury and illness reports, oldest first.",
            { who: Coach(Permission::ReadInjuryIllnessReports), request: Empty, status: 200, response: json(shapes::FilteredRecordList::schema), key: Key::None }),
        operation!(GET "/v1/athletes/{id}/training-setup" => api::training_setup,
            "getTrainingSetup", "coaching", "Get the training setup",
            "Get the current goals, events, intensity references, plans, planned sessions, and saved calculations. An intensity reference is a value that training is measured against, such as maximum heart rate.",
            { who: Coach(Permission::ReadTrainingSetup), request: Empty, status: 200, response: json(shapes::FilteredRecordList::schema), key: Key::None }),
        operation!(POST "/v1/athletes/{id}/programming" => api::add_programming,
            "addProgramming", "coaching", "Add programming",
            "Add programming: an intensity reference, an event, or an approval of a plan or planned session. The host writes the coach as the author.",
            { who: Coach(Permission::AddProgramming), request: json(shapes::ProgrammingRequest::schema), status: 201, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(POST "/v1/athletes/{id}/notes" => api::add_note,
            "addCoachNote", "coaching", "Add a coach note",
            "Add a coach note. The host writes the coach as the author. A note that cites records as evidence needs the read grant for them too.",
            { who: Coach(Permission::AddCoachNotes), request: json(shapes::NoteRequest::schema), status: 201, response: json(shapes::WriteResult::schema), key: Key::Required }),
        operation!(POST "/v1/athletes/{id}/programs" => api::add_program,
            "addProgram", "coaching", "Add a training plan",
            "Add a training plan and its planned sessions. The result lists the plan first, then its sessions.",
            { who: Coach(Permission::AddProgramming), request: json(shapes::ProgramRequest::schema), status: 201, response: json(shapes::WriteResult::schema), key: Key::Required }),
        // ---- The hosted connector (spec section 15)
        operation!(POST "/mcp" => connector::mcp,
            "sendMcpMessage", "connector", "Send an MCP message",
            "Send one Model Context Protocol message from a chat app, such as `tools/call`. The host answers MCP 2026-07-28 and the earlier versions, such as 2025-11-25, which keep a session in `Mcp-Session-Id`. Every `ath` command is a tool. The first call from an app the athlete has not approved answers with a link to the approval page. Then each call runs on the athlete's linked computer while it is connected, or else on the copy on this host, and the summary says which one answered. A tool never names a file, and a tool that needs a secret or a sign-in is refused (D384). The token goes no further than the host.",
            { who: ChatApp, request: Mcp, status: 200, response: Mcp, key: Key::None }),
        operation!(GET "/mcp" => connector::mcp,
            "openMcpStream", "connector", "Open an MCP event stream",
            "Open the event stream of an MCP session, on the versions before 2026-07-28. The host sends requests to the app on it, such as a form the athlete fills in.",
            { who: ChatApp, request: Empty, status: 200, response: Mcp, key: Key::None }),
        operation!(DELETE "/mcp" => connector::mcp,
            "endMcpSession", "connector", "End an MCP session",
            "End an MCP session, on the versions before 2026-07-28.",
            { who: ChatApp, request: Empty, status: 202, response: Empty, key: Key::None }),
        operation!(GET "/v1/links" => links::route,
            "linkComputer", "connector", "Link a computer",
            "Open the WebSocket a computer keeps open so chat reaches the record on it (`ath mcp link`). Only a token issued to the computer app that `/v1/capabilities` names as `computer_client_id` links; another app's token gets `403`, and a host that names no computer app links none. The computer's first message is `hello`, with the link protocol, the record's database ID, and the computer's link identity, a random ID that `ath mcp link` makes each time it runs, and the host answers `welcome`. The computer that last ran `ath mcp link` for a record keeps its link: its hello has `new_link` true, and the host closes a link another computer holds with code 4003. A hello from `ath mcp link --run` with another identity is closed with code 4003 too, so an old computer that wakes never takes the link back. One with an identity that finds no row for the record, as after the computer that held the link said goodbye, is closed with code 4002, and only `ath mcp link` links it again. A hello without an identity links only while no computer with one holds the record. The host then sends each chat call as `call` and waits for `done`. It sends `ping` every 30 seconds, and the computer answers each one, also while a call runs; a link silent for three pings is closed with code 4004. Calls to one computer run one at a time, and a call that does not get its turn within a minute is refused as busy, with nothing sent. A computer on another link protocol is closed with code 4000 and a reason that asks to update `ath`; one the athlete unlinked on the account page, or whose record the athlete deleted there, with code 4001; one of a person whose account was deleted, until they sign in on the host's own pages, such as the account page, with code 4002; one past `limits.computer_links_per_person`, with code 4005. For `ath mcp unlink` the computer sends `goodbye` in place of `hello`, with the record's database ID and its link identity. The host links nothing for it and never ends another computer's link. It forgets the link only when the row names that computer, and closes with code 4006 and a reason that says what it did. The computer may then link again later. A live link that the computer closes with code 4006 is forgotten the same way.",
            { who: SignedIn, request: Empty, status: 101, response: WebSocket, key: Key::None }),
        // ---- The host's pages (spec section 15.5)
        operation!(GET "/account" => pages::account,
            "getAccountPage", "account", "Show the account page",
            "Show the athlete's account page: the approved chat apps, with a button to withdraw each, the linked computers, with a button to unlink each, the consents, each copy of a record on this host, with a button to delete each, any deletion that did not finish, with a button to finish it, and who runs the host. A copy the host cannot read is named with a notice. Without a session, the page sends the browser to sign in.",
            { who: Page, request: Empty, status: 200, response: Html, key: Key::None }),
        operation!(GET "/account/sign-in" => pages::sign_in,
            "startPageSignIn", "account", "Start a page sign-in",
            "Send the browser to the sign-in provider, with an authorization code request, PKCE with S256, and the host's own app for its pages. A cookie ties the sign-in to this browser.",
            { who: Anyone, request: Empty, status: 303, response: Redirect, key: Key::None, query: SIGN_IN_QUERY }),
        operation!(GET "/account/callback" => pages::callback,
            "finishPageSignIn", "account", "Finish a page sign-in",
            "Take the code the provider sends back, exchange it, check the token, and start a session of 30 minutes in a Secure, HttpOnly, SameSite cookie. Then send the browser on to the page it came from.",
            { who: Anyone, request: Empty, status: 303, response: Redirect, key: Key::None, query: CALLBACK_QUERY }),
        operation!(GET "/account/approve" => pages::approve_page,
            "getApprovalPage", "account", "Show the approval page",
            "Show the approval and consent page for one chat app: the app's name, which record, the three levels (full access, read only, or chosen data categories), what the athlete agrees to, and who runs the host. The link works for one day, and only for the person whose chat app asked.",
            { who: Page, request: Empty, status: 200, response: Html, key: Key::None, query: APPROVE_QUERY }),
        operation!(POST "/account/approve" => pages::approve,
            "approveChatApp", "account", "Approve a chat app",
            "Keep the athlete's choice for one chat app and one record, and the consent: the version of the wording, the SHA-256 of its text, the operator's disclosure as shown, and the time. The link then stops working.",
            { who: Page, request: form(shapes::ApproveForm::schema), status: 200, response: Html, key: Key::None }),
        operation!(POST "/account/apps/withdraw" => pages::withdraw,
            "withdrawChatApp", "account", "Withdraw a chat app",
            "Withdraw a chat app's approval for one record, and its consent. A save that waits on the copy on this host fails.",
            { who: Page, request: form(shapes::WithdrawForm::schema), status: 303, response: Redirect, key: Key::None }),
        operation!(POST "/account/computers/unlink" => pages::unlink,
            "unlinkComputer", "account", "Unlink a computer",
            "Unlink a computer and close its link now. The host refuses it until the athlete allows it again. A computer whose record the athlete deleted is listed as unlinked too.",
            { who: Page, request: form(shapes::ComputerForm::schema), status: 303, response: Redirect, key: Key::None }),
        operation!(POST "/account/computers/allow" => pages::allow,
            "allowComputer", "account", "Allow a computer again",
            "Let an unlinked computer link again, also one whose record the athlete deleted. The computer links again when the athlete runs `ath mcp link` on it.",
            { who: Page, request: form(shapes::ComputerForm::schema), status: 303, response: Redirect, key: Key::None }),
        operation!(POST "/account/invitation" => account::use_invitation,
            "useInvitation", "account", "Use an invitation",
            "Use an invitation code from `ath-host invite`, on a host that takes people by invitation (`open_enrollment` false). The host then knows the person, as when they create a record with the code, so they can link a computer and approve chat apps without a copy of a record on the host. The code is used up.",
            { who: Page, request: form(shapes::UseInvitationForm::schema), status: 200, response: Html, key: Key::None }),
        operation!(GET "/account/export" => account::export,
            "exportAccount", "account", "Download an account's data",
            "Download a zip of everything this host holds about the signed-in person: each copy of a record on this host as a package, in `records/<athlete id>.zip`, and `directory.json` with the host's own rows about them, such as each copy with its state, grants, read counts, also of the records they deleted, apps, chat app approvals, consents, computer links, and the audit log of their records (spec section 15.4). Two copies of one record are both there, and so are copies that moved away or are arriving. A copy the host cannot read or pack is named in `directory.json` with a plain reason, and `INCOMPLETE.txt` at the top of the zip says the download is not complete.",
            { who: Page, request: Empty, status: 200, response: Zip, key: Key::None }),
        operation!(POST "/account/records/delete" => account::delete_record,
            "deleteAccountRecord", "account", "Delete a whole record",
            "Delete one copy of the person's record on this host, named by its athlete ID, or a record on a linked computer, named by its database ID: its photos, its storage, its directory rows, the copies a restore, a migration, or a move kept, and its chat app approvals and consents. Its computer link stays, unlinked, so a computer that was asleep is refused with code 4001 when it wakes, until the athlete chooses Allow again. While another copy of the same record stays on this host, the approvals, consents, and link stay for it. When they go with the deletion, the host withdraws the record's chat app approvals and consents, and unlinks its computer, before it deletes any part of the record. So a deletion that stops partway leaves nothing that a chat app can reach through the host. The host saves the deletion before it starts, so a deletion that stops partway is finished when the host starts, or when the athlete sends the form again. The page then names what was deleted and what is left. A deletion record keeps what was deleted and when, without health data. The record's read counts stay, for the operator's breach report and the person's download: IDs, data categories, days, and counts, with no values. Backups that hold it go when they are older than `backup_retention_days`. The record on the athlete's own computer stays.",
            { who: Page, request: form(shapes::DeleteRecordForm::schema), status: 200, response: Html, key: Key::None }),
        operation!(POST "/account/delete" => account::delete_account,
            "deleteAccount", "account", "Delete an account",
            "Delete every copy and record of the person, as deleting a record does, with a deletion record for each, and then everything else this host holds about them: grants and guardianships they hold, invitations, remembered answers, every computer link, and their sign-in on the host's pages. Before it deletes any part of any record, the host withdraws the chat app approvals and consents of every record, and unlinks their computers. If it cannot do that for one record, it still deletes the other records, but it deletes nothing more of that one. A chat app, an app of the host API, or a computer that still holds a sign-in cannot make the person again. Until the person signs in on the host's own pages, such as the account page, chat apps and host API apps get `403 permission_denied`, and a computer's link is refused with code 4002. After that sign-in, the person approves each chat app again and runs `ath mcp link` on each computer. The read counts of their records, and of other people's records they read, stay for the operator's breach report: IDs, data categories, days, and counts, with no values. When a record cannot be deleted, the account stays, the page names what was deleted and what is left, and the host finishes the deletion when it starts, or when the athlete sends the form again.",
            { who: Page, request: form(shapes::DeleteAccountForm::schema), status: 200, response: Html, key: Key::None }),
        operation!(POST "/account/sign-out" => pages::sign_out,
            "signOutOfPages", "account", "Sign out of the pages",
            "End the session of the host's pages.",
            { who: Page, request: form(shapes::SignOutForm::schema), status: 200, response: Html, key: Key::None }),
        // ---- Moves (D267)
        operation!(POST "/v1/athletes/{id}/move/freeze" => moves::freeze,
            "freezeForMove", "moves", "Freeze the source record",
            "On the source host, the host the record is leaving: stop writes and fix the final package. A repeat returns the same transfer.",
            { who: Owner, request: json(shapes::FreezeRequest::schema), status: 200, response: json(shapes::FrozenRecord::schema), key: Key::NotRemembered }),
        operation!(POST "/v1/athletes/{id}/move/abort" => moves::abort,
            "abortMove", "moves", "Cancel a move",
            "On the source host, before the record is retired: cancel the move, and accept writes again.",
            { who: Owner, request: json(shapes::TransferRequest::schema), status: 200, response: json(shapes::ReopenedRecord::schema), key: Key::NotRemembered }),
        operation!(POST "/v1/athletes/{id}/move/retire" => moves::retire,
            "retireForMove", "moves", "Retire the source record",
            "On the source host: retire the record, so it takes no more writes, and issue a single-use activation code. A repeat issues a new code, and only the newest code works.",
            { who: Owner, request: json(shapes::TransferRequest::schema), status: 200, response: json(shapes::RetiredRecord::schema), key: Key::NotRemembered }),
        operation!(POST "/v1/athletes/{id}/move/activate" => moves::activate,
            "activateMove", "moves", "Activate the moved record",
            "On the destination host, the host the record is moving to: ask the source host to confirm the activation code, then accept writes.",
            { who: Owner, request: json(shapes::ActivateRequest::schema), status: 200, response: json(shapes::ActivatedRecord::schema), key: Key::NotRemembered }),
        operation!(GET "/v1/athletes/{id}/move/recovery-copy" => moves::recovery_copy,
            "getRecoveryCopy", "moves", "Get a recovery copy",
            "On the source host, after the record is retired: download the retired record's package as a zip file.",
            { who: Owner, request: Empty, status: 200, response: Zip, key: Key::None }),
        operation!(POST "/v1/transfers/{transfer_id}/verify" => moves::verify,
            "verifyTransfer", "moves", "Verify an activation code",
            "Confirm an activation code. The destination host calls this on the source host. The code works once, for the destination and the package digest, or hash, that it names.",
            { who: CodeHolder, request: json(shapes::VerifyRequest::schema), status: 200, response: json(shapes::VerifiedTransfer::schema), key: Key::NotRemembered }),
    ]
}
