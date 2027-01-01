//! The host's own pages for a person in a browser (spec sections 13.2 and
//! 15.5): sign-in, the approval and consent page, and the account page.
//!
//! The pages sign the athlete in with the host's own sign-in provider, with an
//! authorization code and PKCE, and keep a short session in a cookie that is
//! Secure, HttpOnly, and SameSite. Every form carries the session's form token.
//! The pages hold their style inline, run no script, and set a strict content
//! security policy.

use athleticstandard::access::category_info;
use athleticstandard::mcp::settings::{self, Access};
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{known_records, not_running, KnownRecord};
use crate::api::{AppState, Shared};
use crate::config::Config;
use crate::directory::{hash_code, new_code, ChatAppRequest, PageSession, SESSION_SECONDS, SIGN_IN_SECONDS};

pub(super) const SESSION_COOKIE: &str = "__Host-ath-session";
const SIGN_IN_COOKIE: &str = "__Host-ath-sign-in";

/// The version of the consent wording. It changes whenever the words do, so
/// each consent names the words the athlete read.
pub const CONSENT_VERSION: &str = "3.3.0-2";

const STYLE: &str = "body{font-family:system-ui,sans-serif;margin:0;padding:1rem;line-height:1.5;color:#1b1b1b;background:#fff}main{max-width:42rem;margin:0 auto}fieldset{border:1px solid #c8c8c8;border-radius:6px;margin:1rem 0;padding:.5rem 1rem}label{display:block;margin:.4rem 0}button{font:inherit;padding:.45rem 1rem;border-radius:6px;border:1px solid #1b1b1b;background:#1b1b1b;color:#fff;cursor:pointer}table{border-collapse:collapse;width:100%;margin:.5rem 0 1rem}td,th{text-align:left;padding:.35rem;border-bottom:1px solid #ddd;vertical-align:top}code{word-break:break-all}.note{color:#555}";

// ---- Building pages ------------------------------------------------------------

/// Text made safe to place in a page.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Base64, in the URL-safe alphabet without padding when `url` is true.
pub fn base64(bytes: &[u8], url: bool) -> String {
    let alphabet: &[u8; 64] = if url {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (index, byte)| n | (u32::from(*byte) << (16 - 8 * index)));
        for index in 0..=chunk.len() {
            out.push(alphabet[((n >> (18 - 6 * index)) & 63) as usize] as char);
        }
        if !url {
            for _ in chunk.len()..3 {
                out.push('=');
            }
        }
    }
    out
}

fn secured(mut response: Response) -> Response {
    let headers = response.headers_mut();
    let policy = format!(
        "default-src 'none'; style-src 'sha256-{}'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        base64(&Sha256::digest(STYLE.as_bytes()), false)
    );
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, policy),
        (header::X_FRAME_OPTIONS, "DENY".to_string()),
        // `same-origin` sends no address to other sites, and a form on these
        // pages still carries its real `Origin`. Under `no-referrer`, browsers
        // send every form with `Origin: null` (the Fetch standard).
        (header::REFERRER_POLICY, "same-origin".to_string()),
        (header::CACHE_CONTROL, "no-store".to_string()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
    ] {
        if let Ok(value) = HeaderValue::from_str(&value) {
            headers.insert(name, value);
        }
    }
    response
}

/// A page with this title and body. The body is HTML the caller built with
/// [`escape`].
pub fn page(status: StatusCode, title: &str, body: &str) -> Response {
    let title = escape(title);
    let html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{title} · Athletic Standard</title><style>{STYLE}</style></head><body><main><h1>{title}</h1>{body}</main></body></html>\n"
    );
    let mut response = (status, html).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    secured(response)
}

pub(super) fn message(status: StatusCode, title: &str, text: &str) -> Response {
    page(status, title, &format!("<p>{}</p>", escape(text)))
}

pub(super) fn see_other(location: &str) -> Response {
    let mut response = StatusCode::SEE_OTHER.into_response();
    if let Ok(value) = HeaderValue::from_str(location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    secured(response)
}

pub(super) fn set_cookie(response: &mut Response, name: &str, value: &str, seconds: i64) {
    let text = format!("{name}={value}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age={seconds}");
    if let Ok(value) = HeaderValue::from_str(&text) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
}

/// The value of one cookie the browser sent.
pub fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_string())
}

