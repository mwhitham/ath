//! The host's configuration: a JSON file, or the same JSON in the environment
//! variable `ATH_HOST_SETTINGS`. With neither, the host reads
//! `/config/ath-host.json` if it is there (D412). Secrets
//! are never in the settings. The settings name environment variables that hold
//! them.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The environment variable that can hold the whole configuration as JSON, for a
/// platform that cannot mount a settings file, such as Railway.
pub const SETTINGS_VARIABLE: &str = "ATH_HOST_SETTINGS";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Address and port to listen on, such as `0.0.0.0:8080`.
    pub listen: String,
    /// The address clients use, such as `https://records.example.org`. It is the
    /// resource identifier in the protected-resource metadata (RFC 9728).
    pub public_url: String,
    /// The host's own folder: its directory database, staging files, and, for the
    /// directory backend, every athlete's database.
    pub data_directory: PathBuf,
    pub storage: StorageConfig,
    pub sign_in: SignInConfig,
    /// Text shown to an athlete when they connect: who runs this host and its storage
    /// (D264).
    pub operator_disclosure: String,
    /// When true, any signed-in person can create their own record. When false, a
    /// person needs an invitation from `ath-host invite`.
    #[serde(default)]
    pub open_enrollment: bool,
    #[serde(default)]
    pub limits: Limits,
    /// The age at which a guardian's control passes to the athlete (D346). Set it
    /// by local law; it is often between 13 and 18.
    #[serde(default = "Config::default_guardian_age")]
    pub guardian_age: u32,
    /// Who runs this host, how to reach them, and every service that handles
    /// athletes' data. The connector's consent page shows it (spec section 15.4).
    #[serde(default)]
    pub operator: Option<Operator>,
    /// The hosted MCP connector for chat apps at `/mcp`, its pages, and computer
    /// links (spec section 15). Without it, the host serves none of them.
    #[serde(default)]
    pub connector: Option<ConnectorConfig>,
    /// How many days `ath-host backup` keeps a backup. Each run deletes older
    /// backups in its folder, so a deleted record's backups go then too (spec
    /// section 15.4). The newest backup of each record on the host stays past
    /// this, so a record whose backup fails keeps its last good backup
    /// (D410).
    #[serde(default = "Config::default_backup_retention_days")]
    pub backup_retention_days: u32,
}

/// The operator's disclosure (spec section 15.4).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operator {
    /// The person or organization that runs this host.
    pub name: String,
    /// How an athlete reaches them, such as an email address.
    pub contact: String,
    /// Every service that handles athletes' data for this host, such as the
    /// server, the database, the file storage, and the sign-in provider.
    #[serde(default)]
    pub services: Vec<DataService>,
}

/// One service that handles athletes' data.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataService {
    pub name: String,
    /// What it does with the data, such as "stores the records".
    pub purpose: String,
}

/// The hosted connector (spec section 15).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorConfig {
    /// The client ID the sign-in provider gave the host's own pages: the
    /// approval page and the account page. Its redirect address is
    /// `<public_url>/account/callback`.
    pub pages_client_id: String,
    /// The environment variable that holds that client's secret, when the
    /// provider gave it one. Without one, the pages sign in as a public client,
    /// with PKCE only.
    #[serde(default)]
    pub pages_client_secret_env: Option<String>,
    /// The client ID of the public app that `ath mcp link` signs in with. The
    /// host names it in `/v1/capabilities`, and links only a computer whose token
    /// was issued to it. Without it, the host links no computer.
    #[serde(default)]
    pub computer_client_id: Option<String>,
    /// The scopes a chat app asks the provider for.
    #[serde(default = "ConnectorConfig::default_scopes")]
    pub scopes: Vec<String>,
    /// Tests only: the `host:port` of a file server on this machine that the
    /// host downloads photos from over plain HTTP. Never set it in real use:
    /// it lifts the rule that a photo comes from a public HTTPS address.
    #[serde(default)]
    pub test_photo_server: Option<String>,
}

