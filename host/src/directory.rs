//! The host's directory: signed-in people and services, the athlete records they
//! own, grant offers, grants, app approvals, guardians, the access log, notices,
//! and invitations (D256, D260, D262, D339–D347). From 3.3.0 it also holds the
//! hosted connector's computer links, chat app approvals and consents, and the
//! sign-in sessions of the host's pages (spec sections 15 and 16). It is a
//! separate database from every athlete's record. Grants are history-free host
//! state; the record keeps only authorship (D255).

use athleticstandard::access::{
    convert_legacy, legacy_names_held, AccessDescription, Category, CategoryPermission, RecipientKind,
};
use athleticstandard::store::replica::SqlValue;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::db::{first_integer, integer, text, Db, DbError, DbResult, Row};

mod connector;
mod deletion;
mod export;
mod operator;
pub use connector::{
    ChatAppApproval, ChatAppRequest, ComputerLink, Consent, Farewell, LinkStanding, PageSession, PendingSignIn,
    LIVE_REQUESTS, REQUEST_SECONDS, SESSION_SECONDS, SIGN_IN_SECONDS,
};
pub use deletion::{DeletionRequest, DeletionStep, DeletionTarget};
pub use operator::{Actor, AuditEvent, Deletion};

/// The condition that leaves out a copy an unfinished deletion names. Such a
/// copy is gone for every reader and writer, though its row stays until its
/// deletion finishes.
const NOT_BEING_DELETED: &str =
    "NOT EXISTS (SELECT 1 FROM deletion_requests AS deleting WHERE deleting.athlete_id = athletes.resource_id)";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS host_settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS principals (
  principal_id TEXT PRIMARY KEY,
  issuer TEXT NOT NULL,
  subject TEXT NOT NULL,
  display_name TEXT,
  coach_id TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL,
  UNIQUE (issuer, subject)
) STRICT;
CREATE TABLE IF NOT EXISTS athletes (
  resource_id TEXT PRIMARY KEY,
  owner_principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  display_name TEXT,
  state TEXT NOT NULL CHECK (state IN ('active', 'frozen', 'retired', 'staged')),
  created_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS athletes_owner_idx ON athletes (owner_principal_id);
CREATE TABLE IF NOT EXISTS invitations (
  code_hash TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('athlete', 'grant')),
  resource_id TEXT REFERENCES athletes (resource_id),
  permissions TEXT,
  client_id TEXT,
  coach_label TEXT,
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  used_by TEXT,
  used_at TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS grants (
  grant_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL REFERENCES athletes (resource_id),
  coach_principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  client_id TEXT NOT NULL,
  permissions TEXT NOT NULL,
  coach_label TEXT,
  created_at TEXT NOT NULL,
  revoked_at TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS grants_coach_idx ON grants (coach_principal_id, client_id);
CREATE INDEX IF NOT EXISTS grants_resource_idx ON grants (resource_id);
CREATE TABLE IF NOT EXISTS app_connections (
  resource_id TEXT NOT NULL REFERENCES athletes (resource_id),
  client_id TEXT NOT NULL,
  connected_at TEXT NOT NULL,
  last_used_at TEXT NOT NULL,
  disconnected_at TEXT,
  PRIMARY KEY (resource_id, client_id)
) STRICT;
CREATE TABLE IF NOT EXISTS host_requests (
  principal_id TEXT NOT NULL,
  client_id TEXT NOT NULL,
  request_id TEXT NOT NULL,
  operation TEXT NOT NULL,
  request_digest TEXT NOT NULL,
  result_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (principal_id, client_id, request_id)
) STRICT;
CREATE TABLE IF NOT EXISTS erasure_intents (
  intent_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  reason_code TEXT NOT NULL,
  requested_at TEXT NOT NULL,
  completed_at TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS erasure_intents_resource_idx ON erasure_intents (resource_id);
CREATE TABLE IF NOT EXISTS transfers (
  transfer_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  direction TEXT NOT NULL CHECK (direction IN ('outgoing', 'incoming')),
  destination TEXT,
  manifest_digest TEXT,
  activation_hash TEXT,
  state TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
";

/// The directory step this host writes. Step 2 is 3.2.0's: the new grant
/// shape, app approvals, service grants, the access log, guardians, notices, and
/// review dates (D339–D347). Step 3 is 3.3.0's: computer links, chat app
/// approvals and consents, and page sign-ins for the hosted connector (spec
/// section 16), when each app first used its record, for apps the athlete
/// approves before their first use, and the list each erasure note names.
pub const DIRECTORY_STEP: i64 = 3;

const STEP_2: &str = "
ALTER TABLE grants ADD COLUMN recipient_kind TEXT NOT NULL DEFAULT 'person';
ALTER TABLE grants ADD COLUMN access TEXT;
ALTER TABLE grants ADD COLUMN ends_at TEXT;
ALTER TABLE grants ADD COLUMN providers TEXT;
ALTER TABLE grants ADD COLUMN single_athlete INTEGER NOT NULL DEFAULT 0;
ALTER TABLE grants ADD COLUMN created_by TEXT;
ALTER TABLE invitations ADD COLUMN access TEXT;
ALTER TABLE invitations ADD COLUMN ends_at TEXT;
ALTER TABLE app_connections ADD COLUMN main INTEGER NOT NULL DEFAULT 0;
ALTER TABLE app_connections ADD COLUMN access TEXT;
ALTER TABLE app_connections ADD COLUMN requested TEXT;
ALTER TABLE app_connections ADD COLUMN requested_at TEXT;
ALTER TABLE app_connections ADD COLUMN approved_at TEXT;
CREATE TABLE IF NOT EXISTS service_records (
  resource_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  grant_id TEXT NOT NULL,
  added_at TEXT NOT NULL,
  PRIMARY KEY (resource_id, record_id)
) STRICT;
CREATE TABLE IF NOT EXISTS access_log (
  resource_id TEXT NOT NULL,
  recipient_kind TEXT NOT NULL,
  recipient_id TEXT NOT NULL,
  client_id TEXT NOT NULL,
  category TEXT NOT NULL,
  day TEXT NOT NULL,
  reads INTEGER NOT NULL,
  last_read_at TEXT NOT NULL,
  PRIMARY KEY (resource_id, recipient_kind, recipient_id, client_id, category, day)
) STRICT;
CREATE TABLE IF NOT EXISTS guardians (
  resource_id TEXT NOT NULL,
  guardian_principal_id TEXT NOT NULL,
  control_passes_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  ended_at TEXT,
  PRIMARY KEY (resource_id, guardian_principal_id)
) STRICT;
CREATE TABLE IF NOT EXISTS guardian_invitations (
  code_hash TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  control_passes_on TEXT NOT NULL,
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  used_by TEXT,
  used_at TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS notices (
  notice_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  actor TEXT NOT NULL,
  record_id TEXT,
  revision INTEGER,
  detail TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS notices_resource_idx ON notices (resource_id, created_at);
CREATE TABLE IF NOT EXISTS access_reviews (
  resource_id TEXT PRIMARY KEY,
  reviewed_at TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS connection_status (
  resource_id TEXT NOT NULL,
  grant_id TEXT NOT NULL,
  provider TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('working', 'needs_reconnecting', 'failing')),
  reason TEXT,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (resource_id, grant_id, provider)
) STRICT;
UPDATE app_connections SET main = 1, approved_at = connected_at;
";

/// Step 3. A record is named by its database ID, which a record keeps in both
/// homes: on the athlete's computer and in a copy on the host (D380). An approval
/// or a link for one record never reaches another one, such as a replaced file.
///
/// `first_used_at` stays empty for an app the athlete approved ahead until the
/// app's own first request for the record. Only a main app that has used the
/// record counts as the owner's way in, so a mistyped client ID can never stand
/// in for it. Every app row made before this step was made by the app's own
/// request, so each one counts as used from when it connected.
///
/// `deletion_requests` holds each deletion from the account page until it is
/// finished, with the steps done so far (D401). A record has at most one,
/// and a person at most one for the whole account.
///
/// A `computer_links` row names the computer that holds the record's link by
/// its link identity, `computer_id`, a random ID that `ath mcp link` made
/// (D407). `unlinked_by` says why a row is unlinked: `page` for an unlink on
/// the account page, `deletion` for a deleted record, whose row stays unlinked
/// (D408).
///
/// An erasure note names the erasure it belongs to, `erasure_id`, the
/// revision of its record on the list the athlete confirmed,
/// `record_revision`, and for a photo or other attached file its stored name,
/// `stored_name`. `erased_at` is when the host saw the record gone. A note
/// stays unfinished while the record's file is still to be removed. So a host
/// that starts finishes an erasure only as the athlete confirmed it, and
/// removes a file it could not remove before (D428).
const STEP_3: &str = "
ALTER TABLE app_connections ADD COLUMN first_used_at TEXT;
UPDATE app_connections SET first_used_at = connected_at;
ALTER TABLE erasure_intents ADD COLUMN erasure_id TEXT;
ALTER TABLE erasure_intents ADD COLUMN record_revision INTEGER;
ALTER TABLE erasure_intents ADD COLUMN stored_name TEXT;
ALTER TABLE erasure_intents ADD COLUMN erased_at TEXT;
UPDATE erasure_intents SET erased_at = completed_at;
CREATE TABLE IF NOT EXISTS computer_links (
  link_id TEXT PRIMARY KEY,
  principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  database_id TEXT NOT NULL,
  ath_version TEXT NOT NULL,
  linked_at TEXT NOT NULL,
  last_seen_at TEXT NOT NULL,
  unlinked_at TEXT,
  computer_id TEXT,
  unlinked_by TEXT CHECK (unlinked_by IS NULL OR unlinked_by IN ('page', 'deletion')),
  UNIQUE (principal_id, database_id)
) STRICT;
CREATE TABLE IF NOT EXISTS chat_app_requests (
  code_hash TEXT PRIMARY KEY,
  principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  client_id TEXT NOT NULL,
  app_name TEXT,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS chat_app_requests_person_idx ON chat_app_requests (principal_id, client_id);
CREATE TABLE IF NOT EXISTS chat_app_approvals (
  principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  client_id TEXT NOT NULL,
  database_id TEXT NOT NULL,
  app_name TEXT,
  access TEXT NOT NULL,
  approved_at TEXT NOT NULL,
  withdrawn_at TEXT,
  PRIMARY KEY (principal_id, client_id, database_id)
) STRICT;
CREATE TABLE IF NOT EXISTS consents (
  consent_id TEXT PRIMARY KEY,
  principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  client_id TEXT NOT NULL,
  database_id TEXT NOT NULL,
  app_name TEXT,
  version TEXT NOT NULL,
  text_sha256 TEXT NOT NULL,
  disclosure TEXT NOT NULL,
  given_at TEXT NOT NULL,
  withdrawn_at TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS consents_person_idx ON consents (principal_id, given_at);
CREATE TABLE IF NOT EXISTS page_sign_ins (
  state_hash TEXT PRIMARY KEY,
  browser_hash TEXT NOT NULL,
  verifier TEXT NOT NULL,
  next TEXT NOT NULL,
  expires_at TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS page_sessions (
  session_hash TEXT PRIMARY KEY,
  principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  csrf TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS audit_log (
  event_id TEXT PRIMARY KEY,
  at TEXT NOT NULL,
  actor TEXT NOT NULL CHECK (actor IN ('chat_app', 'operator')),
  principal_id TEXT,
  client_id TEXT,
  athlete_id TEXT,
  database_id TEXT,
  action TEXT NOT NULL,
  tool TEXT,
  home TEXT CHECK (home IS NULL OR home IN ('computer', 'copy')),
  categories TEXT NOT NULL CHECK (json_valid(categories))
) STRICT;
CREATE INDEX IF NOT EXISTS audit_log_time_idx ON audit_log (at);
CREATE INDEX IF NOT EXISTS audit_log_person_idx ON audit_log (principal_id, at);
CREATE TABLE IF NOT EXISTS deletions (
  deletion_id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('record', 'account')),
  principal_id TEXT NOT NULL,
  athlete_id TEXT,
  database_id TEXT,
  deleted_at TEXT NOT NULL,
  backups_expire_at TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS deletion_requests (
  request_id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('record', 'account')),
  principal_id TEXT NOT NULL,
  athlete_id TEXT UNIQUE,
  database_id TEXT,
  shared_rows INTEGER NOT NULL CHECK (shared_rows IN (0, 1)),
  requested_at TEXT NOT NULL,
  photos_deleted_at TEXT,
  storage_deleted_at TEXT,
  CHECK (kind = 'account' OR athlete_id IS NOT NULL OR database_id IS NOT NULL)
) STRICT;
CREATE UNIQUE INDEX IF NOT EXISTS deletion_requests_link_idx ON deletion_requests (principal_id, database_id)
  WHERE kind = 'record' AND athlete_id IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS deletion_requests_account_idx ON deletion_requests (principal_id)
  WHERE kind = 'account';
";

use crate::shapes::PendingOffer;
pub use crate::shapes::Permission;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Principal {
    pub principal_id: String,
    pub issuer: String,
    pub subject: String,
    pub display_name: Option<String>,
    /// The opaque ID written into coach authorship (D255).
    pub coach_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Athlete {
    pub resource_id: String,
    pub owner_principal_id: String,
    pub display_name: Option<String>,
    pub state: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Grant {
    pub grant_id: String,
    pub resource_id: String,
    /// The recipient: a person or, for a service grant, the service.
    pub coach_principal_id: String,
    pub client_id: String,
    /// The 3.0.0 permission names whose reach `access` fully holds (D348).
    pub permissions: Vec<Permission>,
    pub coach_label: Option<String>,
    pub created_at: String,
    pub revoked_at: Option<String>,
    pub recipient_kind: RecipientKind,
    /// What the recipient may see and do (D339).
    pub access: Vec<CategoryPermission>,
    pub ends_at: Option<String>,
    /// For a service grant: the providers the service fetches (D344).
    pub providers: Vec<String>,
    /// For a service grant: the service serves this athlete only (D354).
    pub single_athlete: bool,
}

impl Grant {
    /// Whether the grant is in force at `now`.
    pub fn is_active(&self, now: &str) -> bool {
        self.revoked_at.is_none() && self.ends_at.as_deref().is_none_or(|end| end > now)
    }

    /// Whether the grant holds the converted reach of a 3.0.0 permission.
    pub fn allows(&self, permission: Permission) -> bool {
        self.revoked_at.is_none() && self.permissions.contains(&permission)
    }

    /// The access description the core filter reads, for a recipient whose
    /// own author ID is `author_id`.
    pub fn description(&self, author_id: Option<&str>) -> AccessDescription {
        AccessDescription {
            recipient_kind: self.recipient_kind,
            permissions: self.access.clone(),
            ends_at: self.ends_at.clone(),
            full: None,
            author_id: author_id.map(str::to_string),
        }
    }
}

/// An app of the owner's on one record's list (D270, D343): an app the owner has
/// used with the record, or one the athlete approved ahead, before its first use.
/// The app that creates a record, and every app connected before 3.2.0, is a main
/// app with the whole record. Another app reads only what the athlete approved.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppConnection {
    pub client_id: String,
    /// When the app joined the list, by its first use or by an approval ahead,
    /// or when it was last connected again.
    pub connected_at: String,
    /// The app's last use. For an app that has not used the record yet, the same
    /// as `connected_at`: when the app joined the list, or was last connected
    /// again. Released clients read this field as a required time (D348).
    pub last_used_at: String,
    /// The app's first own request for the record, or `None` for an app approved
    /// ahead that has not made one yet.
    pub first_used_at: Option<String>,
    pub disconnected_at: Option<String>,
    pub main: bool,
    /// What the athlete approved, or `None` while nothing is approved.
    pub access: Option<Vec<CategoryPermission>>,
    /// What the app asked for, or `None` when it asked for nothing yet.
    pub requested: Option<Vec<CategoryPermission>>,
    pub requested_at: Option<String>,
    pub approved_at: Option<String>,
}

impl AppConnection {
    /// Whether the app has made its own request for this record.
    pub fn used(&self) -> bool {
        self.first_used_at.is_some()
    }

    /// The access description of this app for its owner: the whole record for
    /// a main app, otherwise what was approved.
    pub fn description(&self) -> AccessDescription {
        if self.main {
            return AccessDescription::full();
        }
        AccessDescription {
            recipient_kind: RecipientKind::App,
            permissions: self.access.clone().unwrap_or_default(),
            ends_at: None,
            full: None,
            author_id: None,
        }
    }
}

/// How an owner's app stands with one record.
pub enum AppStanding {
    Main(AppConnection),
    Limited(AppConnection),
    Disconnected,
}

/// The result of disconnecting an app.
pub enum Disconnection {
    Done(Box<AppConnection>),
    /// The app is the record's only connected main app that has used it;
    /// disconnecting it would lock the owner out.
    LastApp,
    Unknown,
}

/// The result of marking an app as a main app, or of removing the mark.
pub enum MainChange {
    Done(Box<AppConnection>),
    /// The app is the record's only connected main app that has used it, so it
    /// keeps the mark and the owner keeps a way in.
    LastApp,
    /// The app is disconnected. The athlete must connect it again before it can
    /// be marked.
    Disconnected,
    /// The record already holds [`UNUSED_APPS_PER_RECORD`] apps that have not
    /// used it.
    TooManyUnused,
    /// Removing the mark from an app that is not on the record's list.
    Unknown,
}

/// The result of approving what an app may see and do.
pub enum Approval {
    Done(Box<AppConnection>),
    /// The record already holds [`UNUSED_APPS_PER_RECORD`] apps that have not
    /// used it.
    TooManyUnused,
}

/// How often an app's last use is written: at most once in this many seconds.
const LAST_USED_GAP: i64 = 3600;

/// The most apps one record may list that have never used it, connected or not.
/// An approval ahead takes any client ID a controller types, so without a limit
/// one controller could fill the directory with apps that never sign in.
pub const UNUSED_APPS_PER_RECORD: i64 = 20;

/// The longest client ID the host takes for an app approved ahead, in
/// characters. Sign-in providers give far shorter IDs.
pub const CLIENT_ID_LIMIT: usize = 255;

/// SQL that is true when record `?1` has a connected main app other than `?2`
/// that has used the record. Only such an app counts as the owner's way in: an
/// app approved ahead may never sign in, for example when its client ID was
/// mistyped (D270, D343).
const ANOTHER_WAY_IN: &str = "EXISTS (SELECT 1 FROM app_connections AS other
    WHERE other.resource_id = ?1 AND other.client_id <> ?2 AND other.main = 1
      AND other.disconnected_at IS NULL AND other.first_used_at IS NOT NULL)";

/// An offer an athlete made: a code a coach accepts with a named app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offer {
    pub code: String,
    pub expires_at: String,
}

#[derive(Clone)]
pub struct Directory {
    db: Db,
}

/// True for an athlete ID this host issues: `ath_` and 32 lowercase hexadecimal
/// digits. Every request's ID is checked before it reaches storage, where it becomes
/// part of a file path or a database address.
pub fn valid_resource_id(id: &str) -> bool {
    id.len() == 36
        && id.starts_with("ath_")
        && id[4..].bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// True for text that can be an app's client ID: 1 to [`CLIENT_ID_LIMIT`]
/// characters, with no control characters and no spaces at either end. The host
/// checks a client ID the athlete approves ahead, because no sign-in has shown
/// that such an app exists.
pub fn valid_client_id(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= CLIENT_ID_LIMIT && id.trim() == id && !id.chars().any(char::is_control)
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn later(seconds: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::seconds(seconds)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn hash_code(code: &str) -> String {
    hex(&Sha256::digest(code.as_bytes()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The principal ID for a sign-in's issuer and subject, as [`Directory::principal`]
/// stores it. A caller that must not create the principal row, such as the link
/// route for a person whose account was deleted, reads the ID from here.
pub(crate) fn principal_id_for(issuer: &str, subject: &str) -> String {
    format!("p_{}", &hex(&Sha256::digest(format!("{issuer}\n{subject}").as_bytes()))[..32])
}

/// A code with 244 random bits, safe to show once and store only as a hash.
pub fn new_code() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// The most erasure notes one statement writes. A note takes four values, and
/// four are shared, so a statement stays under 999 values, the limit that
/// SQLite before version 3.32 sets.
const NOTES_PER_STATEMENT: usize = 200;

/// `count` numbered SQL values from `first`: `?2, ?3, ?4`.
fn numbered(first: usize, count: usize) -> String {
    (first..first + count).map(|index| format!("?{index}")).collect::<Vec<_>>().join(", ")
}

fn t(value: &str) -> SqlValue {
    SqlValue::Text(value.to_string())
}

fn opt(value: Option<&str>) -> SqlValue {
    value.map(t).unwrap_or(SqlValue::Null)
}

fn get_text(row: &Row, index: usize) -> String {
    row.get(index).and_then(text).unwrap_or_default().to_string()
}

fn get_opt(row: &Row, index: usize) -> Option<String> {
    row.get(index).and_then(text).map(str::to_string)
}

fn permissions_text(permissions: &[Permission]) -> String {
    serde_json::to_string(permissions).expect("permissions serialize")
}

fn parse_permissions(text: &str) -> Vec<Permission> {
    serde_json::from_str(text).unwrap_or_default()
}

pub fn access_text(access: &[CategoryPermission]) -> String {
    serde_json::to_string(access).expect("category permissions serialize")
}

fn parse_access(text: &str) -> Vec<CategoryPermission> {
    serde_json::from_str(text).unwrap_or_default()
}

/// The 3.0.0 names a set of category permissions fully holds (D348).
pub fn legacy_names(access: &[CategoryPermission]) -> Vec<Permission> {
    legacy_names_held(access).into_iter().filter_map(Permission::parse).collect()
}

/// The category permissions 3.0.0 names convert to (spec section 4.9).
pub fn converted(permissions: &[Permission]) -> Vec<CategoryPermission> {
    let names: Vec<&str> = permissions.iter().map(|permission| permission.as_str()).collect();
    convert_legacy(&names).expect("every permission name converts")
}

fn get_bool(row: &Row, index: usize) -> bool {
    row.get(index).and_then(integer).unwrap_or(0) != 0
}

fn athlete(row: &Row) -> Athlete {
    Athlete {
        resource_id: get_text(row, 0),
        owner_principal_id: get_text(row, 1),
        display_name: get_opt(row, 2),
        state: get_text(row, 3),
        created_at: get_text(row, 4),
    }
}

const ATHLETE_COLUMNS: &str = "resource_id, owner_principal_id, display_name, state, created_at";
const APP_COLUMNS: &str = "client_id, connected_at, last_used_at, disconnected_at, main, access, requested, requested_at, approved_at, first_used_at";

fn app_connection(row: &Row) -> AppConnection {
    AppConnection {
        client_id: get_text(row, 0),
        connected_at: get_text(row, 1),
        last_used_at: get_text(row, 2),
        first_used_at: get_opt(row, 9),
        disconnected_at: get_opt(row, 3),
        main: get_bool(row, 4),
        access: get_opt(row, 5).map(|text| parse_access(&text)),
        requested: get_opt(row, 6).map(|text| parse_access(&text)),
        requested_at: get_opt(row, 7),
        approved_at: get_opt(row, 8),
    }
}
const GRANT_COLUMNS: &str = "grant_id, resource_id, coach_principal_id, client_id, permissions, coach_label, created_at, revoked_at, recipient_kind, access, ends_at, providers, single_athlete";

fn grant(row: &Row) -> Grant {
    let access = get_opt(row, 9).map(|text| parse_access(&text)).unwrap_or_default();
    Grant {
        grant_id: get_text(row, 0),
        resource_id: get_text(row, 1),
        coach_principal_id: get_text(row, 2),
        client_id: get_text(row, 3),
        permissions: legacy_names(&access),
        coach_label: get_opt(row, 5),
        created_at: get_text(row, 6),
        revoked_at: get_opt(row, 7),
        recipient_kind: RecipientKind::parse(&get_text(row, 8)).unwrap_or(RecipientKind::Person),
        access,
        ends_at: get_opt(row, 10),
        providers: get_opt(row, 11).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
        single_athlete: get_bool(row, 12),
    }
}

impl Directory {
    pub async fn open(db: Db) -> DbResult<Directory> {
        db.execute_script(SCHEMA).await?;
        let directory = Directory { db };
        directory.upgrade().await?;
        Ok(directory)
    }

    /// The directory's step: 1 for a directory written before 3.2.0.
    pub async fn step(&self) -> DbResult<i64> {
        Ok(self.setting("directory_step").await?.and_then(|text| text.parse().ok()).unwrap_or(1))
    }

    /// Bring the directory to [`DIRECTORY_STEP`] in one transaction, one step
    /// after another. Step 2 converts every grant to the new shape with the same
    /// reach and an all-history window, and makes every app connected so far a
    /// main app (D339, D343). Step 3 adds the connector's tables, which start
    /// empty, and marks every app on a record's list as used.
    async fn upgrade(&self) -> DbResult<()> {
        let step = self.step().await?;
        if step >= DIRECTORY_STEP {
            return Ok(());
        }
        let mut transaction = self.db.transaction().await?;
        if step < 2 {
            Self::step_2(&mut transaction).await?;
        }
        for statement in crate::db::split_statements(STEP_3)? {
            transaction.execute(&statement, Vec::new()).await?;
        }
        transaction
            .execute(
                "INSERT INTO host_settings (key, value) VALUES ('directory_step', ?1)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                vec![t(&DIRECTORY_STEP.to_string())],
            )
            .await?;
        transaction.commit().await
    }

    async fn step_2(transaction: &mut crate::db::Tx) -> DbResult<()> {
        for statement in crate::db::split_statements(STEP_2)? {
            transaction.execute(&statement, Vec::new()).await?;
        }
        let rows = transaction.query("SELECT grant_id, permissions FROM grants", Vec::new()).await?;
        for row in &rows {
            let access = converted(&parse_permissions(&get_text(row, 1)));
            transaction
                .execute(
                    "UPDATE grants SET access = ?2 WHERE grant_id = ?1",
                    vec![t(&get_text(row, 0)), t(&access_text(&access))],
                )
                .await?;
        }
        let rows = transaction
            .query("SELECT code_hash, permissions FROM invitations WHERE kind = 'grant'", Vec::new())
            .await?;
        for row in &rows {
            let access = converted(&parse_permissions(&get_text(row, 1)));
            transaction
                .execute(
                    "UPDATE invitations SET access = ?2 WHERE code_hash = ?1",
                    vec![t(&get_text(row, 0)), t(&access_text(&access))],
                )
                .await?;
        }
        Ok(())
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    /// The principal for a verified issuer and subject, as [`Directory::principal`]
    /// makes it, or `None` for a person whose account was deleted and who has not
    /// signed in on the host's own pages since: the host holds an account deletion
    /// record for them and no principal row (D408, D414).
    /// A chat app's call and an app of the host API use this, and so does a
    /// computer's link, through [`Directory::linking_principal`]. So none of
    /// them brings the person back by itself. Only the sign-in of the
    /// host's pages, such as the account page, uses [`Directory::principal`].
    /// One statement checks and makes the row, so an account deletion that
    /// finishes meanwhile is never undone.
    pub async fn principal_unless_deleted(
        &self,
        issuer: &str,
        subject: &str,
        display_name: Option<&str>,
    ) -> DbResult<Option<Principal>> {
        let principal_id = principal_id_for(issuer, subject);
        self.db
            .execute(
                "INSERT INTO principals (principal_id, issuer, subject, display_name, coach_id, created_at)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6
                 WHERE EXISTS (SELECT 1 FROM principals WHERE principal_id = ?1)
                    OR NOT EXISTS (SELECT 1 FROM deletions WHERE kind = 'account' AND principal_id = ?1)
                 ON CONFLICT (principal_id) DO UPDATE SET display_name = coalesce(excluded.display_name, principals.display_name)",
                vec![t(&principal_id), t(issuer), t(subject), opt(display_name), t(&uuid::Uuid::new_v4().to_string()), t(&now())],
            )
            .await?;
        self.principal_by_id(&principal_id).await
    }

    /// True when this person deleted their account and has not signed in on the
    /// host's own pages since: the host holds an account deletion record for
    /// them and no principal row.
    pub async fn account_deleted(&self, principal_id: &str) -> DbResult<bool> {
        let rows = self
            .db
            .query(
                "SELECT EXISTS (SELECT 1 FROM deletions WHERE kind = 'account' AND principal_id = ?1)
                    AND NOT EXISTS (SELECT 1 FROM principals WHERE principal_id = ?1)",
                vec![t(principal_id)],
            )
            .await?;
        Ok(crate::db::first_integer(&rows).unwrap_or(0) != 0)
    }

    /// The principal for a verified issuer and subject, created on first sight. The ID
    /// is derived from the issuer and subject, never from an email address (D260).
    /// It makes the person again after their account was deleted. So of the
    /// routes a person signs in to, only the sign-in of the host's own pages
    /// calls it. A chat app's call, an app of the host API, and a computer's
    /// link use [`Directory::principal_unless_deleted`]
    /// (D414).
    pub async fn principal(&self, issuer: &str, subject: &str, display_name: Option<&str>) -> DbResult<Principal> {
        let principal_id = principal_id_for(issuer, subject);
        self.db
            .execute(
                "INSERT INTO principals (principal_id, issuer, subject, display_name, coach_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (principal_id) DO UPDATE SET display_name = coalesce(excluded.display_name, principals.display_name)",
                vec![t(&principal_id), t(issuer), t(subject), opt(display_name), t(&uuid::Uuid::new_v4().to_string()), t(&now())],
            )
            .await?;
        let rows = self
            .db
            .query(
                "SELECT principal_id, issuer, subject, display_name, coach_id FROM principals WHERE principal_id = ?1",
                vec![t(&principal_id)],
            )
            .await?;
        let row = rows.first().ok_or_else(|| DbError("principal was not stored".into()))?;
        Ok(Principal {
            principal_id: get_text(row, 0),
            issuer: get_text(row, 1),
            subject: get_text(row, 2),
            display_name: get_opt(row, 3),
            coach_id: get_text(row, 4),
        })
    }

    pub async fn create_athlete(&self, owner_principal_id: &str, display_name: Option<&str>) -> DbResult<Athlete> {
        self.create_athlete_in(owner_principal_id, display_name, "active").await
    }

    /// A new athlete record in `state`: `active`, or `staged` for a record arriving
    /// from another host, which accepts only its package until it is activated (D267).
    pub async fn create_athlete_in(
        &self,
        owner_principal_id: &str,
        display_name: Option<&str>,
        state: &str,
    ) -> DbResult<Athlete> {
        let resource_id = format!("ath_{}", uuid::Uuid::new_v4().simple());
        self.db
            .execute(
                &format!("INSERT INTO athletes ({ATHLETE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5)"),
                vec![t(&resource_id), t(owner_principal_id), opt(display_name), t(state), t(&now())],
            )
            .await?;
        self.athlete(&resource_id).await?.ok_or_else(|| DbError("athlete was not stored".into()))
    }

    /// The athlete row, unless an unfinished deletion names it.
    pub async fn athlete(&self, resource_id: &str) -> DbResult<Option<Athlete>> {
        if !valid_resource_id(resource_id) {
            return Ok(None);
        }
        let rows = self
            .db
            .query(
                &format!("SELECT {ATHLETE_COLUMNS} FROM athletes WHERE resource_id = ?1 AND {NOT_BEING_DELETED}"),
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows.first().map(athlete))
    }

    /// The owner's records that are not retired, and that no unfinished
    /// deletion names.
    pub async fn athletes_owned_by(&self, principal_id: &str) -> DbResult<Vec<Athlete>> {
        let rows = self
            .db
            .query(
                &format!("SELECT {ATHLETE_COLUMNS} FROM athletes WHERE owner_principal_id = ?1 AND state <> 'retired' AND {NOT_BEING_DELETED} ORDER BY created_at, resource_id"),
                vec![t(principal_id)],
            )
            .await?;
        Ok(rows.iter().map(athlete).collect())
    }

    /// The owner's records that `client_id` may see: every one except those the owner
    /// disconnected this app from (D270).
    pub async fn athletes_owned_for_app(&self, principal_id: &str, client_id: &str) -> DbResult<Vec<Athlete>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {ATHLETE_COLUMNS} FROM athletes
                     WHERE owner_principal_id = ?1 AND state <> 'retired' AND {NOT_BEING_DELETED}
                       AND NOT EXISTS (SELECT 1 FROM app_connections AS app
                                       WHERE app.resource_id = athletes.resource_id
                                         AND app.client_id = ?2 AND app.disconnected_at IS NOT NULL)
                     ORDER BY created_at, resource_id"
                ),
                vec![t(principal_id), t(client_id)],
            )
            .await?;
        Ok(rows.iter().map(athlete).collect())
    }

    /// How the owner's app `client_id` stands with `resource_id` (D270, D343). An app
    /// joins the record's list on its first use, unless the athlete approved it
    /// ahead. A new app is a main app when the record has no connected main app
    /// that has used it, such as the app that creates the record; otherwise it
    /// reads only what the athlete approves. A disconnected app is refused. The
    /// first request of an app approved ahead marks it as used.
    pub async fn app_standing(&self, resource_id: &str, client_id: &str) -> DbResult<AppStanding> {
        let now = now();
        if self.app(resource_id, client_id).await?.is_none() {
            // An approval ahead may make the same row at the same moment. Either
            // row stays, and the update below marks it as used.
            self.db
                .execute(
                    &format!(
                        "INSERT INTO app_connections (resource_id, client_id, connected_at, last_used_at, first_used_at, main, approved_at)
                         SELECT ?1, ?2, ?3, ?3, ?3,
                                CASE WHEN {ANOTHER_WAY_IN} THEN 0 ELSE 1 END,
                                CASE WHEN {ANOTHER_WAY_IN} THEN NULL ELSE ?3 END
                         ON CONFLICT (resource_id, client_id) DO NOTHING"
                    ),
                    vec![t(resource_id), t(client_id), t(&now)],
                )
                .await?;
        }
        let Some(mut app) = self.app(resource_id, client_id).await? else {
            return Err(DbError("app connection was not stored".into()));
        };
        if app.disconnected_at.is_some() {
            return Ok(AppStanding::Disconnected);
        }
        if !app.used() {
            self.db
                .execute(
                    "UPDATE app_connections SET first_used_at = ?3, last_used_at = ?3
                     WHERE resource_id = ?1 AND client_id = ?2 AND first_used_at IS NULL AND disconnected_at IS NULL",
                    vec![t(resource_id), t(client_id), t(&now)],
                )
                .await?;
            app.first_used_at = Some(now.clone());
            app.last_used_at = now;
        } else if app.last_used_at < later(-LAST_USED_GAP) {
            self.db
                .execute(
                    "UPDATE app_connections SET last_used_at = ?3
                     WHERE resource_id = ?1 AND client_id = ?2 AND disconnected_at IS NULL",
                    vec![t(resource_id), t(client_id), t(&now)],
                )
                .await?;
        }
        Ok(if app.main { AppStanding::Main(app) } else { AppStanding::Limited(app) })
    }

    /// Put an app the record has never listed on its list, approved ahead by the
    /// athlete before the app's first use. The row is connected, with `main` and
    /// `access` as given, and `first_used_at` stays empty until the app's own first
    /// request. `connected_at` and `last_used_at` are the time of this approval,
    /// because released clients read `last_used_at` as a required time (D348). A
    /// later approval leaves both as they are. The limit check and the insert are one
    /// statement, so two approvals at once cannot pass the limit. When the record
    /// already lists the app, also by a row the app made itself at the same
    /// moment, that row stays as it is, and the caller's update applies to it.
    /// False when the record holds no row for the app afterwards, because the
    /// limit was reached.
    async fn list_app_ahead(
        &self,
        resource_id: &str,
        client_id: &str,
        now: &str,
        main: bool,
        access: Option<&[CategoryPermission]>,
    ) -> DbResult<bool> {
        self.db
            .execute(
                "INSERT INTO app_connections (resource_id, client_id, connected_at, last_used_at, main, access, approved_at)
                 SELECT ?1, ?2, ?3, ?3, ?4, ?5, ?3
                 WHERE (SELECT count(*) FROM app_connections
                        WHERE resource_id = ?1 AND first_used_at IS NULL) < ?6
                 ON CONFLICT (resource_id, client_id) DO NOTHING",
                vec![
                    t(resource_id),
                    t(client_id),
                    t(now),
                    SqlValue::Integer(i64::from(main)),
                    access.map(|access| t(&access_text(access))).unwrap_or(SqlValue::Null),
                    SqlValue::Integer(UNUSED_APPS_PER_RECORD),
                ],
            )
            .await?;
        Ok(self.app(resource_id, client_id).await?.is_some())
    }

    /// Mark an app as a main app, or remove the mark. An app the record has never
    /// listed is listed first, approved ahead, so its first use gets the whole
    /// record. The last connected main app that has used the record keeps its
    /// mark, so the owner is never locked out. An app that has not used the record
    /// never counts as that way in, because it may never sign in.
    pub async fn set_app_main(&self, resource_id: &str, client_id: &str, main: bool) -> DbResult<MainChange> {
        let now = now();
        if main {
            if !self.list_app_ahead(resource_id, client_id, &now, true, None).await? {
                return Ok(MainChange::TooManyUnused);
            }
            self.db
                .execute(
                    "UPDATE app_connections SET main = 1, approved_at = ?3
                     WHERE resource_id = ?1 AND client_id = ?2 AND disconnected_at IS NULL",
                    vec![t(resource_id), t(client_id), t(&now)],
                )
                .await?;
        } else {
            // One statement checks that another way in stays, so two changes at
            // the same moment cannot both remove one.
            self.db
                .execute(
                    &format!(
                        "UPDATE app_connections SET main = 0
                         WHERE resource_id = ?1 AND client_id = ?2
                           AND (main = 0 OR disconnected_at IS NOT NULL OR first_used_at IS NULL OR {ANOTHER_WAY_IN})"
                    ),
                    vec![t(resource_id), t(client_id)],
                )
                .await?;
        }
        Ok(match self.app(resource_id, client_id).await? {
            None => MainChange::Unknown,
            Some(app) if app.main == main => MainChange::Done(Box::new(app)),
            Some(app) if app.disconnected_at.is_some() => MainChange::Disconnected,
            Some(_) => MainChange::LastApp,
        })
    }

    /// Record what an app asks for (D343). It takes effect only when approved.
    pub async fn request_app_access(
        &self,
        resource_id: &str,
        client_id: &str,
        requested: &[CategoryPermission],
    ) -> DbResult<Option<AppConnection>> {
        self.db
            .execute(
                "UPDATE app_connections SET requested = ?3, requested_at = ?4
                 WHERE resource_id = ?1 AND client_id = ?2 AND disconnected_at IS NULL",
                vec![t(resource_id), t(client_id), t(&access_text(requested)), t(&now())],
            )
            .await?;
        self.app(resource_id, client_id).await
    }

    /// Approve what an app may see and do: the athlete's choice, which may trim
    /// the request (D343). An app the record has never listed is listed first,
    /// approved ahead, so its first use reads what the athlete chose.
    pub async fn approve_app(
        &self,
        resource_id: &str,
        client_id: &str,
        access: &[CategoryPermission],
    ) -> DbResult<Approval> {
        let now = now();
        if !self.list_app_ahead(resource_id, client_id, &now, false, Some(access)).await? {
            return Ok(Approval::TooManyUnused);
        }
        self.db
            .execute(
                "UPDATE app_connections SET access = ?3, approved_at = ?4
                 WHERE resource_id = ?1 AND client_id = ?2",
                vec![t(resource_id), t(client_id), t(&access_text(access)), t(&now)],
            )
            .await?;
        match self.app(resource_id, client_id).await? {
            Some(app) => Ok(Approval::Done(Box::new(app))),
            None => Err(DbError("app connection was not stored".into())),
        }
    }

    pub async fn app(&self, resource_id: &str, client_id: &str) -> DbResult<Option<AppConnection>> {
        let rows = self
            .db
            .query(
                &format!("SELECT {APP_COLUMNS} FROM app_connections WHERE resource_id = ?1 AND client_id = ?2"),
                vec![t(resource_id), t(client_id)],
            )
            .await?;
        Ok(rows.first().map(app_connection))
    }

    /// Every app on this record's list, connected or not: each app the owner has
    /// used with it, and each one approved ahead, in the order they joined.
    pub async fn apps(&self, resource_id: &str) -> DbResult<Vec<AppConnection>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {APP_COLUMNS} FROM app_connections WHERE resource_id = ?1 ORDER BY connected_at, client_id"
                ),
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows.iter().map(app_connection).collect())
    }

    /// Disconnect an app from a record. When this app is a main app that has used
    /// the record, one statement checks that another such app stays connected, so
    /// two disconnections at once cannot lock the owner out. A main app that has
    /// not used the record never counts as the way in that stays. Repeating a
    /// disconnection succeeds.
    pub async fn disconnect_app(&self, resource_id: &str, client_id: &str) -> DbResult<Disconnection> {
        self.db
            .execute(
                &format!(
                    "UPDATE app_connections SET disconnected_at = ?3
                     WHERE resource_id = ?1 AND client_id = ?2 AND disconnected_at IS NULL
                       AND (main = 0 OR first_used_at IS NULL OR {ANOTHER_WAY_IN})"
                ),
                vec![t(resource_id), t(client_id), t(&now())],
            )
            .await?;
        Ok(match self.app(resource_id, client_id).await? {
            None => Disconnection::Unknown,
            Some(app) if app.disconnected_at.is_some() => Disconnection::Done(Box::new(app)),
            Some(_) => Disconnection::LastApp,
        })
    }

    /// Connect a disconnected app again. `None` for an app that is not on the
    /// record's list.
    pub async fn reconnect_app(&self, resource_id: &str, client_id: &str) -> DbResult<Option<AppConnection>> {
        let now = now();
        self.db
            .execute(
                "UPDATE app_connections SET disconnected_at = NULL, connected_at = ?3, last_used_at = ?3
                 WHERE resource_id = ?1 AND client_id = ?2 AND disconnected_at IS NOT NULL",
                vec![t(resource_id), t(client_id), t(&now)],
            )
            .await?;
        self.app(resource_id, client_id).await
    }

    /// Every record on the host that is not retired, for `ath-host backup` and
    /// `ath-host migrate`. A copy that an unfinished deletion names is left
    /// out: the athlete asked to delete it, so no new backup or migration copy
    /// of it is made (D401).
    pub async fn all_athletes(&self) -> DbResult<Vec<Athlete>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {ATHLETE_COLUMNS} FROM athletes WHERE state <> 'retired' AND {NOT_BEING_DELETED} ORDER BY resource_id"
                ),
                Vec::new(),
            )
            .await?;
        Ok(rows.iter().map(athlete).collect())
    }

    pub async fn set_athlete_state(&self, resource_id: &str, from: &str, to: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE athletes SET state = ?3 WHERE resource_id = ?1 AND state = ?2",
                vec![t(resource_id), t(from), t(to)],
            )
            .await?;
        Ok(changed == 1)
    }

    /// An invitation that lets one person create their own record, used once.
    pub async fn create_athlete_invitation(&self, created_by: &str, valid_seconds: i64) -> DbResult<Offer> {
        let code = new_code();
        let expires_at = later(valid_seconds);
        self.db
            .execute(
                "INSERT INTO invitations (code_hash, kind, created_by, created_at, expires_at) VALUES (?1, 'athlete', ?2, ?3, ?4)",
                vec![t(&hash_code(&code)), t(created_by), t(&now()), t(&expires_at)],
            )
            .await?;
        Ok(Offer { code, expires_at })
    }

    /// Use an athlete invitation. False when it is unknown, used, or expired.
    pub async fn use_athlete_invitation(&self, code: &str, principal_id: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE invitations SET used_by = ?2, used_at = ?3
                 WHERE code_hash = ?1 AND kind = 'athlete' AND used_at IS NULL AND expires_at > ?3",
                vec![t(&hash_code(code)), t(principal_id), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }

    /// A grant offer for one athlete's record: what the coach may see and do, the
    /// app it must be accepted through, a label the athlete gave the coach, and an
    /// optional end date (D339, D345).
    #[allow(clippy::too_many_arguments)]
    pub async fn create_grant_offer(
        &self,
        resource_id: &str,
        access: &[CategoryPermission],
        ends_at: Option<&str>,
        client_id: &str,
        coach_label: Option<&str>,
        created_by: &str,
        valid_seconds: i64,
    ) -> DbResult<Offer> {
        let code = new_code();
        let expires_at = later(valid_seconds);
        self.db
            .execute(
                "INSERT INTO invitations (code_hash, kind, resource_id, permissions, client_id, coach_label, created_by, created_at, expires_at, access, ends_at)
                 VALUES (?1, 'grant', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                vec![
                    t(&hash_code(&code)),
                    t(resource_id),
                    t(&permissions_text(&legacy_names(access))),
                    t(client_id),
                    opt(coach_label),
                    t(created_by),
                    t(&now()),
                    t(&expires_at),
                    t(&access_text(access)),
                    opt(ends_at),
                ],
            )
            .await?;
        Ok(Offer { code, expires_at })
    }

    /// Accept a grant offer as `coach` through `client_id`. `None` when the offer is
    /// unknown, used, expired, made for another app, or made by the coach themselves.
    pub async fn accept_grant_offer(&self, code: &str, coach: &Principal, client_id: &str) -> DbResult<Option<Grant>> {
        let mut transaction = self.db.transaction().await?;
        let rows = transaction
            .query(
                "SELECT resource_id, access, client_id, coach_label, created_by, ends_at FROM invitations
                 WHERE code_hash = ?1 AND kind = 'grant' AND used_at IS NULL AND expires_at > ?2",
                vec![t(&hash_code(code)), t(&now())],
            )
            .await?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        if get_text(row, 2) != client_id || get_text(row, 4) == coach.principal_id {
            return Ok(None);
        }
        let access = parse_access(&get_text(row, 1));
        let grant_id = format!("grant_{}", uuid::Uuid::new_v4().simple());
        transaction
            .execute(
                "UPDATE invitations SET used_by = ?2, used_at = ?3 WHERE code_hash = ?1",
                vec![t(&hash_code(code)), t(&coach.principal_id), t(&now())],
            )
            .await?;
        transaction
            .execute(
                &format!("INSERT INTO grants ({GRANT_COLUMNS}, created_by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, 'person', ?8, ?9, NULL, 0, ?10)"),
                vec![
                    t(&grant_id),
                    t(&get_text(row, 0)),
                    t(&coach.principal_id),
                    t(client_id),
                    t(&permissions_text(&legacy_names(&access))),
                    opt(get_opt(row, 3).as_deref()),
                    t(&now()),
                    t(&access_text(&access)),
                    opt(get_opt(row, 5).as_deref()),
                    t(&get_text(row, 4)),
                ],
            )
            .await?;
        transaction.commit().await?;
        self.grant(&grant_id).await
    }

    /// A grant to a service: add measured data in `access`'s categories for the
    /// providers it names (D344).
    #[allow(clippy::too_many_arguments)]
    pub async fn create_service_grant(
        &self,
        resource_id: &str,
        service: &Principal,
        client_id: &str,
        access: &[CategoryPermission],
        providers: &[String],
        single_athlete: bool,
        label: Option<&str>,
        created_by: &str,
    ) -> DbResult<Grant> {
        let grant_id = format!("grant_{}", uuid::Uuid::new_v4().simple());
        self.db
            .execute(
                &format!("INSERT INTO grants ({GRANT_COLUMNS}, created_by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, 'service', ?8, NULL, ?9, ?10, ?11)"),
                vec![
                    t(&grant_id),
                    t(resource_id),
                    t(&service.principal_id),
                    t(client_id),
                    t(&permissions_text(&legacy_names(access))),
                    opt(label),
                    t(&now()),
                    t(&access_text(access)),
                    t(&serde_json::to_string(providers).expect("providers serialize")),
                    SqlValue::Integer(i64::from(single_athlete)),
                    t(created_by),
                ],
            )
            .await?;
        self.grant(&grant_id).await?.ok_or_else(|| DbError("grant was not stored".into()))
    }

    pub async fn grant(&self, grant_id: &str) -> DbResult<Option<Grant>> {
        let rows = self
            .db
            .query(&format!("SELECT {GRANT_COLUMNS} FROM grants WHERE grant_id = ?1"), vec![t(grant_id)])
            .await?;
        Ok(rows.first().map(grant))
    }

    pub async fn grants_for_athlete(&self, resource_id: &str) -> DbResult<Vec<Grant>> {
        let rows = self
            .db
            .query(
                &format!("SELECT {GRANT_COLUMNS} FROM grants WHERE resource_id = ?1 ORDER BY created_at, grant_id"),
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows.iter().map(grant).collect())
    }

    /// The coach's current grant for this athlete through this app.
    pub async fn active_grant(
        &self,
        resource_id: &str,
        coach_principal_id: &str,
        client_id: &str,
    ) -> DbResult<Option<Grant>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {GRANT_COLUMNS} FROM grants
                     WHERE resource_id = ?1 AND coach_principal_id = ?2 AND client_id = ?3 AND revoked_at IS NULL
                       AND (ends_at IS NULL OR ends_at > ?4)
                     ORDER BY created_at DESC LIMIT 1"
                ),
                vec![t(resource_id), t(coach_principal_id), t(client_id), t(&now())],
            )
            .await?;
        Ok(rows.first().map(grant))
    }

    /// Athletes who granted this coach access through this app, with the grant.
    pub async fn roster(&self, coach_principal_id: &str, client_id: &str) -> DbResult<Vec<(Athlete, Grant)>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {}, {} FROM grants g JOIN athletes a ON a.resource_id = g.resource_id
                     WHERE g.coach_principal_id = ?1 AND g.client_id = ?2 AND g.revoked_at IS NULL AND a.state <> 'retired'
                       AND NOT EXISTS (SELECT 1 FROM deletion_requests AS deleting WHERE deleting.athlete_id = a.resource_id)
                       AND (g.ends_at IS NULL OR g.ends_at > ?3)
                     ORDER BY a.resource_id",
                    ATHLETE_COLUMNS.split(", ").map(|c| format!("a.{c}")).collect::<Vec<_>>().join(", "),
                    GRANT_COLUMNS.split(", ").map(|c| format!("g.{c}")).collect::<Vec<_>>().join(", "),
                ),
                vec![t(coach_principal_id), t(client_id), t(&now())],
            )
            .await?;
        Ok(rows.iter().map(|row| (athlete(&row[..5].to_vec()), grant(&row[5..].to_vec()))).collect())
    }

    /// Mark a grant revoked. The caller raises the access epoch afterwards (D262).
    pub async fn revoke(&self, resource_id: &str, grant_id: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE grants SET revoked_at = ?3 WHERE resource_id = ?1 AND grant_id = ?2 AND revoked_at IS NULL",
                vec![t(resource_id), t(grant_id), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }

    /// Replace an active grant's access and end date. The caller has checked that
    /// nothing widens (D348). True when it changed.
    pub async fn set_access(
        &self,
        resource_id: &str,
        grant_id: &str,
        access: &[CategoryPermission],
        ends_at: Option<&str>,
    ) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE grants SET permissions = ?3, access = ?4, ends_at = ?5
                 WHERE resource_id = ?1 AND grant_id = ?2 AND revoked_at IS NULL",
                vec![
                    t(resource_id),
                    t(grant_id),
                    t(&permissions_text(&legacy_names(access))),
                    t(&access_text(access)),
                    opt(ends_at),
                ],
            )
            .await?;
        Ok(changed == 1)
    }

    /// Active service grants for one record (D344).
    pub async fn service_grants(&self, resource_id: &str) -> DbResult<Vec<Grant>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {GRANT_COLUMNS} FROM grants
                     WHERE resource_id = ?1 AND recipient_kind = 'service' AND revoked_at IS NULL
                     ORDER BY created_at, grant_id"
                ),
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows.iter().map(grant).collect())
    }

    /// Note records a service added, so it can later change or delete only those.
    pub async fn note_service_records(&self, resource_id: &str, grant_id: &str, record_ids: &[String]) -> DbResult<()> {
        for record_id in record_ids {
            self.db
                .execute(
                    "INSERT OR IGNORE INTO service_records (resource_id, record_id, grant_id, added_at) VALUES (?1, ?2, ?3, ?4)",
                    vec![t(resource_id), t(record_id), t(grant_id), t(&now())],
                )
                .await?;
        }
        Ok(())
    }

    /// Whether a service grant added this record.
    pub async fn service_added(&self, resource_id: &str, grant_id: &str, record_id: &str) -> DbResult<bool> {
        let rows = self
            .db
            .query(
                "SELECT 1 FROM service_records WHERE resource_id = ?1 AND record_id = ?2 AND grant_id = ?3",
                vec![t(resource_id), t(record_id), t(grant_id)],
            )
            .await?;
        Ok(!rows.is_empty())
    }

    pub async fn setting(&self, key: &str) -> DbResult<Option<String>> {
        let rows = self.db.query("SELECT value FROM host_settings WHERE key = ?1", vec![t(key)]).await?;
        Ok(rows.first().and_then(|row| get_opt(row, 0)))
    }

    /// Store a setting once. False when it was already set.
    pub async fn set_setting_once(&self, key: &str, value: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute("INSERT OR IGNORE INTO host_settings (key, value) VALUES (?1, ?2)", vec![t(key), t(value)])
            .await?;
        Ok(changed == 1)
    }

    pub async fn count(&self, table: &str) -> DbResult<i64> {
        let rows = self.db.query(&format!("SELECT count(*) FROM {table}"), Vec::new()).await?;
        Ok(first_integer(&rows).unwrap_or(0))
    }

    // ---- Moves between hosts (D267) ------------------------------------------

    pub async fn record_transfer(
        &self,
        transfer_id: &str,
        resource_id: &str,
        direction: &str,
        destination: Option<&str>,
        state: &str,
    ) -> DbResult<()> {
        self.db
            .execute(
                "INSERT INTO transfers (transfer_id, resource_id, direction, destination, state, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                vec![t(transfer_id), t(resource_id), t(direction), opt(destination), t(state), t(&now())],
            )
            .await?;
        Ok(())
    }

    pub async fn transfer(&self, transfer_id: &str) -> DbResult<Option<Transfer>> {
        let rows = self
            .db
            .query(
                "SELECT transfer_id, resource_id, direction, destination, manifest_digest, activation_hash, state FROM transfers WHERE transfer_id = ?1",
                vec![t(transfer_id)],
            )
            .await?;
        Ok(rows.first().map(|row| Transfer {
            transfer_id: get_text(row, 0),
            resource_id: get_text(row, 1),
            direction: get_text(row, 2),
            destination: get_opt(row, 3),
            manifest_digest: get_opt(row, 4),
            activation_hash: get_opt(row, 5),
            state: get_text(row, 6),
        }))
    }

    pub async fn update_transfer(
        &self,
        transfer_id: &str,
        from_state: &str,
        to_state: &str,
        manifest_digest: Option<&str>,
        activation_hash: Option<&str>,
    ) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE transfers SET state = ?3, manifest_digest = coalesce(?4, manifest_digest),
                   activation_hash = coalesce(?5, activation_hash), updated_at = ?6
                 WHERE transfer_id = ?1 AND state = ?2",
                vec![t(transfer_id), t(from_state), t(to_state), opt(manifest_digest), opt(activation_hash), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }

    pub async fn open_transfer_for(&self, resource_id: &str) -> DbResult<Option<Transfer>> {
        let rows = self
            .db
            .query(
                "SELECT transfer_id FROM transfers WHERE resource_id = ?1 AND state NOT IN ('aborted', 'activated', 'retired') ORDER BY created_at DESC LIMIT 1",
                vec![t(resource_id)],
            )
            .await?;
        match rows.first().and_then(|row| get_opt(row, 0)) {
            Some(id) => self.transfer(&id).await,
            None => Ok(None),
        }
    }
}

