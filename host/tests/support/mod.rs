//! Test servers for the host: a sign-in key server, a stand-in S3 bucket, and the host
//! itself, each on a free local port. The signing key is a fixed, test-only Ed25519
//! key built from a seed below; it signs nothing outside these tests.

#![allow(dead_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ath_host::config::{Config, Limits, S3Config, SignInConfig, StorageConfig};
use axum::body::Bytes;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde_json::{json, Value};

/// The test key's 32-byte seed and public key.
const SEED: &str = "4828f8020207fb11233d01b011c5937bede2b268a8603620b80bf97e050503d0";
const PUBLIC_X: &str = "itrbr0O5BuqdMUzuGWjVxNLAdQjldIGhKq8Rxhhr3_A";
pub const ISSUER: &str = "https://sign-in.test";
pub const AUDIENCE: &str = "https://host.test";
pub const ATHLETE_APP: &str = "athlete-app";
pub const COACH_APP: &str = "coach-app";
/// A client the test host names as a service (D344).
pub const SERVICE_APP: &str = "sync-service";

pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap())
}

fn serve(router: Router) -> SocketAddr {
    runtime().block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        address
    })
}

/// Serve a router on a loopback port, for an invented server in a test.
#[allow(dead_code)]
pub fn serve_router(router: Router) -> SocketAddr {
    serve(router)
}

/// A key server publishing the test key.
pub fn key_server() -> String {
    let jwks = json!({ "keys": [{ "kty": "OKP", "crv": "Ed25519", "x": PUBLIC_X, "kid": "test-key", "alg": "EdDSA", "use": "sig" }] });
    let address = serve(Router::new().route("/jwks.json", get(move || async move { Json(jwks.clone()) })));
    format!("http://{address}/jwks.json")
}

fn hex_bytes(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

/// An access token for `subject`, issued to `client`.
pub fn token(subject: &str, client: &str) -> String {
    token_for(AUDIENCE, subject, client)
}

/// An access token for `subject`, issued to `client`, for the host whose
/// audience is `audience`.
pub fn token_for(audience: &str, subject: &str, client: &str) -> String {
    token_with(
        json!({ "iss": ISSUER, "sub": subject, "aud": audience, "azp": client, "name": subject, "exp": far_future() }),
    )
}

pub fn token_with(claims: Value) -> String {
    let mut der = hex_bytes("302e020100300506032b657004220420");
    der.extend(hex_bytes(SEED));
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some("test-key".into());
    encode(&header, &claims, &EncodingKey::from_ed_der(&der)).unwrap()
}

pub fn far_future() -> u64 {
    (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()) + 3600
}

/// A stand-in S3 bucket: path-style PUT, GET, and DELETE, keeping objects in memory.
/// It ignores signatures; the host's signing is covered by the library it uses.
#[derive(Clone, Default)]
pub struct Bucket {
    pub objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    /// When set, every upload fails with a server error.
    pub fail_puts: Arc<std::sync::atomic::AtomicBool>,
}

pub fn bucket_server() -> (String, Bucket) {
    let bucket = Bucket::default();
    async fn put(State(bucket): State<Bucket>, UrlPath(key): UrlPath<String>, body: Bytes) -> StatusCode {
        if bucket.fail_puts.load(std::sync::atomic::Ordering::SeqCst) {
            return StatusCode::INTERNAL_SERVER_ERROR;
        }
        bucket.objects.lock().unwrap().insert(key, body.to_vec());
        StatusCode::OK
    }
    async fn get_object(State(bucket): State<Bucket>, UrlPath(key): UrlPath<String>) -> Result<Vec<u8>, StatusCode> {
        bucket.objects.lock().unwrap().get(&key).cloned().ok_or(StatusCode::NOT_FOUND)
    }
    async fn remove(State(bucket): State<Bucket>, UrlPath(key): UrlPath<String>) -> StatusCode {
        bucket.objects.lock().unwrap().remove(&key);
        StatusCode::NO_CONTENT
    }
    let router =
        Router::new().route("/test-bucket/{*key}", get(get_object).put(put).delete(remove)).with_state(bucket.clone());
    let address = serve(router);
    (format!("http://{address}"), bucket)
}

#[path = "../../../tests/temporary_root.rs"]
mod temporary_root;

/// A new private folder for one test. It is made under this run's own folder,
/// and the next run of the same test program removes it, so test runs do not
/// fill the disk (`tests/temporary_root.rs`). The path has no symbolic link in
/// it, because the library refuses paths through one.
pub fn temporary(prefix: &str) -> PathBuf {
    temporary_root::new_dir(prefix)
}

pub enum Mode<'a> {
    Directory,
    /// A real libSQL server, from the `ATH_QUALIFY_*` environment variables, with the
    /// stand-in bucket for attachments.
    Libsql {
        bucket: &'a str,
    },
    /// A local stand-in server folder shared by every host copy, and a bucket address.
    LocalServer {
        server: &'a Path,
        bucket: &'a str,
    },
}

