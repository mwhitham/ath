//! OAuth 2 sign-in with the athlete's own client ID and secret (D352).
//!
//! 1. `ath` makes a one-time `state` value and, where the provider supports
//!    it, a PKCE verifier. Only the verifier's SHA-256 hash, the challenge,
//!    goes in the authorize address (RFC 7636, S256).
//! 2. The browser comes back to `http://127.0.0.1:<CALLBACK_PORT>/callback`
//!    where the provider allows a local address. Withings does not, so the
//!    athlete pastes back the address the browser lands on.
//! 3. The code is exchanged for tokens with the client ID and secret.
//!
//! Every message is a fixed sentence. The code, tokens, and secret are never
//! part of one.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::ConnectError;
use crate::http::{self, Client, Request};
use crate::login::TokenAnswer;
use crate::providers::{ClientAuth, Connection, OAuth, Revoke, SignIn, TokenStyle, CALLBACK_PATH};
use crate::Result;

/// How long sign-in waits for the browser.
pub const SIGN_IN_WAIT: Duration = Duration::from_secs(300);

/// The addresses one provider is reached at: the published ones, or a test
/// server on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub base: String,
    pub authorize: String,
    pub token: String,
    pub revoke: Option<String>,
}

/// `url` with its scheme and host replaced by `root`, keeping the path.
fn at_root(url: &str, root: &str) -> String {
    let path = url.split_once("://").map(|(_, rest)| rest.find('/').map_or("", |at| &rest[at..])).unwrap_or_default();
    format!("{}{path}", root.trim_end_matches('/'))
}

impl Endpoints {
    /// The provider's published addresses.
    pub fn published(connection: &Connection) -> Endpoints {
        let (authorize, token, revoke) = match &connection.sign_in {
            SignIn::OAuth(oauth) => (
                oauth.authorize_url.to_string(),
                oauth.token_url.to_string(),
                match oauth.revoke {
                    Revoke::PostToken { url } => Some(url.to_string()),
                    Revoke::Delete { .. } | Revoke::None => None,
                },
            ),
            SignIn::PersonalKey { token_path } => (String::new(), format!("{}{token_path}", connection.base_url), None),
        };
        Endpoints { base: connection.base_url.to_string(), authorize, token, revoke }
    }

    /// Every address moved to a test server on this computer, keeping paths.
    /// A root that is not on this computer is refused.
    pub fn at(connection: &Connection, root: &str) -> Result<Endpoints> {
        let (scheme, host) = http::scheme_and_host(root).unwrap_or_default();
        if scheme != "http" || !http::is_loopback_host(&host) {
            return Err(ConnectError::Address { what: "a test request".into() });
        }
        let published = Endpoints::published(connection);
        Ok(Endpoints {
            base: at_root(&published.base, root),
            authorize: if published.authorize.is_empty() { String::new() } else { at_root(&published.authorize, root) },
            token: at_root(&published.token, root),
            revoke: published.revoke.map(|url| at_root(&url, root)),
        })
    }
}

/// Base64 without padding, with `-` and `_` (RFC 4648 section 5).
pub fn base64_url(bytes: &[u8]) -> String {
    base64(bytes, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", false)
}

/// Base64 with padding (RFC 4648 section 4), for a Basic header.
pub fn base64_standard(bytes: &[u8]) -> String {
    base64(bytes, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/", true)
}

fn base64(bytes: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let value = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..=chunk.len() {
            out.push(alphabet[((value >> (18 - 6 * index)) & 63) as usize] as char);
        }
        if pad {
            for _ in chunk.len()..3 {
                out.push('=');
            }
        }
    }
    out
}

/// Random text from the system's random numbers: 64 characters.
pub fn random_text() -> String {
    let mut bytes = Vec::with_capacity(48);
    for _ in 0..3 {
        bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    }
    base64_url(&bytes)
}

/// A PKCE verifier and its S256 challenge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

impl Pkce {
    pub fn new() -> Pkce {
        Pkce::from_verifier(random_text())
    }

    pub fn from_verifier(verifier: String) -> Pkce {
        let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));
        Pkce { verifier, challenge }
    }
}

impl Default for Pkce {
    fn default() -> Self {
        Pkce::new()
    }
}

/// The address the browser opens.
pub fn authorize_address(
    oauth: &OAuth,
    endpoints: &Endpoints,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    pkce: Option<&Pkce>,
) -> String {
    let scope = oauth.scopes.join(oauth.scope_separator);
    let mut pairs: Vec<(&str, &str)> = vec![
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("scope", &scope),
        ("state", state),
    ];
    if let Some(pkce) = pkce {
        pairs.push(("code_challenge", &pkce.challenge));
        pairs.push(("code_challenge_method", "S256"));
    }
    pairs.extend(oauth.authorize_extra.iter().copied());
    let separator = if endpoints.authorize.contains('?') { '&' } else { '?' };
    format!("{}{separator}{}", endpoints.authorize, http::query(&pairs))
}

