//! Signing the owner in to a host through the system browser (D313).
//!
//! The flow is the authorization code flow with PKCE for native apps (RFC 8252,
//! RFC 7636), as `docs/developers/host/sign-in-from-an-app.mdx` asks of
//! command-line apps:
//!
//! 1. Find the sign-in provider. The host names it in its protected-resource
//!    metadata (RFC 9728), and the provider describes its endpoints in its own
//!    metadata (OpenID Connect discovery, or RFC 8414).
//! 2. Make a one-time secret, the verifier, and send only its SHA-256 hash, the
//!    challenge, when sign-in starts. A stolen code is useless without the
//!    verifier.
//! 3. Wait on a loopback address, `http://127.0.0.1:<port>/callback`, for the
//!    browser to bring back the code, and check the `state` value.
//! 4. Exchange the code and the verifier for tokens, asking for the host as the
//!    token's audience with `resource` (RFC 8707).
//!
//! The refresh token goes into the computer's password store, never into a file.
//! The caller opens the browser, so tests can follow the redirects themselves.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// The two provider addresses the flow needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
}

/// Tokens from the provider.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
}

/// How long the command waits for the browser.
pub const SIGN_IN_WAIT: Duration = Duration::from_secs(300);

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build()
}

fn fetch_json(url: &str, what: &str) -> Result<serde_json::Value> {
    agent()
        .get(url)
        .call()
        .map_err(|error| Error::other(format!("Could not read {what} at {url}: {error}")))?
        .into_json()
        .map_err(|error| Error::other(format!("{what} at {url} is not JSON: {error}")))
}

/// The host's own address for itself (`resource`) and its sign-in provider.
///
/// The metadata's `resource` must be the address it was read from (RFC 9728
/// section 3.3). Otherwise a host could name another host's address and its
/// sign-in provider, and the athlete's sign-in would give it a token that works
/// on that other host.
pub fn host_resource(host_url: &str) -> Result<(String, String)> {
    let base = host_url.trim_end_matches('/');
    let metadata = fetch_json(&format!("{base}/.well-known/oauth-protected-resource"), "the host's sign-in metadata")?;
    let resource = metadata["resource"]
        .as_str()
        .ok_or_else(|| Error::refused("The host's sign-in metadata names no resource, so nothing was sent to it"))?
        .trim_end_matches('/')
        .to_string();
    if !same_address(&resource, base) {
        return Err(Error::refused(format!(
            "{base} names {resource} as the address its sign-ins are for, which is another address, so no sign-in was started"
        )));
    }
    let issuer = metadata["authorization_servers"][0]
        .as_str()
        .ok_or_else(|| Error::refused("The host's sign-in metadata names no sign-in provider"))?
        .to_string();
    Ok((resource, issuer))
}

/// True when two addresses are the same: the scheme and the host name in any
/// case, and the rest exactly.
fn same_address(left: &str, right: &str) -> bool {
    let split = |address: &str| -> (String, String) {
        let after_scheme = address.find("://").map(|at| at + 3).unwrap_or(0);
        let path_at = address[after_scheme..].find('/').map(|at| after_scheme + at).unwrap_or(address.len());
        (address[..path_at].to_ascii_lowercase(), address[path_at..].to_string())
    };
    split(left) == split(right)
}

/// The provider's endpoints, from OpenID Connect discovery or RFC 8414 metadata.
pub fn discover(issuer: &str) -> Result<Provider> {
    let issuer = issuer.trim_end_matches('/');
    let openid = format!("{issuer}/.well-known/openid-configuration");
    let metadata = match fetch_json(&openid, "the sign-in provider's metadata") {
        Ok(metadata) => metadata,
        Err(_) => {
            // RFC 8414 puts the well-known part between the origin and the path.
            let (origin, path) =
                match issuer.find("://").and_then(|start| issuer[start + 3..].find('/').map(|at| start + 3 + at)) {
                    Some(at) => (&issuer[..at], &issuer[at..]),
                    None => (issuer, ""),
                };
            fetch_json(
                &format!("{origin}/.well-known/oauth-authorization-server{path}"),
                "the sign-in provider's metadata",
            )?
        }
    };
    let endpoint = |name: &str| {
        metadata[name]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| Error::refused(format!("The sign-in provider's metadata has no {name}")))
    };
    Ok(Provider {
        issuer: issuer.to_string(),
        authorization_endpoint: endpoint("authorization_endpoint")?,
        token_endpoint: endpoint("token_endpoint")?,
    })
}