pub fn config(data: &Path, mode: Mode<'_>, jwks: &str) -> Config {
    std::env::set_var("ATH_TEST_S3_KEY", "test");
    std::env::set_var("ATH_TEST_S3_SECRET", "test-secret");
    let test_bucket = |bucket: &str| S3Config {
        endpoint: bucket.to_string(),
        bucket: "test-bucket".into(),
        region: "test".into(),
        access_key_env: "ATH_TEST_S3_KEY".into(),
        secret_key_env: "ATH_TEST_S3_SECRET".into(),
        path_style: true,
    };
    let storage = match mode {
        Mode::Directory => StorageConfig::Directory,
        Mode::Libsql { bucket } => {
            let variable = |name: &str| {
                std::env::var(name).unwrap_or_else(|_| panic!("set {name} to run the qualification suite"))
            };
            let provision = match variable("ATH_QUALIFY_PROVISION").as_str() {
                "existing" => ath_host::config::Provision::Existing,
                other if other.starts_with("sqld-admin:") => {
                    ath_host::config::Provision::SqldAdmin { admin_url: other["sqld-admin:".len()..].to_string() }
                }
                other if other.starts_with("turso:") => {
                    let mut parts = other["turso:".len()..].splitn(2, ':');
                    ath_host::config::Provision::Turso {
                        organization: parts.next().unwrap_or_default().to_string(),
                        group: parts.next().unwrap_or("default").to_string(),
                        platform_token_env: "ATH_QUALIFY_TURSO_PLATFORM_TOKEN".into(),
                    }
                }
                other => panic!("unknown ATH_QUALIFY_PROVISION: {other}"),
            };
            StorageConfig::Libsql {
                url_template: variable("ATH_QUALIFY_LIBSQL_URL_TEMPLATE"),
                directory_url: variable("ATH_QUALIFY_LIBSQL_DIRECTORY_URL"),
                token_env: "ATH_QUALIFY_LIBSQL_TOKEN".into(),
                provision,
                attachments: test_bucket(bucket),
            }
        }
        Mode::LocalServer { server, bucket } => {
            StorageConfig::LocalServer { directory: server.to_path_buf(), attachments: test_bucket(bucket) }
        }
    };
    Config {
        listen: "127.0.0.1:0".into(),
        public_url: AUDIENCE.into(),
        data_directory: data.to_path_buf(),
        storage,
        sign_in: SignInConfig {
            issuer: ISSUER.into(),
            audience: AUDIENCE.into(),
            jwks_uri: Some(jwks.into()),
            allowed_clients: Vec::new(),
            service_clients: vec![SERVICE_APP.into()],
        },
        operator_disclosure: "Test host run by the test suite, storing records on this machine.".into(),
        open_enrollment: true,
        limits: Limits::default(),
        guardian_age: 18,
        operator: None,
        connector: None,
        backup_retention_days: 30,
    }
}

pub struct Host {
    pub url: String,
    pub state: ath_host::api::Shared,
}

pub fn host(config: Config) -> Host {
    let state = runtime().block_on(ath_host::start(config)).unwrap();
    let address = serve(ath_host::api::router(state.clone()));
    Host { url: format!("http://{address}"), state }
}

/// A test host whose public address and audience are the address it listens
/// on, as a real host's are. `ath` signs in to a host only when its sign-in
/// metadata names the address `ath` read it from (RFC 9728 section 3.3), so a
/// test that signs in through `ath` uses this host, and its tokens come from
/// [`token_for`] with the host's address.
pub fn host_at_its_address(mut config: Config) -> Host {
    runtime().block_on(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        config.public_url = url.clone();
        config.sign_in.audience = url.clone();
        let state = ath_host::start(config).await.unwrap();
        let router = ath_host::api::router(state.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Host { url, state }
    })
}