/// The loopback redirect address for a port.
pub fn loopback_redirect(port: u16) -> String {
    format!("http://127.0.0.1:{port}{CALLBACK_PATH}")
}

fn short_code(text: &str) -> Option<&str> {
    (text.len() <= 40 && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')).then_some(text)
}

/// The code in an address the browser came back to, after checking `state`.
pub fn code_from_address(address: &str, state: &str) -> Result<String> {
    let query = address.trim().split_once('?').map(|(_, query)| query).unwrap_or_default();
    let query = query.split('#').next().unwrap_or_default();
    let parameters = http::parse_query(query);
    let get = |name: &str| parameters.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    if let Some(error) = get("error") {
        return Err(ConnectError::SignIn(match short_code(error) {
            Some(code) => format!("the provider did not finish the sign-in ({code}). Nothing was saved"),
            None => "the provider did not finish the sign-in. Nothing was saved".into(),
        }));
    }
    if get("state") != Some(state) {
        return Err(ConnectError::SignIn(
            "that address does not belong to this sign-in, so nothing was saved. Start again with ath connect".into(),
        ));
    }
    match get("code") {
        Some(code) if !code.is_empty() => Ok(code.to_string()),
        _ => Err(ConnectError::SignIn("that address has no sign-in code, so nothing was saved".into())),
    }
}

/// Wait on `listener` for the browser to come back with a code. `open` is
/// called once, on another thread. When it fails, for example because the
/// person declined to open the sign-in page, the wait ends with its message.
pub fn wait_for_code(
    listener: TcpListener,
    state: &str,
    wait: Duration,
    open: &mut (dyn FnMut() -> std::result::Result<(), String> + Send),
) -> Result<String> {
    listener.set_nonblocking(true).map_err(|_| listener_error())?;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let _ = sender.send(open());
        });
        let deadline = Instant::now() + wait;
        loop {
            if let Ok(Err(message)) = receiver.try_recv() {
                return Err(ConnectError::SignIn(message));
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    if let Some(result) = answer_callback(stream, state) {
                        return result;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return Err(ConnectError::SignIn(
                            "the sign-in was not finished in the browser in time. Nothing was saved".into(),
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(_) => return Err(listener_error()),
            }
        }
    })
}

fn listener_error() -> ConnectError {
    ConnectError::SignIn("ath could not listen for the browser on this computer. Nothing was saved".into())
}

/// Answer one browser request. None for a request that is not the callback,
/// such as a request for an icon.
fn answer_callback(stream: std::net::TcpStream, state: &str) -> Option<Result<String>> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let target = line.split_whitespace().nth(1).unwrap_or_default().to_string();
    let reply = |status: &str, text: &str| {
        let body = format!("<!doctype html><title>Athletic Standard</title><p>{text}</p>\n");
        let mut stream = &stream;
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    };
    if !target.starts_with(&format!("{CALLBACK_PATH}?")) {
        reply("404 Not Found", "Not found.");
        return None;
    }
    let result = code_from_address(&target, state);
    match &result {
        Ok(_) => reply("200 OK", "You are signed in. You can close this window and go back to the terminal."),
        Err(_) => reply("400 Bad Request", "Sign-in did not finish. You can close this window."),
    }
    Some(result)
}

/// The client ID and secret the athlete registered.
#[derive(Clone, Copy)]
pub struct Credentials<'a> {
    pub client_id: &'a str,
    pub client_secret: &'a str,
}

/// Exchange a code for tokens.
pub fn exchange_code(
    client: &Client,
    oauth: &OAuth,
    endpoints: &Endpoints,
    credentials: Credentials<'_>,
    code: &str,
    redirect_uri: &str,
    pkce: Option<&Pkce>,
) -> Result<TokenAnswer> {
    let mut form = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), code.to_string()),
        ("redirect_uri".to_string(), redirect_uri.to_string()),
    ];
    if let Some(pkce) = pkce {
        form.push(("code_verifier".into(), pkce.verifier.clone()));
    }
    token_request(client, oauth, endpoints, credentials, form).map_err(|error| match error {
        ConnectError::Status { status, .. } => ConnectError::SignIn(format!(
            "{} refused the sign-in code (status {status}). Check the client ID, the secret, and the redirect address, then try again",
            client.provider()
        )),
        other => other,
    })
}