/// The fields of a submitted form, in order. A field may repeat.
pub(super) struct Form(Vec<(String, String)>);

impl Form {
    pub(super) fn read(body: &[u8]) -> Form {
        Form(url::form_urlencoded::parse(body).into_owned().collect())
    }

    pub(super) fn one(&self, name: &str) -> &str {
        self.0.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str()).unwrap_or_default()
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.0.iter().filter(|(key, _)| key == name).map(|(_, value)| value.clone()).collect()
    }
}

fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// A page to come back to after signing in: one of the account pages.
fn safe_next(next: &str) -> bool {
    next.starts_with("/account") && !next.contains("//") && !next.contains('\\')
}

pub(super) fn sign_in_address(next: &str) -> String {
    format!("/account/sign-in?next={}", encode(next))
}

/// The signed-in session, while it lasts.
pub(super) async fn session(state: &AppState, headers: &HeaderMap) -> Option<(String, PageSession)> {
    let key = read_cookie(headers, SESSION_COOKIE)?;
    let session = state.directory.page_session(&key).await.ok()??;
    Some((key, session))
}

/// True unless a form names another site as its origin. A browser may send no
/// `Origin`, or `Origin: null` under some privacy settings. Those are taken,
/// because the session's form token and its SameSite cookie guard every form
/// too.
fn same_origin(config: &Config, headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|value| value.to_str().ok()) else { return true };
    origin == "null"
        || url::Url::parse(config.public_base()).is_ok_and(|public| public.origin().ascii_serialization() == origin)
}

/// A form from the signed-in session: its origin and form token match.
pub(super) async fn checked_form(
    state: &AppState,
    headers: &HeaderMap,
    form: &Form,
) -> Result<PageSession, Box<Response>> {
    let Some((_, session)) = session(state, headers).await else {
        return Err(Box::new(message(
            StatusCode::UNAUTHORIZED,
            "Your session ended",
            "Sign in again on the account page, then send the form again.",
        )));
    };
    if !same_origin(&state.config, headers) || form.one("csrf").is_empty() || form.one("csrf") != session.csrf {
        return Err(Box::new(message(
            StatusCode::FORBIDDEN,
            "This form is not from this page",
            "Nothing was changed. Open the page again and use its form.",
        )));
    }
    Ok(session)
}

/// The page for a failure that changed nothing. A step that may have changed
/// something, such as a deletion that stopped partway, has its own page.
pub(super) fn failed(error: impl std::fmt::Display) -> Response {
    crate::error::log("a page", error);
    message(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Something went wrong",
        "The host could not finish. Nothing was changed. Try again later.",
    )
}

// ---- Sign-in --------------------------------------------------------------------------

/// Query parameters. Their names are listed in `operations.rs`.
#[derive(serde::Deserialize, Default)]
pub(crate) struct SignInQuery {
    next: Option<String>,
}

/// `GET /account/sign-in`: send the browser to the sign-in provider.
pub(crate) async fn sign_in(State(state): State<Shared>, Query(query): Query<SignInQuery>) -> Response {
    let Some(connector) = &state.config.connector else { return not_running() };
    let next = query.next.filter(|next| safe_next(next)).unwrap_or_else(|| "/account".to_string());
    let provider = match state.connector.provider(&state.config.sign_in.issuer).await {
        Ok(provider) => provider,
        Err(error) => return failed(error),
    };
    let Some(authorize) = provider["authorization_endpoint"].as_str() else {
        return failed("the provider's settings name no authorization_endpoint");
    };
    let code = new_code();
    let browser = new_code();
    let verifier = new_code();
    if let Err(error) = state.directory.start_page_sign_in(&code, &browser, &verifier, &next).await {
        return failed(error);
    }
    let challenge = base64(&Sha256::digest(verifier.as_bytes()), true);
    let callback = format!("{}/account/callback", state.config.public_base());
    // The pages ask for the host's own published resource, an address, and never
    // for `sign_in.audience`: on a WorkOS host that is the environment's client
    // ID, which is not an address a provider takes as a `resource`.
    let Ok(address) = url::Url::parse_with_params(
        authorize,
        [
            ("response_type", "code"),
            ("client_id", connector.pages_client_id.as_str()),
            ("redirect_uri", callback.as_str()),
            ("scope", "openid profile"),
            ("state", code.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("resource", state.config.host_resource()),
        ],
    ) else {
        return failed("the provider's authorization_endpoint is not an address");
    };
    let mut response = see_other(address.as_str());
    set_cookie(&mut response, SIGN_IN_COOKIE, &browser, SIGN_IN_SECONDS);
    response
}

/// Query parameters. Their names are listed in `operations.rs`.
#[derive(serde::Deserialize, Default)]
pub(crate) struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    iss: Option<String>,
    error: Option<String>,
}