/// A response's status and JSON body (or raw bytes).
pub struct Reply {
    pub status: u16,
    pub json: Value,
    pub bytes: Vec<u8>,
    pub headers: HashMap<String, String>,
}

pub fn call(method: &str, url: &str, token: &str, body: Option<Value>, key: Option<&str>) -> Reply {
    let mut request = ureq::request(method, url).set("Authorization", &format!("Bearer {token}"));
    if let Some(key) = key {
        request = request.set("Idempotency-Key", key);
    }
    let response = match body {
        Some(body) => request.send_json(body),
        None => request.call(),
    };
    described(method, url, reply(response))
}

pub fn send_bytes(method: &str, url: &str, token: &str, bytes: &[u8]) -> Reply {
    described(
        method,
        url,
        reply(ureq::request(method, url).set("Authorization", &format!("Bearer {token}")).send_bytes(bytes)),
    )
}

/// Check a reply against the API description (D266): a success has the status and
/// body shape the operation names, and an error has the error shape. Every test
/// request is checked, so the description is tested against what the host sends.
fn described(method: &str, url: &str, reply: Reply) -> Reply {
    use ath_host::operations::{routes, Body};
    use athleticstandard::model::Shape;
    let path = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let path = &path[path.find('/').unwrap_or(path.len())..];
    let path = path.split('?').next().unwrap_or(path);
    let route = routes().into_iter().find(|route| {
        route.operation.method == method && {
            let template: Vec<&str> = route.operation.path.split('/').collect();
            let actual: Vec<&str> = path.split('/').collect();
            template.len() == actual.len() && template.iter().zip(&actual).all(|(t, a)| t.starts_with('{') || t == a)
        }
    });
    if reply.status >= 400 {
        if let Err(error) = ath_host::shapes::ErrorBody::schema().validate(&reply.json) {
            panic!("{method} {path}: the error body does not match the description: {error}\n{}", reply.json);
        }
        return reply;
    }
    let route = route.unwrap_or_else(|| panic!("{method} {path} is not in the API description"));
    assert_eq!(reply.status, route.operation.status, "{method} {path}: the described success status");
    if let Body::Json { schema, .. } = route.operation.response {
        if let Err(error) = schema().validate(&reply.json) {
            panic!("{method} {path}: the reply does not match the description: {error}\n{}", reply.json);
        }
    }
    reply
}

fn reply(response: Result<ureq::Response, ureq::Error>) -> Reply {
    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(error) => panic!("request failed: {error}"),
    };
    let status = response.status();
    let headers = response
        .headers_names()
        .into_iter()
        .filter_map(|name| response.header(&name).map(|v| (name, v.to_string())))
        .collect();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).unwrap();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Reply { status, json, bytes, headers }
}

pub fn demo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/demo-athlete")
}

/// The demo record's complete package as a zip.
pub fn demo_package_zip() -> Vec<u8> {
    let folder = temporary("ath-host-demo-package-");
    let copy = folder.join("record");
    copy_folder(&demo_root(), &copy);
    let store = athleticstandard::store::Store::open(copy.join("athlete.ath.sqlite"), Default::default()).unwrap();
    let package = folder.join("package");
    athleticstandard::package::export_package(&store, &package, &Default::default()).unwrap();
    ath_host::package_zip::pack(&package).unwrap()
}

pub fn demo_photo() -> Vec<u8> {
    std::fs::read(demo_root().join("attachments/01890f3e-e7d3-7cc0-88c8-00000000000e.png")).unwrap()
}

