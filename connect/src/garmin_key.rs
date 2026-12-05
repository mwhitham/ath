//! Garmin's Personal API key exchange (D353).
//!
//! The athlete's own Personal API key is sent once per run, in the token
//! request's `Authorization` header, and Garmin answers with a short-lived
//! token. The key never goes anywhere else. The maintainer confirms the path
//! with a real key (progress.md).

use crate::error::ConnectError;
use crate::http::{Client, Request};
use crate::Result;

/// Exchange a Personal API key for a token at `token_url`.
pub fn exchange(client: &Client, token_url: &str, api_key: &str) -> Result<String> {
    let request =
        Request { method: "POST", url: token_url.to_string(), headers: Vec::new(), body: crate::http::Body::None }
            .with_header("Authorization", format!("ApiKey {api_key}"))
            .with_header("Accept", "*/*");
    let what = "a token for the Personal API key";
    let response = client.send(&request, what)?;
    if !response.is_success() {
        return Err(ConnectError::Status { provider: client.provider(), what: what.into(), status: response.status });
    }
    let text = String::from_utf8_lossy(&response.body);
    let token = text.trim();
    if token.split('.').count() < 3 || token.contains(char::is_whitespace) {
        return Err(ConnectError::Unreadable { provider: client.provider(), what: what.into() });
    }
    Ok(token.to_string())
}