impl Directory {
    /// Record the single-use activation for a retired transfer, stored as a hash.
    pub async fn set_activation(&self, transfer_id: &str, activation: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE transfers SET activation_hash = ?2, updated_at = ?3 WHERE transfer_id = ?1 AND state = 'retired'",
                vec![t(transfer_id), t(&hash_code(activation)), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }

    /// Use an activation once. True only when the code, the destination, and the
    /// package digest all match a retired transfer that was not activated before.
    pub async fn use_activation(
        &self,
        transfer_id: &str,
        activation: &str,
        destination: &str,
        manifest_digest: &str,
    ) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE transfers SET state = 'activated', activation_hash = NULL, updated_at = ?5
                 WHERE transfer_id = ?1 AND state = 'retired' AND activation_hash = ?2
                   AND destination = ?3 AND manifest_digest = ?4",
                vec![t(transfer_id), t(&hash_code(activation)), t(destination), t(manifest_digest), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }

    /// Note an erasure before it is applied, so it is applied again after a failure
    /// or a restore from an older backup (D264).
    pub async fn record_erasure_intent(
        &self,
        resource_id: &str,
        record_id: &str,
        reason_code: &str,
    ) -> DbResult<String> {
        let intent_id = format!("erase_{}", uuid::Uuid::new_v4().simple());
        self.db
            .execute(
                "INSERT INTO erasure_intents (intent_id, resource_id, record_id, reason_code, requested_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                vec![t(&intent_id), t(resource_id), t(record_id), t(reason_code), t(&now())],
            )
            .await?;
        Ok(intent_id)
    }

    /// Note the erasure of each of these records, in one transaction, before
    /// they are erased. An erasure of one record removes the records that
    /// depend on it too, so each gets its own note: a restore from an older
    /// backup then erases a record that came to depend on the first only after
    /// that backup (D264, D427). Each note names the erasure, with an ID the
    /// notes share, and the revision the athlete confirmed, so a host that
    /// starts erases no more than that list (D428). One
    /// statement notes up to `NOTES_PER_STATEMENT` records, because a source
    /// can have thousands of dependents, and on a libSQL directory each
    /// statement is a round trip while every other write waits. The answer is
    /// the erasure's ID and the ID of each note, in the order of `records`.
    pub async fn record_erasure_intents(
        &self,
        resource_id: &str,
        records: &[NotedRecord],
        reason_code: &str,
    ) -> DbResult<(String, Vec<String>)> {
        let erasure_id = format!("erasure_{}", uuid::Uuid::new_v4().simple());
        let intents = self.note_erasures(resource_id, records, reason_code, Some(&erasure_id)).await?;
        Ok((erasure_id, intents))
    }

    /// Note the erasures that a computer sent with `ath host sync`, before
    /// the merge makes them. A note names no erasure, so a host that starts,
    /// or a restore, applies it again at any revision, as the computer erased
    /// the record (D264). It names the stored name of an attached file, so
    /// the host removes that file by its name after the merge, from the bucket
    /// too (D428). The answer is the ID of each note, in the
    /// order of `records`.
    pub async fn record_synced_erasure_intents(
        &self,
        resource_id: &str,
        records: &[NotedRecord],
        reason_code: &str,
    ) -> DbResult<Vec<String>> {
        self.note_erasures(resource_id, records, reason_code, None).await
    }

    async fn note_erasures(
        &self,
        resource_id: &str,
        records: &[NotedRecord],
        reason_code: &str,
        erasure_id: Option<&str>,
    ) -> DbResult<Vec<String>> {
        let intents: Vec<String> = records.iter().map(|_| format!("erase_{}", uuid::Uuid::new_v4().simple())).collect();
        if intents.is_empty() {
            return Ok(intents);
        }
        let requested_at = now();
        let mut transaction = self.db.transaction().await?;
        for (chunk, noted) in intents.chunks(NOTES_PER_STATEMENT).zip(records.chunks(NOTES_PER_STATEMENT)) {
            // ?1 to ?4 are the same for every row; each row adds its note, its
            // record, the revision, and the stored name of a file.
            let rows: Vec<String> = (0..chunk.len())
                .map(|row| {
                    let at = 5 + 4 * row;
                    format!("(?{at}, ?1, ?{}, ?2, ?3, ?4, ?{}, ?{})", at + 1, at + 2, at + 3)
                })
                .collect();
            let mut params = vec![t(resource_id), t(reason_code), t(&requested_at), opt(erasure_id)];
            for (intent_id, record) in chunk.iter().zip(noted) {
                params.extend([
                    t(intent_id),
                    t(&record.record_id),
                    SqlValue::Integer(record.revision as i64),
                    opt(record.stored_name.as_deref()),
                ]);
            }
            let sql = format!(
                "INSERT INTO erasure_intents (intent_id, resource_id, record_id, reason_code, requested_at, erasure_id, record_revision, stored_name) VALUES {}",
                rows.join(", ")
            );
            transaction.execute(&sql, params).await?;
        }
        transaction.commit().await?;
        Ok(intents)
    }

    pub async fn complete_erasure_intent(&self, intent_id: &str) -> DbResult<()> {
        self.db
            .execute(
                "UPDATE erasure_intents SET completed_at = ?2, erased_at = COALESCE(erased_at, ?2)
                 WHERE intent_id = ?1 AND completed_at IS NULL",
                vec![t(intent_id), t(&now())],
            )
            .await?;
        Ok(())
    }

    /// Complete these notes, in one transaction, up to `NOTES_PER_STATEMENT`
    /// in each statement. Each record is gone, and so is its file.
    pub async fn complete_erasure_intents(&self, intent_ids: &[String]) -> DbResult<()> {
        self.set_erasure_intents(
            intent_ids,
            "completed_at = ?1, erased_at = COALESCE(erased_at, ?1)",
            "completed_at IS NULL",
        )
        .await
    }

    /// Note that these records are gone while their files are still to be
    /// removed. The notes stay unfinished, so a host that starts removes the
    /// files, and a note is never taken back once its record is gone.
    pub async fn mark_erased(&self, intent_ids: &[String]) -> DbResult<()> {
        self.set_erasure_intents(intent_ids, "erased_at = COALESCE(erased_at, ?1)", "completed_at IS NULL").await
    }

    async fn set_erasure_intents(&self, intent_ids: &[String], set: &str, only: &str) -> DbResult<()> {
        if intent_ids.is_empty() {
            return Ok(());
        }
        let at = now();
        let mut transaction = self.db.transaction().await?;
        for chunk in intent_ids.chunks(NOTES_PER_STATEMENT) {
            let sql = format!(
                "UPDATE erasure_intents SET {set} WHERE {only} AND intent_id IN ({})",
                numbered(2, chunk.len())
            );
            let mut params = vec![t(&at)];
            params.extend(chunk.iter().map(|intent_id| t(intent_id)));
            transaction.execute(&sql, params).await?;
        }
        transaction.commit().await
    }

    /// Take back the notes of an erasure that erased nothing, in one
    /// transaction, so neither a host that starts nor a restore erases what
    /// the athlete was told stayed. Only an unfinished note is taken back,
    /// and never one whose record the host saw gone.
    pub async fn withdraw_erasure_intents(&self, intent_ids: &[String]) -> DbResult<()> {
        if intent_ids.is_empty() {
            return Ok(());
        }
        let mut transaction = self.db.transaction().await?;
        for chunk in intent_ids.chunks(NOTES_PER_STATEMENT) {
            let sql = format!(
                "DELETE FROM erasure_intents WHERE completed_at IS NULL AND erased_at IS NULL AND intent_id IN ({})",
                numbered(1, chunk.len())
            );
            transaction.execute(&sql, chunk.iter().map(|intent_id| t(intent_id)).collect()).await?;
        }
        transaction.commit().await
    }

    /// Every erasure ever requested for one athlete, oldest first: (intent, record, reason).
    pub async fn erasure_intents(&self, resource_id: &str) -> DbResult<Vec<(String, String, String)>> {
        let rows = self
            .db
            .query(
                "SELECT intent_id, record_id, reason_code FROM erasure_intents WHERE resource_id = ?1 ORDER BY requested_at, intent_id",
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows.iter().map(|row| (get_text(row, 0), get_text(row, 1), get_text(row, 2))).collect())
    }

    /// Erasures that were requested and never completed: (intent, athlete, record, reason).
    /// An erasure in a record that is being deleted is left out: the deletion
    /// removes the whole record, and the erasure note with it.
    pub async fn unfinished_erasure_intents(&self) -> DbResult<Vec<(String, String, String, String)>> {
        let rows = self
            .db
            .query(
                "SELECT intent_id, resource_id, record_id, reason_code FROM erasure_intents
                 WHERE completed_at IS NULL
                   AND NOT EXISTS (SELECT 1 FROM deletion_requests AS deleting WHERE deleting.athlete_id = erasure_intents.resource_id)
                 ORDER BY requested_at",
                Vec::new(),
            )
            .await?;
        Ok(rows.iter().map(|row| (get_text(row, 0), get_text(row, 1), get_text(row, 2), get_text(row, 3))).collect())
    }

    /// Every unfinished erasure note, with what it names, oldest first. A
    /// note of a record that is being deleted is left out, as above.
    pub async fn unfinished_erasure_notes(&self) -> DbResult<Vec<ErasureNote>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {NOTE_COLUMNS} FROM erasure_intents
                     WHERE completed_at IS NULL
                       AND NOT EXISTS (SELECT 1 FROM deletion_requests AS deleting WHERE deleting.athlete_id = erasure_intents.resource_id)
                     ORDER BY requested_at, intent_id"
                ),
                Vec::new(),
            )
            .await?;
        Ok(rows.iter().map(erasure_note).collect())
    }

    /// Every erasure note of one athlete, finished or not, oldest first, for a
    /// restore.
    pub async fn erasure_notes(&self, resource_id: &str) -> DbResult<Vec<ErasureNote>> {
        let rows = self
            .db
            .query(
                &format!(
                    "SELECT {NOTE_COLUMNS} FROM erasure_intents WHERE resource_id = ?1 ORDER BY requested_at, intent_id"
                ),
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows.iter().map(erasure_note).collect())
    }
}