pub fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_folder(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// An athlete report as an owner would log it.
pub fn report(note: &str) -> Value {
    json!({
        "report_type": "note",
        "reported_at": "2026-11-21T08:00:00.000Z",
        "input_reported_at": { "timestamp_missing_reason": "not_applicable", "utc_offset_missing_reason": "not_applicable" },
        "reported_via": "text",
        "note": note,
    })
}

/// Restore an exported zip into a new local database, as a second device would, and
/// return the store.
pub fn open_on_another_device(zip: &[u8]) -> (PathBuf, athleticstandard::store::Store) {
    let folder = temporary("ath-host-device-");
    let package = folder.join("package");
    ath_host::package_zip::unpack(zip, &package).unwrap();
    let path = folder.join("device").join("athlete.ath.sqlite");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut store = athleticstandard::store::Store::create(&path, Default::default()).unwrap();
    let preview = athleticstandard::package::preview_package_import(&store, &package).unwrap();
    athleticstandard::package::apply_package_import(&mut store, &preview, &[]).unwrap();
    (path, store)
}

/// A package zip of a record with `count` invented athlete reports.
pub fn synthetic_package(count: usize) -> Vec<u8> {
    use athleticstandard::model::{RecordActor, RecordData, RecordType};
    use athleticstandard::store::{Changes, NewRecord, Store};
    let folder = temporary("ath-host-synthetic-");
    let mut store = Store::create(folder.join("record").join("athlete.ath.sqlite"), Default::default()).unwrap();
    let mut written = 0;
    while written < count {
        let batch = (count - written).min(1000);
        let creates = (0..batch)
            .map(|index| {
                let data = athleticstandard::json::parse(
                    &report(&format!("Synthetic report {}.", written + index)).to_string(),
                )
                .unwrap();
                NewRecord::new(RecordData::decode(RecordType::AthleteReport, &data).unwrap(), RecordActor::Athlete)
            })
            .collect();
        store.apply(Changes { creates, ..Changes::default() }).unwrap();
        written += batch;
    }
    let package = folder.join("package");
    athleticstandard::package::export_package(&store, &package, &Default::default()).unwrap();
    ath_host::package_zip::pack(&package).unwrap()
}

/// An invented sign-in provider for the browser sign-in (D313). `/authorize`
/// answers at once with a redirect to the app's loopback address, as a provider
/// does after the person signs in. `/token` checks the PKCE verifier against the
/// challenge, and issues a refresh token and an access token whose audience is
/// the `resource` asked for (RFC 8707), as a real provider does. With
/// [`host_at_its_address`], that is the host's own address, which it checks.
/// Returns the provider's issuer address.
pub fn sign_in_provider() -> String {
    use axum::extract::Query;
    use axum::response::{IntoResponse, Redirect};
    use sha2::{Digest, Sha256};

    /// What one code was issued for: the challenge, the app, the redirect, and
    /// the resource.
    type Issued = (String, String, String, String);
    #[derive(Clone, Default)]
    struct Codes(Arc<Mutex<HashMap<String, Issued>>>);

    fn base64_url(bytes: &[u8]) -> String {
        const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let value = (u32::from(chunk[0]) << 16)
                | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
                | u32::from(*chunk.get(2).unwrap_or(&0));
            for index in 0..=chunk.len() {
                out.push(ALPHABET[((value >> (18 - 6 * index)) & 63) as usize] as char);
            }
        }
        out
    }

    async fn authorize(
        State(codes): State<Codes>,
        Query(query): Query<HashMap<String, String>>,
    ) -> axum::response::Response {
        let resource = query.get("resource").cloned().unwrap_or_default();
        let ok = query.get("response_type").map(String::as_str) == Some("code")
            && query.get("code_challenge_method").map(String::as_str) == Some("S256")
            && !resource.is_empty();
        if !ok {
            return (StatusCode::BAD_REQUEST, "not a PKCE request for the host").into_response();
        }
        let code = uuid::Uuid::new_v4().simple().to_string();
        let redirect = query["redirect_uri"].clone();
        let issued = (query["code_challenge"].clone(), query["client_id"].clone(), redirect.clone(), resource);
        codes.0.lock().unwrap().insert(code.clone(), issued);
        Redirect::to(&format!("{redirect}?code={code}&state={}", query["state"])).into_response()
    }

    async fn token_endpoint(State(codes): State<Codes>, body: Bytes) -> axum::response::Response {
        let form: HashMap<String, String> = url::form_urlencoded::parse(&body).into_owned().collect();
        let issue = |client: &str, resource: &str| {
            Json(json!({ "access_token": token_for(resource, "athlete-1", client), "refresh_token": format!("refresh-{client}"), "expires_in": 3600, "token_type": "Bearer" }))
                .into_response()
        };
        match form.get("grant_type").map(String::as_str) {
            Some("authorization_code") => {
                let Some((challenge, client, redirect, resource)) = codes.0.lock().unwrap().remove(&form["code"])
                else {
                    return (StatusCode::BAD_REQUEST, "unknown code").into_response();
                };
                let verifier = form.get("code_verifier").cloned().unwrap_or_default();
                if base64_url(&Sha256::digest(verifier.as_bytes())) != challenge
                    || form.get("redirect_uri") != Some(&redirect)
                    || form.get("client_id") != Some(&client)
                    || form.get("resource") != Some(&resource)
                {
                    return (StatusCode::BAD_REQUEST, "the verifier does not match").into_response();
                }
                issue(&client, &resource)
            }
            Some("refresh_token")
                if form.get("refresh_token").is_some_and(|token| token.starts_with("refresh-"))
                    && form.get("resource").is_some_and(|resource| !resource.is_empty()) =>
            {
                issue(&form["client_id"], &form["resource"])
            }
            _ => (StatusCode::BAD_REQUEST, "unsupported grant").into_response(),
        }
    }

    let codes = Codes::default();
    let address = serve(
        Router::new()
            .route("/authorize", get(authorize))
            .route("/token", axum::routing::post(token_endpoint))
            .with_state(codes),
    );
    let base = format!("http://{address}");
    let metadata = json!({ "issuer": base, "authorization_endpoint": format!("{base}/authorize"), "token_endpoint": format!("{base}/token") });
    let discovery = serve(
        Router::new().route("/.well-known/openid-configuration", get(move || async move { Json(metadata.clone()) })),
    );
    // Discovery lives at its own address here; the issuer named in tokens is the
    // test host's configured issuer either way.
    format!("http://{discovery}")
}