/// Exchange the code for tokens at the provider. This blocks.
fn exchange(
    token_endpoint: &str,
    fields: &[(&str, &str)],
    client: &str,
    secret: Option<&str>,
) -> Result<Value, String> {
    let mut request = ureq::post(token_endpoint).timeout(std::time::Duration::from_secs(10));
    if let Some(secret) = secret {
        let pair = format!("{}:{}", encode(client), encode(secret));
        request = request.set("Authorization", &format!("Basic {}", base64(pair.as_bytes(), false)));
    }
    match request.send_form(fields) {
        Ok(response) => response.into_json::<Value>().map_err(|error| error.to_string()),
        Err(ureq::Error::Status(status, response)) => {
            let body: Value = response.into_json().unwrap_or(Value::Null);
            Err(format!("the provider answered {status}: {}", body["error"].as_str().unwrap_or("an error")))
        }
        Err(error) => Err(error.to_string()),
    }
}

/// `GET /account/callback`: the provider sends the browser back with a code.
pub(crate) async fn callback(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(query): Query<CallbackQuery>,
) -> Response {
    let Some(connector) = &state.config.connector else { return not_running() };
    if let Some(error) = &query.error {
        return message(
            StatusCode::BAD_REQUEST,
            "Sign-in did not finish",
            &format!("The sign-in provider answered {error}. Go back to the page you came from and try again."),
        );
    }
    let (Some(code), Some(returned)) = (&query.code, &query.state) else {
        return message(
            StatusCode::BAD_REQUEST,
            "Sign-in did not finish",
            "The sign-in reply was incomplete. Try again.",
        );
    };
    let pending = match state.directory.take_page_sign_in(returned).await {
        Ok(Some(pending)) => pending,
        Ok(None) => {
            return message(
                StatusCode::BAD_REQUEST,
                "This sign-in has expired",
                "Go back to the page you came from and sign in again.",
            )
        }
        Err(error) => return failed(error),
    };
    // The sign-in must finish in the browser that started it.
    let browser = read_cookie(&headers, SIGN_IN_COOKIE).map(|value| hash_code(&value));
    if browser.as_deref() != Some(pending.browser_hash.as_str()) {
        return message(
            StatusCode::BAD_REQUEST,
            "This sign-in started in another browser",
            "Sign in again in this browser.",
        );
    }
    let provider = match state.connector.provider(&state.config.sign_in.issuer).await {
        Ok(provider) => provider,
        Err(error) => return failed(error),
    };
    // A reply that names another provider is refused (RFC 9207).
    let issuer = &state.config.sign_in.issuer;
    let names_itself = provider["authorization_response_iss_parameter_supported"] == Value::Bool(true);
    match &query.iss {
        Some(iss) if iss != issuer => {
            return message(
                StatusCode::BAD_REQUEST,
                "Sign-in did not finish",
                "The reply came from another sign-in provider.",
            )
        }
        None if names_itself => {
            return message(
                StatusCode::BAD_REQUEST,
                "Sign-in did not finish",
                "The reply did not name its sign-in provider.",
            )
        }
        _ => {}
    }
    let Some(token_endpoint) = provider["token_endpoint"].as_str().map(str::to_string) else {
        return failed("the provider's settings name no token_endpoint");
    };
    let secret = match &connector.pages_client_secret_env {
        Some(name) => match Config::secret(name) {
            Ok(secret) => Some(secret),
            Err(error) => return failed(error),
        },
        None => None,
    };
    let callback = format!("{}/account/callback", state.config.public_base());
    let client = connector.pages_client_id.clone();
    // The same resource as at sign-in.
    let resource = state.config.host_resource().to_string();
    let code = code.clone();
    let verifier = pending.verifier.clone();
    let exchanged = tokio::task::spawn_blocking(move || {
        exchange(
            &token_endpoint,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &callback),
                ("client_id", &client),
                ("code_verifier", &verifier),
                ("resource", &resource),
            ],
            &client,
            secret.as_deref(),
        )
    })
    .await;
    let tokens = match exchanged {
        Ok(Ok(tokens)) => tokens,
        Ok(Err(error)) => {
            crate::error::log("a page sign-in", error);
            return message(
                StatusCode::BAD_GATEWAY,
                "Sign-in did not finish",
                "The sign-in provider refused the code. Try again.",
            );
        }
        Err(error) => return failed(error),
    };
    let Some(access_token) = tokens["access_token"].as_str() else {
        return message(
            StatusCode::BAD_GATEWAY,
            "Sign-in did not finish",
            "The sign-in provider sent no access token.",
        );
    };
    let verified = match state
        .verifier
        .verify_pages(access_token, state.config.host_resource(), &connector.pages_client_id)
        .await
    {
        Ok(verified) if !verified.service => verified,
        Ok(_) => {
            return message(StatusCode::FORBIDDEN, "Sign-in did not finish", "A service cannot sign in to these pages.")
        }
        Err(error) => {
            crate::error::log("a page sign-in token", &error.message);
            return message(StatusCode::BAD_GATEWAY, "Sign-in did not finish", "The host could not check the sign-in.");
        }
    };
    // This sign-in is the person acting on the host's own pages, so it makes
    // them again after their account was deleted. A chat app, an app of the
    // host API, and a computer never do (D414).
    let principal = match state.directory.principal(&verified.issuer, &verified.subject, verified.name.as_deref()).await
    {
        Ok(principal) => principal,
        Err(error) => return failed(error),
    };
    let key = match state.directory.create_page_session(&principal.principal_id).await {
        Ok(key) => key,
        Err(error) => return failed(error),
    };
    let next = if safe_next(&pending.next) { pending.next } else { "/account".to_string() };
    let mut response = see_other(&next);
    set_cookie(&mut response, SESSION_COOKIE, &key, SESSION_SECONDS);
    set_cookie(&mut response, SIGN_IN_COOKIE, "", 0);
    response
}