const NOTE_COLUMNS: &str = "intent_id, resource_id, record_id, reason_code, erasure_id, record_revision, stored_name, erased_at, requested_at, completed_at";

fn erasure_note(row: &Row) -> ErasureNote {
    ErasureNote {
        intent_id: get_text(row, 0),
        resource_id: get_text(row, 1),
        record_id: get_text(row, 2),
        reason_code: get_text(row, 3),
        erasure_id: get_opt(row, 4),
        revision: row.get(5).and_then(crate::db::integer).map(|revision| revision as u64),
        stored_name: get_opt(row, 6),
        erased_at: get_opt(row, 7),
        requested_at: get_text(row, 8),
        completed_at: get_opt(row, 9),
    }
}

/// One record an erasure notes before it erases: its ID, its revision on the
/// list the athlete confirmed, and the stored name of its file when it is an
/// attachment (D428).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotedRecord {
    pub record_id: String,
    pub revision: u64,
    pub stored_name: Option<String>,
}

/// One erasure note, as the directory keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureNote {
    pub intent_id: String,
    pub resource_id: String,
    pub record_id: String,
    pub reason_code: String,
    /// Shared by the notes of one erasure. `None` for a note a host wrote
    /// before 3.3.0, and for the note of an erasure a computer sent with
    /// `ath host sync`.
    pub erasure_id: Option<String>,
    /// The record's revision on the list the athlete confirmed.
    pub revision: Option<u64>,
    /// For an attachment, the stored name of its file.
    pub stored_name: Option<String>,
    /// When the host saw the record gone. An operator who restores a libSQL
    /// database clears only `completed_at`, so this stays.
    pub erased_at: Option<String>,
    pub requested_at: String,
    pub completed_at: Option<String>,
}