/// Base64 without padding, with `-` and `_` (RFC 4648 section 5).
fn base64_url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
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

/// Percent-encoding for a query or form value: only unreserved characters stay.
pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex =
            |at: usize| std::str::from_utf8(&bytes[at..at + 2]).ok().and_then(|text| u8::from_str_radix(text, 16).ok());
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() && hex(index + 1).is_some() => {
                out.push(hex(index + 1).expect("checked"));
                index += 2;
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn random_text() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// Sign in through the browser. `open_browser` receives the address to open.
pub fn sign_in(
    provider: &Provider,
    client_id: &str,
    resource: &str,
    open_browser: &mut (dyn FnMut(&str) -> Result<()> + Send),
    wait: Duration,
) -> Result<Tokens> {
    sign_in_showing(provider, client_id, resource, &mut |_| {}, open_browser, wait)
}

/// Sign in through the browser, as [`sign_in`] does. `show` gets the address
/// first, on this thread, so a command can print it on the standard error it
/// holds. `open_browser` runs on another thread, which must not write there:
/// the command's lock on standard error would hold it forever.
pub fn sign_in_showing(
    provider: &Provider,
    client_id: &str,
    resource: &str,
    show: &mut dyn FnMut(&str),
    open_browser: &mut (dyn FnMut(&str) -> Result<()> + Send),
    wait: Duration,
) -> Result<Tokens> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let verifier = random_text();
    let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));
    let state = random_text();
    let separator = if provider.authorization_endpoint.contains('?') { '&' } else { '?' };
    let address = format!(
        "{}{separator}response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256&resource={}",
        provider.authorization_endpoint,
        encode(client_id),
        encode(&redirect_uri),
        encode("openid offline_access"),
        encode(&state),
        encode(&challenge),
        encode(resource),
    );
    listener.set_nonblocking(true)?;
    show(&address);
    // The browser is opened on another thread, so a caller that follows the
    // redirects itself does not wait on this one.
    let (sender, receiver) = std::sync::mpsc::channel();
    let code = std::thread::scope(|scope| -> Result<String> {
        scope.spawn(|| {
            let _ = sender.send(open_browser(&address));
        });
        let deadline = Instant::now() + wait;
        loop {
            if let Ok(Err(error)) = receiver.try_recv() {
                return Err(error);
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false)?;
                    if let Some(code) = answer_callback(stream, &state)? {
                        return Ok(code);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return Err(Error::refused(
                            "Sign-in was not finished in the browser in time. Nothing was changed",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(error) => return Err(error.into()),
            }
        }
    })?;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("client_id", client_id),
        ("code_verifier", verifier.as_str()),
        ("resource", resource),
    ];
    Ok(token_request(&provider.token_endpoint, &form)?)
}

/// Read one request on the loopback address. Returns the code, or None for a
/// request that is not the callback, such as a browser asking for an icon.
fn answer_callback(stream: std::net::TcpStream, state: &str) -> Result<Option<String>> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let target = line.split_whitespace().nth(1).unwrap_or_default().to_string();
    let reply = |status: &str, text: &str| -> Result<()> {
        let body = format!("<!doctype html><title>Athletic Standard</title><p>{text}</p>\n");
        let mut stream = &stream;
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )?;
        Ok(())
    };
    let Some(query) = target.strip_prefix("/callback?") else {
        reply("404 Not Found", "Not found.")?;
        return Ok(None);
    };
    let parameters: Vec<(String, String)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| (decode(name), decode(value)))
        .collect();
    let get = |name: &str| parameters.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone());
    if get("state").as_deref() != Some(state) {
        reply("400 Bad Request", "This sign-in answer does not belong to the command that is waiting.")?;
        return Err(Error::refused("The sign-in answer did not match this sign-in. Nothing was changed"));
    }
    if let Some(error) = get("error") {
        reply("400 Bad Request", "Sign-in did not finish. You can close this window.")?;
        let detail = get("error_description").map(|text| format!(": {text}")).unwrap_or_default();
        return Err(Error::refused(format!("The sign-in provider refused the sign-in ({error}){detail}")));
    }
    let code = get("code").ok_or_else(|| Error::refused("The sign-in answer has no code"))?;
    reply("200 OK", "You are signed in. You can close this window and go back to the terminal.")?;
    Ok(Some(code))
}