/// `POST /account/sign-out`.
pub(crate) async fn sign_out(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    if let Err(response) = checked_form(&state, &headers, &form).await {
        return *response;
    }
    if let Some(key) = read_cookie(&headers, SESSION_COOKIE) {
        if let Err(error) = state.directory.end_page_session(&key).await {
            return failed(error);
        }
    }
    let mut response = message(StatusCode::OK, "Signed out", "You are signed out of this host's pages.");
    set_cookie(&mut response, SESSION_COOKIE, "", 0);
    response
}

// ---- What the pages say -------------------------------------------------------------

/// The operator's disclosure: who runs the host, how to reach them, and every
/// service that handles the data (spec section 15.4).
pub fn disclosure(config: &Config) -> String {
    let mut lines = Vec::new();
    if let Some(operator) = &config.operator {
        lines.push(format!("This host is run by {}. Contact: {}.", operator.name, operator.contact));
        if !operator.services.is_empty() {
            let services: Vec<String> =
                operator.services.iter().map(|service| format!("{} ({})", service.name, service.purpose)).collect();
            lines.push(format!("Services that handle the data for this host: {}.", services.join("; ")));
        }
    }
    lines.push(config.operator_disclosure.clone());
    lines.join("\n")
}

/// The consent the athlete gives for one chat app, line by line. `app` is the
/// name the sign-in provider knows, from [`verified_app`]. Its SHA-256 is kept
/// with the consent.
pub fn consent_lines(config: &Config, app: &str) -> Vec<String> {
    let mut lines = vec![
        "Data: the parts of your Athletic Standard record you choose above. Your record holds health data, such as heart rate, sleep, recovery, and injury and illness reports.".to_string(),
        format!("Purpose: so the app the sign-in provider knows as {app} can answer your questions about your training and recovery, and save what you ask it to save when you allow changes."),
        format!("Who receives it: the company that runs the app the sign-in provider knows as {app} receives every part of your record this app reads. This host passes it between that app and your record."),
        format!("How to withdraw: on your account page at {}/account, at any time. The app then reads and saves nothing more.", config.public_base()),
    ];
    lines.extend(disclosure(config).lines().map(str::to_string));
    lines
}