impl Directory {
    /// A request the host answered before, for operations that change the directory
    /// rather than a record: (operation, digest, result).
    pub async fn find_request(
        &self,
        principal_id: &str,
        client_id: &str,
        request_id: &str,
    ) -> DbResult<Option<(String, String, String)>> {
        let rows = self
            .db
            .query(
                "SELECT operation, request_digest, result_json FROM host_requests WHERE principal_id = ?1 AND client_id = ?2 AND request_id = ?3",
                vec![t(principal_id), t(client_id), t(request_id)],
            )
            .await?;
        Ok(rows.first().map(|row| (get_text(row, 0), get_text(row, 1), get_text(row, 2))))
    }

    pub async fn store_request(
        &self,
        principal_id: &str,
        client_id: &str,
        request_id: &str,
        operation: &str,
        request_digest: &str,
        result_json: &str,
    ) -> DbResult<()> {
        self.db
            .execute(
                "INSERT OR IGNORE INTO host_requests (principal_id, client_id, request_id, operation, request_digest, result_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                vec![t(principal_id), t(client_id), t(request_id), t(operation), t(request_digest), t(result_json), t(&now())],
            )
            .await?;
        Ok(())
    }

    /// Grant offers for one athlete that nobody accepted yet. The offer ID is the hash
    /// of its code; the code itself is shown only once.
    pub async fn pending_offers(&self, resource_id: &str) -> DbResult<Vec<PendingOffer>> {
        let rows = self
            .db
            .query(
                "SELECT code_hash, access, client_id, coach_label, created_at, expires_at, ends_at FROM invitations
                 WHERE kind = 'grant' AND resource_id = ?1 AND used_at IS NULL AND expires_at > ?2 ORDER BY created_at",
                vec![t(resource_id), t(&now())],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|row| {
                let access = parse_access(&get_text(row, 1));
                PendingOffer {
                    offer_id: get_text(row, 0),
                    permissions: legacy_names(&access),
                    access: Some(access),
                    ends_at: get_opt(row, 6),
                    client_id: get_text(row, 2),
                    coach_label: get_opt(row, 3),
                    created_at: get_text(row, 4),
                    expires_at: get_text(row, 5),
                }
            })
            .collect())
    }

    /// Cancel a pending offer. False when it is unknown, used, or for another athlete.
    pub async fn cancel_offer(&self, resource_id: &str, offer_id: &str) -> DbResult<bool> {
        let changed = self
            .db
            .execute(
                "UPDATE invitations SET used_by = 'cancelled', used_at = ?3
                 WHERE code_hash = ?2 AND resource_id = ?1 AND kind = 'grant' AND used_at IS NULL",
                vec![t(resource_id), t(offer_id), t(&now())],
            )
            .await?;
        Ok(changed == 1)
    }
}