impl ConnectorConfig {
    pub fn default_scopes() -> Vec<String> {
        ["openid", "profile", "email", "offline_access"].map(String::from).to_vec()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StorageConfig {
    /// Native SQLite files in `data_directory/athletes/` (D257).
    Directory,
    /// One database per athlete on a server that speaks the libSQL protocol, with
    /// attachments in an S3-compatible bucket (D257, D259, D268).
    Libsql {
        /// The database address for one athlete, with `{database}` where the database
        /// name goes, such as `libsql://{database}-myorg.turso.io`.
        url_template: String,
        /// The host's directory database.
        directory_url: String,
        /// Environment variable holding the token for every database.
        token_env: String,
        provision: Provision,
        attachments: S3Config,
    },
    /// Test stand-in for a server: each athlete's "server" database is a local file
    /// in this folder, committed to with the same guarded transaction (D268).
    LocalServer { directory: PathBuf, attachments: S3Config },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Provision {
    /// The operator creates each database before use.
    Existing,
    /// Turso's Platform API creates each database.
    Turso { organization: String, group: String, platform_token_env: String },
    /// A self-run libSQL server with namespaces creates each database through its
    /// admin address.
    SqldAdmin { admin_url: String },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct S3Config {
    /// Such as `https://<account>.r2.cloudflarestorage.com` or `https://s3.amazonaws.com`.
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key_env: String,
    pub secret_key_env: String,
    /// Path-style addresses (`endpoint/bucket/key`). Most S3-compatible services
    /// accept them.
    #[serde(default = "yes")]
    pub path_style: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignInConfig {
    /// The OpenID Connect issuer, exactly as it appears in tokens (D260).
    pub issuer: String,
    /// The audience a token for this API may name. The host API also takes a
    /// token for the host's own resource, `public_url`. With most providers this
    /// is `public_url` too. With WorkOS it is the environment's client ID,
    /// because WorkOS gives every app registered by hand that audience.
    pub audience: String,
    /// Where to read signing keys. When absent, the issuer's discovery document says.
    #[serde(default)]
    pub jwks_uri: Option<String>,
    /// Client IDs this host API accepts. When empty, any client the provider
    /// issued a token to is accepted; grants still name the client. When the
    /// audience names a whole provider environment, as WorkOS's client ID does,
    /// this list is what keeps the environment's other apps out.
    #[serde(default)]
    pub allowed_clients: Vec<String>,
    /// Client IDs that are services, such as a sync service (D344). A token issued
    /// to one of them signs in as that service, never as a person.
    #[serde(default)]
    pub service_clients: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Largest request body, such as an uploaded package or attachment.
    #[serde(default = "Limits::default_body_bytes")]
    pub body_bytes: usize,
    /// Largest number of records in one list page.
    #[serde(default = "Limits::default_page_size")]
    pub page_size: u32,
    /// How long an idle working copy is kept, in seconds (D268).
    #[serde(default = "Limits::default_working_copy_idle_seconds")]
    pub working_copy_idle_seconds: u64,
    /// Requests one signed-in person may make in a minute, through every app
    /// and chat app together (spec section 15.4).
    #[serde(default = "Limits::default_requests_per_person_per_minute")]
    pub requests_per_person_per_minute: u64,
    /// Request body bytes one signed-in person may send in a minute.
    #[serde(default = "Limits::default_request_bytes_per_person_per_minute")]
    pub request_bytes_per_person_per_minute: u64,
    /// Requests one address may make in a minute, signed in or not.
    #[serde(default = "Limits::default_requests_per_address_per_minute")]
    pub requests_per_address_per_minute: u64,
    /// Request body bytes one address may send in a minute.
    #[serde(default = "Limits::default_request_bytes_per_address_per_minute")]
    pub request_bytes_per_address_per_minute: u64,
    /// Computers one person may link at once, each with its own record.
    #[serde(default = "Limits::default_computer_links_per_person")]
    pub computer_links_per_person: usize,
    /// Take a request's address from the last `X-Forwarded-For` entry, as a
    /// proxy in front of the host writes it. Set it only when such a proxy is
    /// there, or anyone can choose their address.
    #[serde(default)]
    pub address_from_forwarded_for: bool,
}

impl Limits {
    fn default_requests_per_person_per_minute() -> u64 {
        600
    }
    fn default_request_bytes_per_person_per_minute() -> u64 {
        512 * 1024 * 1024
    }
    fn default_requests_per_address_per_minute() -> u64 {
        1200
    }
    fn default_request_bytes_per_address_per_minute() -> u64 {
        1024 * 1024 * 1024
    }
    fn default_computer_links_per_person() -> usize {
        5
    }
    fn default_body_bytes() -> usize {
        64 * 1024 * 1024
    }
    fn default_page_size() -> u32 {
        200
    }
    fn default_working_copy_idle_seconds() -> u64 {
        15 * 60
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            body_bytes: Limits::default_body_bytes(),
            page_size: Limits::default_page_size(),
            working_copy_idle_seconds: Limits::default_working_copy_idle_seconds(),
            requests_per_person_per_minute: Limits::default_requests_per_person_per_minute(),
            request_bytes_per_person_per_minute: Limits::default_request_bytes_per_person_per_minute(),
            requests_per_address_per_minute: Limits::default_requests_per_address_per_minute(),
            request_bytes_per_address_per_minute: Limits::default_request_bytes_per_address_per_minute(),
            computer_links_per_person: Limits::default_computer_links_per_person(),
            address_from_forwarded_for: false,
        }
    }
}

impl Config {
    pub fn default_backup_retention_days() -> u32 {
        30
    }

    fn default_guardian_age() -> u32 {
        18
    }

    /// Read the configuration file. A relative `data_directory` is read from the
    /// folder that holds the file.
    pub fn read(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Config::parse(&text, &path.display().to_string(), path.parent().unwrap_or(Path::new(".")))
    }

    /// The configuration in [`SETTINGS_VARIABLE`], or `None` when that variable is
    /// not set or is empty. A relative `data_directory` is read from the folder the
    /// host starts in.
    pub fn from_environment() -> Option<Result<Config, String>> {
        let text = std::env::var_os(SETTINGS_VARIABLE)?;
        if text.is_empty() {
            return None;
        }
        let Some(text) = text.to_str() else {
            return Some(Err(format!("{SETTINGS_VARIABLE} holds text that is not UTF-8")));
        };
        Some(
            std::env::current_dir()
                .map_err(|error| format!("cannot read the current folder: {error}"))
                .and_then(|folder| Config::parse(text, SETTINGS_VARIABLE, &folder)),
        )
    }

    /// Read a configuration's JSON. `origin` names where the JSON came from in an
    /// error. A relative `data_directory` is read from the folder `base`.
    pub fn parse(text: &str, origin: &str, base: &Path) -> Result<Config, String> {
        let mut config: Config =
            serde_json::from_str(text).map_err(|error| format!("{origin} is not a valid configuration: {error}"))?;
        if config.data_directory.is_relative() {
            config.data_directory = base.join(&config.data_directory);
        }
        Ok(config)
    }

    pub fn secret(name: &str) -> Result<String, String> {
        std::env::var(name).map_err(|_| format!("the environment variable {name} is not set"))
    }

    /// The public address without a trailing slash.
    pub fn public_base(&self) -> &str {
        self.public_url.trim_end_matches('/')
    }

    /// The host API's resource: `public_url` exactly as the protected-resource
    /// metadata publishes it (RFC 9728). Apps that read the metadata ask the
    /// provider for a token for this resource, so the host API takes it as an
    /// audience beside `sign_in.audience`, and the host's own pages ask for it.
    pub fn host_resource(&self) -> &str {
        &self.public_url
    }

    /// The hosted connector's address, which is also the audience of a chat
    /// app's token (spec section 15.1).
    pub fn connector_resource(&self) -> String {
        format!("{}/mcp", self.public_base())
    }
}