fn sha256_text(lines: &[String]) -> String {
    crate::directory::hex(&Sha256::digest(lines.join("\n").as_bytes()))
}

/// The name of a chat app that the sign-in provider vouches for: the domain of
/// a client ID that is the address of the app's own description (a client ID
/// metadata document), or else the client ID. The name an app gives itself in
/// MCP is only its own claim, so it never names the app in a consent.
pub fn verified_app(client_id: &str) -> String {
    match url::Url::parse(client_id) {
        Ok(address) if matches!(address.scheme(), "https" | "http") => {
            address.host_str().map_or_else(|| client_id.to_string(), str::to_string)
        }
        _ => client_id.to_string(),
    }
}

/// The name an app gives itself, as a note that says it is the app's claim.
fn claimed_name(name: Option<&str>) -> String {
    name.map(|name| format!("It calls itself “{}”, a name the app chose and nothing checked.", escape(name)))
        .unwrap_or_default()
}

fn record_label(record: &KnownRecord) -> String {
    let homes = match (&record.copy, &record.link) {
        (Some(_), Some(_)) => "Your record, on your computer and in the copy on this host",
        (Some(_), None) => "The copy of your record on this host",
        (None, _) => "Your record on your computer",
    };
    let name = record.copy.as_ref().and_then(|athlete| athlete.display_name.clone());
    let state = match (&record.link, record.connected) {
        (Some(_), true) => ", computer linked now",
        (Some(_), false) => ", computer off now",
        (None, _) => "",
    };
    match name {
        Some(name) => format!("{homes}: {name}{state}"),
        None => format!("{homes}{state}"),
    }
}

// ---- The approval page ----------------------------------------------------------------

/// Query parameters. Their names are listed in `operations.rs`.
#[derive(serde::Deserialize, Default)]
pub(crate) struct ApproveQuery {
    request: Option<String>,
}

/// The request a link names, for the signed-in person.
async fn request_for(state: &AppState, code: &str, session: &PageSession) -> Result<ChatAppRequest, Box<Response>> {
    if let Err(error) = super::admitted(state, &session.principal_id).await {
        return Err(Box::new(message(StatusCode::FORBIDDEN, "You need an invitation", &format!("{}.", error.message))));
    }
    let request =
        match state.directory.chat_app_request(code).await {
            Ok(Some(request)) => request,
            Ok(None) => return Err(Box::new(message(
                StatusCode::NOT_FOUND,
                "This approval link has expired",
                "The link was used already, or it is more than a day old. Ask the chat app again to get a new link.",
            ))),
            Err(error) => return Err(Box::new(failed(error))),
        };
    if request.principal_id != session.principal_id {
        return Err(Box::new(message(
            StatusCode::FORBIDDEN,
            "This link belongs to someone else",
            "Sign in as the person who uses the chat app. Nothing was changed.",
        )));
    }
    Ok(request)
}

/// While a guardian decides who can see a record, chat apps are not approved
/// for it (D346).
async fn guarded(state: &AppState, record: &KnownRecord) -> Result<bool, Box<Response>> {
    let Some(athlete) = &record.copy else { return Ok(false) };
    if let Err(error) = crate::access_routes::pass_control(state, &athlete.resource_id).await {
        return Err(Box::new(failed(error)));
    }
    let today = &crate::directory::now()[..10];
    match state.directory.guardians(&athlete.resource_id).await {
        Ok(guardians) => Ok(guardians.iter().any(|guardian| guardian.in_control(today))),
        Err(error) => Err(Box::new(failed(error))),
    }
}