/// Reads one recipient made of one category on one day (D345).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccessLogEntry {
    pub recipient_kind: String,
    pub recipient_id: String,
    pub client_id: String,
    pub category: String,
    pub day: String,
    pub reads: i64,
    pub last_read_at: String,
}

/// A guardian of one record (D346).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Guardian {
    pub resource_id: String,
    pub guardian_principal_id: String,
    /// The day control passes to the athlete, `YYYY-MM-DD`.
    pub control_passes_on: String,
    pub created_at: String,
    pub ended_at: Option<String>,
}

impl Guardian {
    /// Whether the guardian still has control on `today` (`YYYY-MM-DD`).
    pub fn in_control(&self, today: &str) -> bool {
        self.ended_at.is_none() && today < self.control_passes_on.as_str()
    }
}

/// Something the owner is told: a coach changed or withdrew a record, or a
/// guardian's setup passed to the athlete (D346, D347).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    pub notice_id: String,
    pub kind: String,
    pub actor: String,
    pub record_id: Option<String>,
    pub revision: Option<i64>,
    pub detail: String,
    pub created_at: String,
}

/// What a service reported about one provider connection (D344).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionStatus {
    pub grant_id: String,
    pub provider: String,
    pub state: String,
    pub reason: Option<String>,
    pub updated_at: String,
}