/// New tokens from a refresh token. A 400 or 401 means the athlete must
/// sign in again.
pub fn refresh(
    client: &Client,
    connection: &Connection,
    oauth: &OAuth,
    endpoints: &Endpoints,
    credentials: Credentials<'_>,
    refresh_token: &str,
) -> Result<TokenAnswer> {
    let form = vec![
        ("grant_type".to_string(), "refresh_token".to_string()),
        ("refresh_token".to_string(), refresh_token.to_string()),
    ];
    let reconnect =
        || ConnectError::ReconnectNeeded { provider: connection.label, provider_id: connection.id.as_str() };
    match token_request(client, oauth, endpoints, credentials, form) {
        Err(ConnectError::Status { status: 400 | 401, .. }) => Err(reconnect()),
        Err(ConnectError::SignIn(_)) => Err(reconnect()),
        other => other,
    }
}

fn token_request(
    client: &Client,
    oauth: &OAuth,
    endpoints: &Endpoints,
    credentials: Credentials<'_>,
    mut form: Vec<(String, String)>,
) -> Result<TokenAnswer> {
    if oauth.token_style == TokenStyle::Withings {
        form.insert(0, ("action".into(), "requesttoken".into()));
    }
    let mut request = Request::post_form(endpoints.token.clone(), Vec::new()).with_header("Accept", "application/json");
    match oauth.client_auth {
        ClientAuth::Basic => {
            let pair = format!("{}:{}", credentials.client_id, credentials.client_secret);
            request = request.with_header("Authorization", format!("Basic {}", base64_standard(pair.as_bytes())));
        }
        ClientAuth::Body => {
            form.push(("client_id".into(), credentials.client_id.into()));
            form.push(("client_secret".into(), credentials.client_secret.into()));
        }
    }
    request.body = http::Body::Form(form);
    let what = "a sign-in token";
    let response = client.send(&request, what)?;
    if !response.is_success() {
        return Err(ConnectError::Status { provider: client.provider(), what: what.into(), status: response.status });
    }
    let mut value = response.json(client.provider(), what)?;
    if oauth.token_style == TokenStyle::Withings {
        let status = value.get("status").and_then(Value::as_i64).unwrap_or(-1);
        if status != 0 {
            return Err(ConnectError::SignIn(format!(
                "Withings refused the token request (status {status}). Nothing was saved"
            )));
        }
        value = value.get("body").cloned().unwrap_or(Value::Null);
    }
    parse_token_answer(&value)
        .ok_or_else(|| ConnectError::Unreadable { provider: client.provider(), what: what.into() })
}

fn text_or_number(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The fields of a token answer.
pub fn parse_token_answer(value: &Value) -> Option<TokenAnswer> {
    let access_token = value.get("access_token")?.as_str()?.to_string();
    if access_token.is_empty() {
        return None;
    }
    let expires_in = match value.get("expires_in") {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::String(text)) => text.parse().ok(),
        _ => None,
    };
    Some(TokenAnswer {
        access_token,
        refresh_token: value.get("refresh_token").and_then(Value::as_str).map(str::to_string),
        expires_in,
        user_id: text_or_number(value.get("x_user_id"))
            .or_else(|| text_or_number(value.get("userid")))
            .or_else(|| text_or_number(value.get("user_id"))),
    })
}

/// Polar: register the athlete with the app after sign-in. A 409 means the
/// athlete is already registered.
pub fn register_user(client: &Client, endpoints: &Endpoints, access_token: &str, member_id: &str) -> Result<()> {
    let request = Request {
        method: "POST",
        url: format!("{}/v3/users", endpoints.base),
        headers: vec![("Accept".into(), "application/json".into())],
        body: http::Body::Json(serde_json::json!({ "member-id": member_id })),
    }
    .bearer(access_token);
    let what = "the user registration";
    let response = client.send(&request, what)?;
    if response.is_success() || response.status == 409 {
        return Ok(());
    }
    Err(ConnectError::Status { provider: client.provider(), what: what.into(), status: response.status })
}

/// What cancelling a login at the provider did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revoked {
    /// The provider cancelled the login.
    Done,
    /// The provider gives no way for an app to cancel a login.
    NotOffered,
}