/// `GET /account/approve`: the approval and consent page for one chat app.
pub(crate) async fn approve_page(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(query): Query<ApproveQuery>,
) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let code = query.request.unwrap_or_default();
    let Some((_, session)) = session(&state, &headers).await else {
        return see_other(&sign_in_address(&format!("/account/approve?request={}", encode(&code))));
    };
    let request = match request_for(&state, &code, &session).await {
        Ok(request) => request,
        Err(response) => return *response,
    };
    let records = match known_records(&state, &session.principal_id).await {
        Ok(records) => records,
        Err(error) => return failed(error),
    };
    if records.is_empty() {
        return message(
            StatusCode::OK,
            "You have no record here yet",
            &format!("To chat about the record on your computer, run `ath mcp link {}` on it. To keep a copy on this host, run `ath host connect` on the computer. Then ask the chat app again.", state.config.public_base()),
        );
    }
    let app = verified_app(&request.client_id);
    let mut body = format!(
        "<p>A chat app asks to use your Athletic Standard record through this host. The sign-in provider knows it as <code>{}</code>, with the client ID <code>{}</code>. {} Approve it only if you started this in your own chat.</p><form method=\"post\" action=\"/account/approve\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"request\" value=\"{}\">",
        escape(&app),
        escape(&request.client_id),
        claimed_name(request.app_name.as_deref()),
        escape(&session.csrf),
        escape(&code)
    );
    body.push_str("<fieldset><legend>Which record</legend>");
    for (index, record) in records.iter().enumerate() {
        body.push_str(&format!(
            "<label><input type=\"radio\" name=\"record\" value=\"{}\"{}> {} <span class=\"note\">(database ID <code>{}</code>)</span></label>",
            escape(&record.database_id),
            if index == 0 { " checked" } else { "" },
            escape(&record_label(record)),
            escape(&record.database_id)
        ));
    }
    body.push_str("</fieldset><fieldset><legend>What it may see and do</legend>");
    for (level, text) in [
        ("full", "Full access: every tool, with your whole record, as on your own computer."),
        ("read-only", "Read only: every tool that only reads, with your whole record. It saves nothing."),
        ("choose", "Choose what to share: only the kinds of data you tick below."),
    ] {
        body.push_str(&format!(
            "<label><input type=\"radio\" name=\"level\" value=\"{level}\" required> {}</label>",
            escape(text)
        ));
    }
    body.push_str("<fieldset><legend>Data to share when you choose</legend>");
    for category in settings::shareable() {
        let info = category_info(category);
        let reveals =
            info.reveals.map(|reveals| format!(" <span class=\"note\">{}</span>", escape(reveals))).unwrap_or_default();
        body.push_str(&format!(
            "<label><input type=\"checkbox\" name=\"share\" value=\"{name}\"> <strong>{name}</strong>: {}{reveals}</label>",
            escape(info.covers),
            name = escape(category.as_str())
        ));
    }
    body.push_str("<label><input type=\"checkbox\" name=\"changes\" value=\"yes\"> Also let it add, change, and delete records of the kinds you tick.</label></fieldset></fieldset>");
    body.push_str("<fieldset><legend>What you agree to</legend><ul>");
    for line in consent_lines(&state.config, &app) {
        body.push_str(&format!("<li>{}</li>", escape(&line)));
    }
    body.push_str("</ul><label><input type=\"checkbox\" name=\"consent\" value=\"yes\" required> I agree.</label></fieldset><button type=\"submit\">Approve</button></form>");
    page(StatusCode::OK, "Approve a chat app", &body)
}

/// `POST /account/approve`: keep the athlete's choice and consent.
pub(crate) async fn approve(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    let session = match checked_form(&state, &headers, &form).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    let code = form.one("request").to_string();
    let request = match request_for(&state, &code, &session).await {
        Ok(request) => request,
        Err(response) => return *response,
    };
    let records = match known_records(&state, &session.principal_id).await {
        Ok(records) => records,
        Err(error) => return failed(error),
    };
    let Some(record) = records.iter().find(|record| record.database_id == form.one("record")) else {
        return message(StatusCode::BAD_REQUEST, "Choose a record", "Choose one of your records. Nothing was changed.");
    };
    match guarded(&state, record).await {
        Ok(true) => {
            return message(
                StatusCode::FORBIDDEN,
                "A guardian decides who can see this record",
                "While a guardian manages who can see this record, chat apps cannot be approved for it. Nothing was changed.",
            )
        }
        Ok(false) => {}
        Err(response) => return *response,
    }
    let access = match Access::parse(form.one("level"), &form.all("share"), form.one("changes") == "yes") {
        Ok(access) => access,
        Err(error) => {
            let error = error
                .replace("--access choose", "Choose what to share")
                .replace("--share", "a kind of data")
                .replace("--changes", "changes");
            return message(
                StatusCode::BAD_REQUEST,
                "Choose what the app may see",
                &format!("{error}. Nothing was changed."),
            );
        }
    };
    if form.one("consent") != "yes" {
        return message(
            StatusCode::BAD_REQUEST,
            "You did not agree",
            "The app was not approved. Open the link again if you change your mind.",
        );
    }
    let app = verified_app(&request.client_id);
    let lines = consent_lines(&state.config, &app);
    let approved = state
        .directory
        .approve_chat_app(
            &code,
            &request,
            &app,
            &record.database_id,
            &access,
            CONSENT_VERSION,
            &sha256_text(&lines),
            &disclosure(&state.config),
        )
        .await;
    if let Err(error) = approved {
        return failed(error);
    }
    message(
        StatusCode::OK,
        "The chat app is approved",
        &format!("The app the sign-in provider knows as {app} may now use your record with {}. Go back to the chat and ask again. To change what it may see, withdraw it on your account page, then ask in the chat again and choose new access.", access.describe()),
    )
}