fn guardian(row: &Row) -> Guardian {
    Guardian {
        resource_id: get_text(row, 0),
        guardian_principal_id: get_text(row, 1),
        control_passes_on: get_text(row, 2),
        created_at: get_text(row, 3),
        ended_at: get_opt(row, 4),
    }
}

impl Directory {
    /// Count one recipient's read of some categories today (D345).
    pub async fn log_reads(
        &self,
        resource_id: &str,
        kind: RecipientKind,
        recipient_id: &str,
        client_id: &str,
        categories: &[Category],
    ) -> DbResult<()> {
        let now = now();
        let day = &now[..10];
        for category in categories {
            self.db
                .execute(
                    "INSERT INTO access_log (resource_id, recipient_kind, recipient_id, client_id, category, day, reads, last_read_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)
                     ON CONFLICT (resource_id, recipient_kind, recipient_id, client_id, category, day)
                     DO UPDATE SET reads = access_log.reads + 1, last_read_at = excluded.last_read_at",
                    vec![
                        t(resource_id),
                        t(kind.as_str()),
                        t(recipient_id),
                        t(client_id),
                        t(category.as_str()),
                        t(day),
                        t(&now),
                    ],
                )
                .await?;
        }
        Ok(())
    }

    /// The access log of one record, newest day first, between two days.
    pub async fn access_log(&self, resource_id: &str, from: &str, to: &str) -> DbResult<Vec<AccessLogEntry>> {
        let rows = self
            .db
            .query(
                "SELECT recipient_kind, recipient_id, client_id, category, day, reads, last_read_at FROM access_log
                 WHERE resource_id = ?1 AND day >= ?2 AND day <= ?3
                 ORDER BY day DESC, recipient_kind, recipient_id, client_id, category",
                vec![t(resource_id), t(from), t(to)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|row| AccessLogEntry {
                recipient_kind: get_text(row, 0),
                recipient_id: get_text(row, 1),
                client_id: get_text(row, 2),
                category: get_text(row, 3),
                day: get_text(row, 4),
                reads: row.get(5).and_then(integer).unwrap_or(0),
                last_read_at: get_text(row, 6),
            })
            .collect())
    }