/// The client ID of the test host's own pages at the connector's provider.
pub const PAGES_APP: &str = "host-pages";
/// The client ID `ath mcp link` signs in with at the connector's provider.
pub const COMPUTER_APP: &str = "ath-computer";

/// An invented sign-in provider for the hosted connector (spec section 18). It
/// publishes the settings Claude and ChatGPT read, signs tokens with the test
/// key, and answers the host's page sign-in. `/authorize` approves at once as
/// the person `login_hint` names, or `athlete-1`, and names itself in the reply
/// (RFC 9207). `/token` checks the PKCE verifier and gives a token whose
/// audience is the `resource` asked for. `/register` registers a chat app, as
/// dynamic registration does.
pub struct ConnectorProvider {
    /// The provider's address, which is also its issuer.
    pub issuer: String,
    /// The client IDs chat apps registered.
    pub registered: Arc<Mutex<Vec<String>>>,
    /// When set, `/token` gives this audience whatever `resource` the app
    /// asked for, as WorkOS does for an app registered by hand: such an app
    /// gets the environment's client ID.
    pub hand_made_audience: Arc<Mutex<Option<String>>>,
    /// Every `resource` an app asked for, in order.
    pub asked: Arc<Mutex<Vec<Asked>>>,
}

/// One `resource` an app asked the connector's provider for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// `authorize` or `token`.
    pub step: &'static str,
    pub client: String,
    /// The `resource` value, or `None` when the app sent none.
    pub resource: Option<String>,
}