// ---- The account page ------------------------------------------------------------------

fn short_time(time: &str) -> String {
    time.get(..16).unwrap_or(time).replace('T', " ")
}

/// `GET /account`: approved chat apps, linked computers, and consents.
pub(crate) async fn account(State(state): State<Shared>, headers: HeaderMap) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let Some((_, session)) = session(&state, &headers).await else { return see_other(&sign_in_address("/account")) };
    let person = &session.principal_id;
    let (person_row, approvals, links, consents) = match tokio::try_join!(
        state.directory.principal_by_id(person),
        state.directory.chat_app_approvals(person),
        state.directory.computer_links(person),
        state.directory.consents(person),
    ) {
        Ok(found) => found,
        Err(error) => return failed(error),
    };
    let csrf = escape(&session.csrf);
    let who = person_row.and_then(|row| row.display_name.or(Some(row.subject))).unwrap_or_default();
    let mut body = format!("<p>Signed in as {}.</p>", escape(&who));
    body.push_str("<h2>Chat apps</h2>");
    let active: Vec<_> = approvals.iter().filter(|approval| approval.withdrawn_at.is_none()).collect();
    if active.is_empty() {
        body.push_str("<p>No chat app is approved.</p>");
    } else {
        body.push_str("<table><tr><th>App</th><th>Record</th><th>Access</th><th>Approved</th><th></th></tr>");
        for approval in active {
            body.push_str(&format!(
                "<tr><td><code>{}</code><br><span class=\"note\">{}</span></td><td><code>{}</code></td><td>{}</td><td>{}</td><td><form method=\"post\" action=\"/account/apps/withdraw\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><input type=\"hidden\" name=\"client_id\" value=\"{}\"><input type=\"hidden\" name=\"record\" value=\"{}\"><button type=\"submit\">Withdraw</button></form></td></tr>",
                escape(&verified_app(&approval.client_id)),
                claimed_name(approval.app_name.as_deref()),
                escape(&approval.database_id),
                escape(&approval.access.describe()),
                escape(&short_time(&approval.approved_at)),
                escape(&approval.client_id),
                escape(&approval.database_id),
            ));
        }
        body.push_str("</table>");
    }
    body.push_str("<h2>Linked computers</h2>");
    if links.is_empty() {
        body.push_str("<p>No computer is linked. Run <code>ath mcp link</code> on a computer to link it.</p>");
    } else {
        body.push_str("<table><tr><th>Record</th><th>ath</th><th>Linked</th><th>Last seen</th><th></th></tr>");
        for link in &links {
            let connected = state
                .connector
                .links
                .connected(person, &link.database_id)
                .is_some_and(|open| open.link_id == link.link_id);
            let (action, label) =
                if link.unlinked_at.is_some() { ("allow", "Allow again") } else { ("unlink", "Unlink") };
            body.push_str(&format!(
                "<tr><td><code>{}</code><br><span class=\"note\">{}</span></td><td>{}</td><td>{}</td><td>{}</td><td><form method=\"post\" action=\"/account/computers/{action}\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><input type=\"hidden\" name=\"link_id\" value=\"{}\"><button type=\"submit\">{label}</button></form></td></tr>",
                escape(&link.database_id),
                match (&link.unlinked_at, connected) {
                    (Some(_), _) => "unlinked",
                    (None, true) => "connected now",
                    (None, false) => "off now",
                },
                escape(&link.ath_version),
                escape(&short_time(&link.linked_at)),
                escape(&short_time(&link.last_seen_at)),
                escape(&link.link_id),
            ));
        }
        body.push_str("</table>");
    }
    body.push_str("<h2>Consents</h2>");
    if consents.is_empty() {
        body.push_str("<p>You have given no consent here.</p>");
    } else {
        body.push_str("<table><tr><th>App</th><th>Record</th><th>Wording</th><th>Given</th><th>Withdrawn</th></tr>");
        for consent in &consents {
            body.push_str(&format!(
                "<tr><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape(consent.app_name.as_deref().unwrap_or("A chat app")),
                escape(&consent.database_id),
                escape(&consent.version),
                escape(&short_time(&consent.given_at)),
                escape(&consent.withdrawn_at.as_deref().map(short_time).unwrap_or_default()),
            ));
        }
        body.push_str("</table>");
    }
    body.push_str(&super::account::data_section(&state, person, &session.csrf).await);
    body.push_str(&format!(
        "<h2>Who runs this host</h2><p>{}</p>",
        escape(&disclosure(&state.config)).replace('\n', "<br>")
    ));
    body.push_str(&format!(
        "<form method=\"post\" action=\"/account/sign-out\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><button type=\"submit\">Sign out</button></form>"
    ));
    page(StatusCode::OK, "Your account", &body)
}