    /// An invitation for a guardian, used once (D346). Only the day control
    /// passes is kept.
    pub async fn create_guardian_invitation(
        &self,
        resource_id: &str,
        control_passes_on: &str,
        created_by: &str,
        valid_seconds: i64,
    ) -> DbResult<Offer> {
        let code = new_code();
        let expires_at = later(valid_seconds);
        self.db
            .execute(
                "INSERT INTO guardian_invitations (code_hash, resource_id, control_passes_on, created_by, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                vec![t(&hash_code(&code)), t(resource_id), t(control_passes_on), t(created_by), t(&now()), t(&expires_at)],
            )
            .await?;
        Ok(Offer { code, expires_at })
    }

    /// Accept a guardian invitation. `None` when it is unknown, used, expired,
    /// or the caller made it.
    pub async fn accept_guardian_invitation(&self, code: &str, principal_id: &str) -> DbResult<Option<Guardian>> {
        let mut transaction = self.db.transaction().await?;
        let rows = transaction
            .query(
                "SELECT resource_id, control_passes_on, created_by FROM guardian_invitations
                 WHERE code_hash = ?1 AND used_at IS NULL AND expires_at > ?2",
                vec![t(&hash_code(code)), t(&now())],
            )
            .await?;
        let Some(row) = rows.first() else { return Ok(None) };
        if get_text(row, 2) == principal_id {
            return Ok(None);
        }
        let resource_id = get_text(row, 0);
        transaction
            .execute(
                "UPDATE guardian_invitations SET used_by = ?2, used_at = ?3 WHERE code_hash = ?1",
                vec![t(&hash_code(code)), t(principal_id), t(&now())],
            )
            .await?;
        transaction
            .execute(
                "INSERT INTO guardians (resource_id, guardian_principal_id, control_passes_on, created_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (resource_id, guardian_principal_id)
                 DO UPDATE SET control_passes_on = excluded.control_passes_on, ended_at = NULL",
                vec![t(&resource_id), t(principal_id), t(&get_text(row, 1)), t(&now())],
            )
            .await?;
        transaction.commit().await?;
        Ok(self.guardians(&resource_id).await?.into_iter().find(|found| found.guardian_principal_id == principal_id))
    }

