//! The HTTP rules every provider request follows (spec 3.2.0 section 6.2).
//!
//! - Size and time limits come from `athleticstandard_core::limits`, which
//!   `src/input_policy.rs` names beside every other input limit.
//! - Redirects are not followed. A caller that must follow one, such as a
//!   Garmin file download, checks each address itself.
//! - Only HTTPS is used, except to this computer, where tests run.
//! - Errors are fixed sentences ([`ConnectError`]). A response body, a query
//!   string, or a secret never reaches a message.
//! - Values in a response that look like credentials are withheld before a
//!   reader sees them ([`withhold_credentials`]).

use std::io::Read;
use std::time::Duration;

use athleticstandard_core::limits::{MAX_PULL_RESPONSE_BYTES, PULL_CONNECT_TIMEOUT_SECONDS, PULL_READ_TIMEOUT_SECONDS};
use serde_json::Value;

use crate::error::ConnectError;
use crate::Result;

/// A request body.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    None,
    /// `application/x-www-form-urlencoded`.
    Form(Vec<(String, String)>),
    /// `application/json`.
    Json(Value),
}

/// One request.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Body,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Request {
        Request { method: "GET", url: url.into(), headers: Vec::new(), body: Body::None }
    }

    pub fn post_form(url: impl Into<String>, form: Vec<(String, String)>) -> Request {
        Request { method: "POST", url: url.into(), headers: Vec::new(), body: Body::Form(form) }
    }

    pub fn with_header(mut self, name: &str, value: impl Into<String>) -> Request {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    pub fn bearer(self, token: &str) -> Request {
        self.with_header("Authorization", format!("Bearer {token}"))
    }
}

/// One response, read whole within the size limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Header names in lower case, with their values.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// The first value of a header, by name in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers.iter().find(|(known, _)| *known == name).map(|(_, value)| value.as_str())
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body as JSON.
    pub fn json(&self, provider: &'static str, what: &str) -> Result<Value> {
        serde_json::from_slice(&self.body).map_err(|_| ConnectError::Unreadable { provider, what: what.to_string() })
    }
}

/// The scheme and lower-case host of an absolute address.
pub fn scheme_and_host(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(inner) = authority.strip_prefix('[') {
        format!("[{}]", inner.split(']').next().unwrap_or_default())
    } else {
        authority.split(':').next().unwrap_or_default().to_string()
    };
    Some((scheme.to_ascii_lowercase(), host.to_ascii_lowercase()))
}

/// True for a host on this computer.
pub fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// Refuse an address that is not HTTPS and not on this computer.
pub fn check_address(url: &str, what: &str) -> Result<()> {
    match scheme_and_host(url) {
        Some((scheme, host)) if scheme == "https" && !host.is_empty() => Ok(()),
        Some((scheme, host)) if scheme == "http" && is_loopback_host(&host) => Ok(()),
        _ => Err(ConnectError::Address { what: what.to_string() }),
    }
}

/// The address without its query string or fragment, for a message.
pub fn without_query(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

/// Sends requests for one provider.
pub struct Client {
    agent: ureq::Agent,
    provider: &'static str,
}

fn transport_kind(error: &ureq::Transport) -> &'static str {
    match error.kind() {
        ureq::ErrorKind::Dns => "its name could not be found",
        ureq::ErrorKind::ConnectionFailed => "the connection failed",
        ureq::ErrorKind::Io => "the connection broke or took too long",
        ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme => "the address is not valid",
        _ => "the request failed",
    }
}

impl Client {
    /// A client for one provider, named by its label in messages.
    pub fn new(provider: &'static str) -> Client {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(PULL_CONNECT_TIMEOUT_SECONDS))
            .timeout_read(Duration::from_secs(PULL_READ_TIMEOUT_SECONDS))
            .timeout_write(Duration::from_secs(PULL_READ_TIMEOUT_SECONDS))
            .redirects(0)
            .build();
        Client { agent, provider }
    }

    pub fn provider(&self) -> &'static str {
        self.provider
    }

    /// Send a request and read its whole answer within the response limit.
    /// An error status is an answer, not an error; the caller decides.
    pub fn send(&self, request: &Request, what: &str) -> Result<Response> {
        self.send_limited(request, what, MAX_PULL_RESPONSE_BYTES)
    }

    /// [`Client::send`] with another size limit, for a file download.
    pub fn send_limited(&self, request: &Request, what: &str, limit: u64) -> Result<Response> {
        check_address(&request.url, what)?;
        let mut call = self.agent.request(request.method, &request.url);
        for (name, value) in &request.headers {
            call = call.set(name, value);
        }
        let result = match &request.body {
            Body::None => call.call(),
            Body::Form(form) => {
                let pairs: Vec<(&str, &str)> =
                    form.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
                call.send_form(&pairs)
            }
            Body::Json(value) => call.set("Content-Type", "application/json").send_string(&value.to_string()),
        };
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(transport)) => {
                return Err(ConnectError::Unreachable {
                    provider: self.provider,
                    what: what.to_string(),
                    kind: transport_kind(&transport),
                })
            }
        };
        let status = response.status();
        let headers = response
            .headers_names()
            .into_iter()
            .filter_map(|name| response.header(&name).map(|value| (name.to_ascii_lowercase(), value.to_string())))
            .collect();
        let mut body = Vec::new();
        response.into_reader().take(limit + 1).read_to_end(&mut body).map_err(|_| ConnectError::Unreachable {
            provider: self.provider,
            what: what.to_string(),
            kind: "the connection broke or took too long",
        })?;
        if body.len() as u64 > limit {
            return Err(ConnectError::TooLarge { provider: self.provider, what: what.to_string(), limit });
        }
        Ok(Response { status, headers, body })
    }
}