/// Cancel a login at the provider. A login the provider no longer knows
/// (404) counts as cancelled.
pub fn revoke(
    client: &Client,
    connection: &Connection,
    endpoints: &Endpoints,
    login: &crate::login::Login,
) -> Result<Revoked> {
    let SignIn::OAuth(oauth) = &connection.sign_in else {
        return Ok(Revoked::NotOffered);
    };
    let what = "cancelling the login";
    let request = match oauth.revoke {
        Revoke::None => return Ok(Revoked::NotOffered),
        Revoke::Delete { path } => {
            let Some(token) = login.access_token.as_deref() else {
                return Ok(Revoked::NotOffered);
            };
            let user = login.user_id.as_deref().unwrap_or_default();
            if path.contains("{user}") && user.is_empty() {
                return Ok(Revoked::NotOffered);
            }
            Request {
                method: "DELETE",
                url: format!("{}{}", endpoints.base, path.replace("{user}", &http::encode(user))),
                headers: Vec::new(),
                body: http::Body::None,
            }
            .bearer(token)
        }
        Revoke::PostToken { .. } => {
            let Some(token) = login.refresh_token.as_deref().or(login.access_token.as_deref()) else {
                return Ok(Revoked::NotOffered);
            };
            let mut form = vec![("token".to_string(), token.to_string())];
            if let (Some(id), Some(secret)) = (&login.client_id, &login.client_secret) {
                form.push(("client_id".into(), id.clone()));
                form.push(("client_secret".into(), secret.clone()));
            }
            let url = endpoints.revoke.clone().unwrap_or_default();
            Request::post_form(url, form)
        }
    };
    let response = client.send(&request, what)?;
    if response.is_success() || response.status == 404 {
        return Ok(Revoked::Done);
    }
    Err(ConnectError::Status { provider: client.provider(), what: what.into(), status: response.status })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{GOOGLE, POLAR, WITHINGS};

    #[test]
    fn the_challenge_is_the_rfc_7636_example() {
        let pkce = Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into());
        assert_eq!(pkce.challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(base64_standard(b"Aladdin:open sesame"), "QWxhZGRpbjpvcGVuIHNlc2FtZQ==");
        assert_eq!(base64_standard(b"fo"), "Zm8=");
        let verifier = Pkce::new().verifier;
        assert!((43..=128).contains(&verifier.len()), "{}", verifier.len());
        assert_ne!(random_text(), random_text());
    }

    #[test]
    fn the_authorize_address_names_the_scopes_and_pkce() {
        let endpoints = Endpoints::published(&GOOGLE);
        let pkce = Pkce::from_verifier("v".repeat(43));
        let oauth = GOOGLE.oauth().unwrap();
        let address = authorize_address(oauth, &endpoints, "id-1", "http://127.0.0.1:48120/callback", "s", Some(&pkce));
        assert!(address.starts_with("https://accounts.google.com/o/oauth2/v2/auth?response_type=code&client_id=id-1"));
        assert!(address.contains("code_challenge_method=S256"));
        assert!(address.contains("access_type=offline&prompt=consent"));
        let withings = authorize_address(
            WITHINGS.oauth().unwrap(),
            &Endpoints::published(&WITHINGS),
            "c",
            "https://example.org/back",
            "s",
            None,
        );
        assert!(withings.contains("scope=user.info%2Cuser.metrics%2Cuser.activity"));
        assert!(!withings.contains("code_challenge"));
    }

    #[test]
    fn a_pasted_address_gives_its_code_only_with_the_right_state() {
        assert_eq!(code_from_address("https://example.org/back?code=abc%2F1&state=s1", "s1").unwrap(), "abc/1");
        assert!(code_from_address("https://example.org/back?code=abc&state=other", "s1").is_err());
        let refused = code_from_address("https://example.org/back?error=access_denied&state=s1", "s1").unwrap_err();
        assert_eq!(refused.to_string(), "the provider did not finish the sign-in (access_denied). Nothing was saved");
        assert!(code_from_address("https://example.org/back?state=s1", "s1").is_err());
    }

    #[test]
    fn test_endpoints_keep_paths_and_stay_on_this_computer() {
        let endpoints = Endpoints::at(&POLAR, "http://127.0.0.1:9000").unwrap();
        assert_eq!(endpoints.base, "http://127.0.0.1:9000");
        assert_eq!(endpoints.authorize, "http://127.0.0.1:9000/oauth2/authorization");
        assert_eq!(endpoints.token, "http://127.0.0.1:9000/v2/oauth2/token");
        assert!(Endpoints::at(&POLAR, "https://example.org").is_err());
    }

    #[test]
    fn token_answers_read_each_provider_user_id() {
        let polar = parse_token_answer(&serde_json::json!({"access_token": "a", "x_user_id": 42})).unwrap();
        assert_eq!(polar.user_id.as_deref(), Some("42"));
        let withings =
            parse_token_answer(&serde_json::json!({"access_token": "a", "userid": "7", "expires_in": "10800"}))
                .unwrap();
        assert_eq!((withings.user_id.as_deref(), withings.expires_in), (Some("7"), Some(10800)));
        assert!(parse_token_answer(&serde_json::json!({"access_token": ""})).is_none());
    }
}
