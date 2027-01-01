//! A test-only sign-in provider for the phone host clients (D330).
//!
//! It answers like the WorkOS AuthKit setup in
//! `docs/developers/host/sign-in-with-workos.mdx`: OpenID
//! Connect discovery, a browser authorization endpoint that requires S256
//! PKCE, a token endpoint that exchanges the code and rotates refresh tokens,
//! and the signing keys. Access tokens name the app in `client_id`, as WorkOS
//! tokens do, and their audience is the `resource` the app asked for.
//!
//! Tokens are signed with the fixed, test-only Ed25519 key from
//! `host/tests/support/mod.rs`. Nothing here is for real accounts.
//!
//! The authorization endpoint approves at once and redirects to the app's
//! callback. `login_hint` names the person; `login_hint=cancel` answers with
//! `access_denied`, as a person who closes the sign-in page does.
//!
//! It also answers chat apps for the hosted connector (spec section 15.1). It
//! names itself in each sign-in reply (RFC 9207), and `/oauth2/register`
//! registers an app, as dynamic registration does. A token asked for the
//! connector's `/mcp` address has that address as its audience.
//!
//! Usage: `cargo run -p athleticstandard-host --example test-sign-in-provider --
//! [--listen 127.0.0.1:0] [--token-seconds 3600]`. The first line printed is
//! `issuer <url>`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Form, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const SEED: &str = "4828f8020207fb11233d01b011c5937bede2b268a8603620b80bf97e050503d0";
const PUBLIC_X: &str = "itrbr0O5BuqdMUzuGWjVxNLAdQjldIGhKq8Rxhhr3_A";

struct Pending {
    client_id: String,
    redirect_uri: String,
    challenge: String,
    resource: Option<String>,
    subject: String,
}

struct Grant {
    client_id: String,
    resource: Option<String>,
    subject: String,
}

struct Provider {
    issuer: String,
    token_seconds: u64,
    codes: Mutex<HashMap<String, Pending>>,
    refresh_tokens: Mutex<HashMap<String, Grant>>,
}

fn base64url(bytes: &[u8]) -> String {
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

fn hex_bytes(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn oauth_error(code: &str, description: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": code, "error_description": description }))).into_response()
}

impl Provider {
    fn access_token(&self, grant: &Grant) -> String {
        let mut der = hex_bytes("302e020100300506032b657004220420");
        der.extend(hex_bytes(SEED));
        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = Some("test-key".into());
        let issued = now();
        let claims = json!({
            "iss": self.issuer,
            "sub": grant.subject,
            "aud": grant.resource.clone().unwrap_or_default(),
            "client_id": grant.client_id,
            "name": grant.subject,
            "iat": issued,
            "exp": issued + self.token_seconds,
        });
        encode(&header, &claims, &EncodingKey::from_ed_der(&der)).unwrap()
    }

    fn tokens(&self, grant: Grant) -> Response {
        let access = self.access_token(&grant);
        let refresh = uuid::Uuid::new_v4().simple().to_string();
        self.refresh_tokens.lock().unwrap().insert(refresh.clone(), grant);
        Json(json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": self.token_seconds,
            "refresh_token": refresh,
        }))
        .into_response()
    }
}

async fn discovery(State(provider): State<Arc<Provider>>) -> Json<Value> {
    let issuer = &provider.issuer;
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/oauth2/authorize"),
        "token_endpoint": format!("{issuer}/oauth2/token"),
        "registration_endpoint": format!("{issuer}/oauth2/register"),
        "jwks_uri": format!("{issuer}/oauth2/jwks"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": ["openid", "profile", "email", "offline_access"],
        "authorization_response_iss_parameter_supported": true,
        "client_id_metadata_document_supported": true,
    }))
}

async fn jwks() -> Json<Value> {
    Json(
        json!({ "keys": [{ "kty": "OKP", "crv": "Ed25519", "x": PUBLIC_X, "kid": "test-key", "alg": "EdDSA", "use": "sig" }] }),
    )
}