/// Paging fields that hold a page token, not a credential.
const PAGING_KEYS: [&str; 5] = ["next_token", "nexttoken", "nextpagetoken", "pagetoken", "page_token"];

/// True when a field name says it holds a credential.
pub fn is_credential_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if PAGING_KEYS.contains(&lower.as_str()) {
        return false;
    }
    let squeezed: String = lower.chars().filter(|character| character.is_ascii_alphanumeric()).collect();
    ["secret", "password", "passwd", "apikey", "authorization", "cookie", "credential", "bearer"]
        .iter()
        .any(|word| squeezed.contains(word))
        || squeezed.ends_with("token")
}

/// True for text shaped like a JSON Web Token: three dot-separated parts of
/// base64url text, starting with `eyJ`.
pub fn is_token_shaped(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && text.starts_with("eyJ")
        && parts.iter().all(|part| {
            part.len() >= 8 && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        })
}

/// Remove every value in a response that looks like a credential: a field
/// whose name says it holds one, text shaped like a token, and text that
/// holds one of `secrets`. Returns how many values were withheld.
pub fn withhold_credentials(value: &mut Value, secrets: &[&str]) -> usize {
    let holds_secret =
        |text: &str| is_token_shaped(text) || secrets.iter().any(|secret| secret.len() >= 4 && text.contains(secret));
    match value {
        Value::Object(map) => {
            let before = map.len();
            map.retain(|key, child| {
                !(is_credential_name(key) && !child.is_null())
                    && !matches!(child, Value::String(text) if holds_secret(text))
            });
            let mut withheld = before - map.len();
            for child in map.values_mut() {
                withheld += withhold_credentials(child, secrets);
            }
            withheld
        }
        Value::Array(items) => {
            let before = items.len();
            items.retain(|item| !matches!(item, Value::String(text) if holds_secret(text)));
            let mut withheld = before - items.len();
            for item in items.iter_mut() {
                withheld += withhold_credentials(item, secrets);
            }
            withheld
        }
        _ => 0,
    }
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

/// Percent-decoding for a query value. `+` is a space.
pub fn decode(value: &str) -> String {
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

/// `name=value` pairs joined with `&`, each encoded.
pub fn query(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(name, value)| format!("{}={}", encode(name), encode(value))).collect::<Vec<_>>().join("&")
}

/// The decoded parameters of a query string.
pub fn parse_query(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => (decode(name), decode(value)),
            None => (decode(pair), String::new()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_or_this_computer_is_allowed() {
        assert!(check_address("https://www.polaraccesslink.com/v3/exercises", "x").is_ok());
        assert!(check_address("http://127.0.0.1:8080/x", "x").is_ok());
        assert!(check_address("http://localhost/x", "x").is_ok());
        assert!(check_address("http://[::1]:9/x", "x").is_ok());
        assert!(check_address("http://example.org/x", "x").is_err());
        assert!(check_address("http://127.0.0.1.example.org/x", "x").is_err());
        assert!(check_address("ftp://example.org", "x").is_err());
        assert!(check_address("https:///nohost", "x").is_err());
        assert_eq!(scheme_and_host("https://user@Host.Garmin.com:443/a?b").unwrap().1, "host.garmin.com");
    }

    #[test]
    fn credentials_in_a_response_are_withheld() {
        let mut value = serde_json::json!({
            "access_token": "abc",
            "refreshToken": "def",
            "next_token": "page-2",
            "client_secret": "s",
            "nested": [{ "id": 1, "note": "uses my-secret-key here" }, "eyJhbGciOi.eyJzdWIiOiIx.c2lnbmF0dXJl"],
            "steps": 1000,
            "token_type": null
        });
        let withheld = withhold_credentials(&mut value, &["my-secret-key"]);
        assert_eq!(withheld, 5);
        assert_eq!(
            value,
            serde_json::json!({ "next_token": "page-2", "nested": [{ "id": 1 }], "steps": 1000, "token_type": null })
        );
    }

    #[test]
    fn query_values_round_trip() {
        assert_eq!(query(&[("a b", "c/d"), ("e", "")]), "a%20b=c%2Fd&e=");
        assert_eq!(
            parse_query("code=a%2Fb&state=x+y&flag"),
            [
                ("code".to_string(), "a/b".to_string()),
                ("state".to_string(), "x y".to_string()),
                ("flag".to_string(), String::new())
            ]
        );
    }
}