/// Why the sign-in provider gave no tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenFailure {
    /// The provider refused the request: the sign-in or the app is not
    /// accepted, so asking again cannot help.
    Refused(String),
    /// The provider could not answer now: it was down, busy, too slow, or out
    /// of reach. `retry_after` is the wait it asked for, if any.
    Later { message: String, retry_after: Option<Duration> },
}

impl From<TokenFailure> for Error {
    fn from(failure: TokenFailure) -> Error {
        match failure {
            TokenFailure::Refused(message) => Error::refused(message),
            TokenFailure::Later { message, .. } => Error::other(message),
        }
    }
}

/// Statuses that mean "not now" rather than "no": a request that took too long
/// (408), came too early (425), or came too often (429), and every server error.
fn passing(status: u16) -> bool {
    matches!(status, 408 | 425 | 429) || status >= 500
}

fn token_request(endpoint: &str, form: &[(&str, &str)]) -> std::result::Result<Tokens, TokenFailure> {
    let body =
        form.iter().map(|(name, value)| format!("{}={}", encode(name), encode(value))).collect::<Vec<_>>().join("&");
    let response = agent()
        .post(endpoint)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("Accept", "application/json")
        .send_string(&body);
    match response {
        Ok(response) => response.into_json().map_err(|error| TokenFailure::Later {
            message: format!("The sign-in provider's tokens are not JSON: {error}"),
            retry_after: None,
        }),
        // A provider that is down or busy is not a refusal: a linked computer
        // tries again later, and stops only when the sign-in itself is refused.
        Err(ureq::Error::Status(status, response)) if passing(status) => {
            // Only the number of seconds is read; a date is left to the wait.
            let retry_after =
                response.header("Retry-After").and_then(|value| value.trim().parse().ok()).map(Duration::from_secs);
            let text = response.into_string().unwrap_or_default();
            Err(TokenFailure::Later {
                message: format!("The sign-in provider could not answer the token request ({status}): {text}"),
                retry_after,
            })
        }
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_default();
            Err(TokenFailure::Refused(format!("The sign-in provider refused the token request ({status}): {text}")))
        }
        Err(error) => Err(TokenFailure::Later {
            message: format!("Could not reach the sign-in provider: {error}"),
            retry_after: None,
        }),
    }
}

/// New tokens from a refresh token, without the browser.
pub fn refresh(provider: &Provider, client_id: &str, resource: &str, refresh_token: &str) -> Result<Tokens> {
    Ok(refresh_or_later(provider, client_id, resource, refresh_token)?)
}

/// New tokens from a refresh token, with a failure that says whether to ask
/// again later, and how long the provider asked to wait.
pub fn refresh_or_later(
    provider: &Provider,
    client_id: &str,
    resource: &str,
    refresh_token: &str,
) -> std::result::Result<Tokens, TokenFailure> {
    token_request(
        &provider.token_endpoint,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
            ("resource", resource),
        ],
    )
}

/// The password-store account for one host and one record.
pub fn account(host_url: &str, athlete_id: &str) -> String {
    format!("host:{}:{athlete_id}", host_url.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_is_the_rfc_7636_example() {
        // RFC 7636 appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(base64_url(&Sha256::digest(verifier.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(base64_url(b"f"), "Zg");
        assert_eq!(base64_url(b"fo"), "Zm8");
        assert_eq!(base64_url(b"foo"), "Zm9v");
    }

    #[test]
    fn a_resource_is_the_same_address_in_any_case_of_its_host_name() {
        assert!(same_address("https://Records.Example.org", "https://records.example.org"));
        assert!(same_address("https://host.example/athletes", "HTTPS://host.example/athletes"));
        assert!(!same_address("https://host.example/Athletes", "https://host.example/athletes"));
        assert!(!same_address("https://records.victim.example", "https://evil.example"));
        assert!(!same_address("https://host.example.evil", "https://host.example"));
        assert!(!same_address("http://host.example", "https://host.example"));
    }

    #[test]
    fn values_are_encoded_and_decoded() {
        assert_eq!(encode("openid offline_access"), "openid%20offline_access");
        assert_eq!(encode("http://127.0.0.1:1/callback"), "http%3A%2F%2F127.0.0.1%3A1%2Fcallback");
        assert_eq!(decode("a%20b+c%2Fd"), "a b c/d");
        assert_eq!(decode("100%"), "100%");
    }
}