async fn authorize(State(provider): State<Arc<Provider>>, Query(query): Query<HashMap<String, String>>) -> Response {
    let field = |key: &str| query.get(key).filter(|value| !value.is_empty()).cloned();
    let (Some(redirect_uri), Some(client_id)) = (field("redirect_uri"), field("client_id")) else {
        return oauth_error("invalid_request", "client_id and redirect_uri are required");
    };
    let state = field("state").unwrap_or_default();
    let separator = if redirect_uri.contains('?') { '&' } else { '?' };
    let redirect = |parameters: String| {
        (StatusCode::FOUND, [(header::LOCATION, format!("{redirect_uri}{separator}{parameters}"))]).into_response()
    };
    if field("response_type").as_deref() != Some("code")
        || field("code_challenge_method").as_deref() != Some("S256")
        || field("code_challenge").is_none()
        || state.is_empty()
    {
        return redirect(format!("error=invalid_request&state={state}"));
    }
    let subject = field("login_hint").unwrap_or_else(|| "person-1".into());
    if subject == "cancel" {
        return redirect(format!("error=access_denied&state={state}"));
    }
    let code = uuid::Uuid::new_v4().simple().to_string();
    provider.codes.lock().unwrap().insert(
        code.clone(),
        Pending {
            client_id,
            redirect_uri: redirect_uri.clone(),
            challenge: field("code_challenge").unwrap(),
            resource: field("resource"),
            subject,
        },
    );
    let issuer: String = url::form_urlencoded::byte_serialize(provider.issuer.as_bytes()).collect();
    redirect(format!("code={code}&state={state}&iss={issuer}"))
}

/// Register a chat app, as dynamic registration does (RFC 7591). The app gets
/// a new public client ID.
async fn register(Json(request): Json<Value>) -> Response {
    let registered = json!({
        "client_id": format!("chat-{}", uuid::Uuid::new_v4().simple()),
        "client_name": request["client_name"],
        "redirect_uris": request["redirect_uris"],
        "token_endpoint_auth_method": "none",
    });
    (StatusCode::CREATED, Json(registered)).into_response()
}

async fn token(State(provider): State<Arc<Provider>>, Form(form): Form<HashMap<String, String>>) -> Response {
    let field = |key: &str| form.get(key).cloned().unwrap_or_default();
    match field("grant_type").as_str() {
        "authorization_code" => {
            let Some(pending) = provider.codes.lock().unwrap().remove(&field("code")) else {
                return oauth_error("invalid_grant", "the code is unknown or used");
            };
            let challenge = base64url(&Sha256::digest(field("code_verifier").as_bytes()));
            if pending.client_id != field("client_id")
                || pending.redirect_uri != field("redirect_uri")
                || pending.challenge != challenge
            {
                return oauth_error("invalid_grant", "the code does not match this client, callback, or verifier");
            }
            let resource = form.get("resource").cloned().or(pending.resource);
            provider.tokens(Grant { client_id: pending.client_id, resource, subject: pending.subject })
        }
        "refresh_token" => {
            let Some(grant) = provider.refresh_tokens.lock().unwrap().remove(&field("refresh_token")) else {
                return oauth_error("invalid_grant", "the refresh token is unknown, used, or revoked");
            };
            if grant.client_id != field("client_id") {
                return oauth_error("invalid_grant", "the refresh token belongs to another client");
            }
            provider.tokens(grant)
        }
        _ => oauth_error("unsupported_grant_type", "use authorization_code or refresh_token"),
    }
}

/// Test control: forget the refresh tokens of the person `subject` names, as a
/// provider does when a person's sessions are ended, or every refresh token
/// without one. Tests that run on several devices at once name their own
/// person, so one device does not end another's sessions.
async fn revoke_all(State(provider): State<Arc<Provider>>, Query(query): Query<HashMap<String, String>>) -> StatusCode {
    let mut tokens = provider.refresh_tokens.lock().unwrap();
    match query.get("subject") {
        Some(subject) => tokens.retain(|_, grant| &grant.subject != subject),
        None => tokens.clear(),
    }
    StatusCode::NO_CONTENT
}

#[tokio::main]
async fn main() {
    let mut listen = "127.0.0.1:0".to_string();
    let mut token_seconds = 3600u64;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--listen" => listen = arguments.next().expect("--listen <address>"),
            "--token-seconds" => token_seconds = arguments.next().and_then(|n| n.parse().ok()).expect("seconds"),
            other => panic!("unknown argument {other}"),
        }
    }
    let listener = tokio::net::TcpListener::bind(&listen).await.expect("bind");
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    println!("issuer {issuer}");
    let provider = Arc::new(Provider {
        issuer,
        token_seconds,
        codes: Mutex::new(HashMap::new()),
        refresh_tokens: Mutex::new(HashMap::new()),
    });
    let router = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/.well-known/oauth-authorization-server", get(discovery))
        .route("/oauth2/jwks", get(jwks))
        .route("/oauth2/authorize", get(authorize))
        .route("/oauth2/token", post(token))
        .route("/oauth2/register", post(register))
        .route("/test/revoke-refresh-tokens", post(revoke_all))
        .with_state(provider);
    axum::serve(listener, router).await.unwrap();
}