pub fn connector_provider() -> ConnectorProvider {
    use axum::extract::Query;
    use axum::response::{IntoResponse, Redirect};
    use sha2::{Digest, Sha256};

    /// What one code was issued for.
    struct Issued {
        challenge: String,
        client: String,
        redirect: String,
        resource: Option<String>,
        subject: String,
    }
    #[derive(Clone)]
    struct Provider {
        issuer: Arc<Mutex<String>>,
        codes: Arc<Mutex<HashMap<String, Issued>>>,
        registered: Arc<Mutex<Vec<String>>>,
        hand_made_audience: Arc<Mutex<Option<String>>>,
        asked: Arc<Mutex<Vec<Asked>>>,
    }

    fn base64_url(bytes: &[u8]) -> String {
        const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk.iter().enumerate().fold(0u32, |n, (index, byte)| n | (u32::from(*byte) << (16 - 8 * index)));
            for index in 0..=chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * index)) & 63) as usize] as char);
            }
        }
        out
    }

    async fn settings(State(provider): State<Provider>) -> Json<Value> {
        let issuer = provider.issuer.lock().unwrap().clone();
        Json(json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/token"),
            "registration_endpoint": format!("{issuer}/register"),
            "jwks_uri": format!("{issuer}/jwks"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none", "client_secret_basic"],
            "scopes_supported": ["openid", "profile", "email", "offline_access"],
            "authorization_response_iss_parameter_supported": true,
            "client_id_metadata_document_supported": true,
        }))
    }

    async fn authorize(
        State(provider): State<Provider>,
        Query(query): Query<HashMap<String, String>>,
    ) -> axum::response::Response {
        let field = |key: &str| query.get(key).filter(|value| !value.is_empty()).cloned();
        let (Some(redirect), Some(client), Some(challenge), Some(state)) =
            (field("redirect_uri"), field("client_id"), field("code_challenge"), field("state"))
        else {
            return (StatusCode::BAD_REQUEST, "client_id, redirect_uri, code_challenge, and state are required")
                .into_response();
        };
        if field("response_type").as_deref() != Some("code")
            || field("code_challenge_method").as_deref() != Some("S256")
        {
            return (StatusCode::BAD_REQUEST, "not a PKCE request").into_response();
        }
        provider.asked.lock().unwrap().push(Asked {
            step: "authorize",
            client: client.clone(),
            resource: field("resource"),
        });
        let code = uuid::Uuid::new_v4().simple().to_string();
        let subject = field("login_hint").unwrap_or_else(|| "athlete-1".into());
        provider.codes.lock().unwrap().insert(
            code.clone(),
            Issued { challenge, client, redirect: redirect.clone(), resource: field("resource"), subject },
        );
        let issuer = provider.issuer.lock().unwrap().clone();
        let iss: String = url::form_urlencoded::byte_serialize(issuer.as_bytes()).collect();
        Redirect::to(&format!("{redirect}?code={code}&state={state}&iss={iss}")).into_response()
    }

    async fn token_endpoint(State(provider): State<Provider>, body: Bytes) -> axum::response::Response {
        let form: HashMap<String, String> = url::form_urlencoded::parse(&body).into_owned().collect();
        if form.get("grant_type").map(String::as_str) != Some("authorization_code") {
            return (StatusCode::BAD_REQUEST, "unsupported grant").into_response();
        }
        let Some(issued) = form.get("code").and_then(|code| provider.codes.lock().unwrap().remove(code)) else {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_grant" }))).into_response();
        };
        let verifier = form.get("code_verifier").cloned().unwrap_or_default();
        if base64_url(&Sha256::digest(verifier.as_bytes())) != issued.challenge
            || form.get("redirect_uri") != Some(&issued.redirect)
            || form.get("client_id") != Some(&issued.client)
        {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_grant" }))).into_response();
        }
        provider.asked.lock().unwrap().push(Asked {
            step: "token",
            client: issued.client.clone(),
            resource: form.get("resource").cloned(),
        });
        let issuer = provider.issuer.lock().unwrap().clone();
        let hand_made = provider.hand_made_audience.lock().unwrap().clone();
        let resource = hand_made.or(form.get("resource").cloned()).or(issued.resource).unwrap_or_default();
        let access = token_with(json!({
            "iss": issuer, "sub": issued.subject, "aud": resource, "client_id": issued.client,
            "name": issued.subject, "exp": far_future(),
        }));
        Json(json!({ "access_token": access, "token_type": "Bearer", "expires_in": 3600 })).into_response()
    }

    async fn register(State(provider): State<Provider>, Json(request): Json<Value>) -> axum::response::Response {
        let client = format!("chat-{}", uuid::Uuid::new_v4().simple());
        provider.registered.lock().unwrap().push(client.clone());
        let registered = json!({
            "client_id": client,
            "client_name": request["client_name"],
            "redirect_uris": request["redirect_uris"],
            "token_endpoint_auth_method": "none",
        });
        (StatusCode::CREATED, Json(registered)).into_response()
    }

    let provider = Provider {
        issuer: Arc::new(Mutex::new(String::new())),
        codes: Arc::new(Mutex::new(HashMap::new())),
        registered: Arc::new(Mutex::new(Vec::new())),
        hand_made_audience: Arc::new(Mutex::new(None)),
        asked: Arc::new(Mutex::new(Vec::new())),
    };
    let jwks = json!({ "keys": [{ "kty": "OKP", "crv": "Ed25519", "x": PUBLIC_X, "kid": "test-key", "alg": "EdDSA", "use": "sig" }] });
    let router = Router::new()
        .route("/.well-known/openid-configuration", get(settings))
        .route("/.well-known/oauth-authorization-server", get(settings))
        .route("/jwks", get(move || async move { Json(jwks.clone()) }))
        .route("/authorize", get(authorize))
        .route("/token", axum::routing::post(token_endpoint))
        .route("/register", axum::routing::post(register))
        .with_state(provider.clone());
    let issuer = format!("http://{}", serve(router));
    *provider.issuer.lock().unwrap() = issuer.clone();
    ConnectorProvider {
        issuer,
        registered: provider.registered,
        hand_made_audience: provider.hand_made_audience,
        asked: provider.asked,
    }
}