    /// Every guardian a record has had.
    pub async fn guardians(&self, resource_id: &str) -> DbResult<Vec<Guardian>> {
        let rows = self
            .db
            .query(
                "SELECT resource_id, guardian_principal_id, control_passes_on, created_at, ended_at FROM guardians
                 WHERE resource_id = ?1 ORDER BY created_at",
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows.iter().map(guardian).collect())
    }

    /// End every guardianship whose day of control has come, and return them.
    pub async fn end_passed_guardianships(&self, resource_id: &str, today: &str) -> DbResult<Vec<Guardian>> {
        let passed: Vec<Guardian> = self
            .guardians(resource_id)
            .await?
            .into_iter()
            .filter(|found| found.ended_at.is_none() && today >= found.control_passes_on.as_str())
            .collect();
        for found in &passed {
            let changed = self
                .db
                .execute(
                    "UPDATE guardians SET ended_at = ?3 WHERE resource_id = ?1 AND guardian_principal_id = ?2 AND ended_at IS NULL",
                    vec![t(resource_id), t(&found.guardian_principal_id), t(&now())],
                )
                .await?;
            if changed == 0 {
                continue;
            }
        }
        Ok(passed)
    }

    /// Tell the owner something (D346, D347).
    pub async fn add_notice(
        &self,
        resource_id: &str,
        kind: &str,
        actor: &str,
        record: Option<(&str, u64)>,
        detail: &str,
    ) -> DbResult<()> {
        self.db
            .execute(
                "INSERT INTO notices (notice_id, resource_id, kind, actor, record_id, revision, detail, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                vec![
                    t(&format!("notice_{}", uuid::Uuid::new_v4().simple())),
                    t(resource_id),
                    t(kind),
                    t(actor),
                    opt(record.map(|(id, _)| id)),
                    record.map_or(SqlValue::Null, |(_, revision)| SqlValue::Integer(revision as i64)),
                    t(detail),
                    t(&now()),
                ],
            )
            .await?;
        Ok(())
    }

    /// The owner's notices, newest first.
    pub async fn notices(&self, resource_id: &str) -> DbResult<Vec<Notice>> {
        let rows = self
            .db
            .query(
                "SELECT notice_id, kind, actor, record_id, revision, detail, created_at FROM notices
                 WHERE resource_id = ?1 ORDER BY created_at DESC, notice_id",
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|row| Notice {
                notice_id: get_text(row, 0),
                kind: get_text(row, 1),
                actor: get_text(row, 2),
                record_id: get_opt(row, 3),
                revision: row.get(4).and_then(integer),
                detail: get_text(row, 5),
                created_at: get_text(row, 6),
            })
            .collect())
    }

    /// When the record's access was last reviewed (D345).
    pub async fn last_review(&self, resource_id: &str) -> DbResult<Option<String>> {
        let rows = self
            .db
            .query("SELECT reviewed_at FROM access_reviews WHERE resource_id = ?1", vec![t(resource_id)])
            .await?;
        Ok(rows.first().and_then(|row| get_opt(row, 0)))
    }

    /// Mark the record's access as reviewed now.
    pub async fn mark_reviewed(&self, resource_id: &str) -> DbResult<String> {
        let now = now();
        self.db
            .execute(
                "INSERT INTO access_reviews (resource_id, reviewed_at) VALUES (?1, ?2)
                 ON CONFLICT (resource_id) DO UPDATE SET reviewed_at = excluded.reviewed_at",
                vec![t(resource_id), t(&now)],
            )
            .await?;
        Ok(now)
    }

    /// Record what a service says about one provider connection (D344).
    pub async fn set_connection_status(
        &self,
        resource_id: &str,
        grant_id: &str,
        provider: &str,
        state: &str,
        reason: Option<&str>,
    ) -> DbResult<()> {
        self.db
            .execute(
                "INSERT INTO connection_status (resource_id, grant_id, provider, state, reason, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (resource_id, grant_id, provider)
                 DO UPDATE SET state = excluded.state, reason = excluded.reason, updated_at = excluded.updated_at",
                vec![t(resource_id), t(grant_id), t(provider), t(state), opt(reason), t(&now())],
            )
            .await?;
        Ok(())
    }

    /// What every service reported about its connections for one record.
    pub async fn connection_statuses(&self, resource_id: &str) -> DbResult<Vec<ConnectionStatus>> {
        let rows = self
            .db
            .query(
                "SELECT s.grant_id, s.provider, s.state, s.reason, s.updated_at FROM connection_status s
                 JOIN grants g ON g.grant_id = s.grant_id
                 WHERE s.resource_id = ?1 AND g.revoked_at IS NULL ORDER BY s.provider, s.grant_id",
                vec![t(resource_id)],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|row| ConnectionStatus {
                grant_id: get_text(row, 0),
                provider: get_text(row, 1),
                state: get_text(row, 2),
                reason: get_opt(row, 3),
                updated_at: get_text(row, 4),
            })
            .collect())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Transfer {
    pub transfer_id: String,
    pub resource_id: String,
    pub direction: String,
    pub destination: Option<String>,
    pub manifest_digest: Option<String>,
    pub activation_hash: Option<String>,
    pub state: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The format check for a client ID that the athlete approves ahead. A route
    /// never gets empty text, because a web address with an empty segment there
    /// matches no route, so this test covers the empty text.
    #[test]
    fn a_client_id_has_one_to_the_longest_length_and_no_control_characters_or_outer_spaces() {
        // The limit counts characters, not bytes.
        let (longest, longest_accented) = ("a".repeat(CLIENT_ID_LIMIT), "é".repeat(CLIENT_ID_LIMIT));
        for good in ["phone-app", "client_01ABC", "a", "two words", longest.as_str(), longest_accented.as_str()] {
            assert!(valid_client_id(good), "{good:?}");
        }
        let too_long = "a".repeat(CLIENT_ID_LIMIT + 1);
        for bad in [
            "",
            " ",
            "phone-app ",
            " phone-app",
            "phone\tapp",
            "phone-app\t",
            "phone\napp",
            "phone\u{7f}app",
            too_long.as_str(),
        ] {
            assert!(!valid_client_id(bad), "{bad:?}");
        }
    }
}