/// `POST /account/apps/withdraw`: withdraw a chat app's approval and consent.
pub(crate) async fn withdraw(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    let session = match checked_form(&state, &headers, &form).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    let database_id = form.one("record");
    if let Err(error) =
        state.directory.withdraw_chat_app(&session.principal_id, form.one("client_id"), database_id).await
    {
        return failed(error);
    }
    // A save that waits on the copy on this host fails once the approval is
    // gone (D262).
    if let Ok(records) = known_records(&state, &session.principal_id).await {
        for record in records.iter().filter(|record| record.database_id == database_id) {
            if let Some(athlete) = &record.copy {
                if let Err(error) = state.storage.raise_access_epoch(&athlete.resource_id).await {
                    // The approval is withdrawn already, so this is not a
                    // failure that changed nothing.
                    crate::error::log("a page", &error);
                    return message(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "The approval is withdrawn",
                        "The app may read and save nothing more. The host could not stop a save that the app started before this, so that one save may still finish. Check the record afterwards.",
                    );
                }
            }
        }
    }
    see_other("/account")
}

/// `POST /account/computers/unlink`: unlink a computer, and end its link now.
pub(crate) async fn unlink(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    let session = match checked_form(&state, &headers, &form).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    let link_id = form.one("link_id");
    match state.directory.unlink_computer(&session.principal_id, link_id).await {
        Ok(true) => state.connector.links.close(
            link_id,
            super::links::CLOSE_UNLINKED,
            "This computer was unlinked on the host's account page. Allow it again there to link it.",
        ),
        Ok(false) => {}
        Err(error) => return failed(error),
    }
    see_other("/account")
}

/// `POST /account/computers/allow`: let an unlinked computer link again.
pub(crate) async fn allow(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if state.config.connector.is_none() {
        return not_running();
    }
    let form = Form::read(&body);
    let session = match checked_form(&state, &headers, &form).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    if let Err(error) = state.directory.relink_computer(&session.principal_id, form.one("link_id")).await {
        return failed(error);
    }
    // The computer stopped linking for good when the host unlinked it, so it
    // does not come back by itself.
    let body = format!(
        "<p>This host takes the computer's link again. The computer stopped linking when it was unlinked, so it does not link again by itself. On the computer, run:</p><p><code>ath mcp link {}</code></p><p><a href=\"/account\">Back to your account</a></p>",
        escape(state.config.public_base())
    );
    page(StatusCode::OK, "Link the computer again", &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_text_is_escaped_and_base64_matches_the_standard() {
        assert_eq!(escape("<b>\"Tom & Jo's\"</b>"), "&lt;b&gt;&quot;Tom &amp; Jo&#39;s&quot;&lt;/b&gt;");
        assert_eq!(base64(b"Man", false), "TWFu");
        assert_eq!(base64(b"Ma", false), "TWE=");
        assert_eq!(base64(b"M", true), "TQ");
        assert!(safe_next("/account/approve?request=abc"));
        assert!(!safe_next("https://elsewhere.example/account"));
        assert!(!safe_next("//elsewhere.example/account"));
    }
}
