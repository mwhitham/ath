//! Limits on requests and bytes per person and per address (spec section
//! 15.4), counted in windows of one minute. The settings are in `limits`.
//!
//! A person is counted once their token is checked, so a made-up name in a
//! token cannot use up someone else's limit. An address is the connection's own
//! address, or the last `X-Forwarded-For` entry when the operator says a proxy
//! writes it. `/v1/health` and `/v1/ready` are not counted, so a health check
//! always gets its answer.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::api::Shared;
use crate::config::Limits;
use crate::error::ApiError;

const WINDOW: Duration = Duration::from_secs(60);

struct Window {
    started: Instant,
    requests: u64,
    bytes: u64,
}

/// The counts of the current minute, by person and by address.
#[derive(Default)]
pub struct Limiter {
    windows: Mutex<HashMap<String, Window>>,
}

impl Limiter {
    /// Count one request of `bytes` for `key`. When it would pass either limit,
    /// nothing is counted, and the answer is how many seconds are left in the
    /// minute.
    fn take(&self, key: &str, bytes: u64, requests: u64, most_bytes: u64) -> Result<(), u64> {
        let mut windows = self.windows.lock().expect("limit windows");
        if windows.len() > 100_000 {
            windows.retain(|_, window| window.started.elapsed() < WINDOW);
        }
        let window =
            windows.entry(key.to_string()).or_insert_with(|| Window { started: Instant::now(), requests: 0, bytes: 0 });
        if window.started.elapsed() >= WINDOW {
            *window = Window { started: Instant::now(), requests: 0, bytes: 0 };
        }
        if window.requests + 1 > requests || window.bytes + bytes > most_bytes {
            return Err(WINDOW.saturating_sub(window.started.elapsed()).as_secs().max(1));
        }
        window.requests += 1;
        window.bytes += bytes;
        Ok(())
    }

    /// Count one request of a signed-in person.
    pub fn person(&self, limits: &Limits, principal_id: &str, headers: &HeaderMap) -> Result<(), ApiError> {
        self.take(
            &format!("person {principal_id}"),
            request_bytes(headers),
            limits.requests_per_person_per_minute,
            limits.request_bytes_per_person_per_minute,
        )
        .map_err(|wait| too_many("this person", wait))
    }
}

/// The size a request says its body has.
fn request_bytes(headers: &HeaderMap) -> u64 {
    headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

fn too_many(who: &str, wait: u64) -> ApiError {
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        format!("This host takes no more requests from {who} this minute. Try again in {wait} seconds."),
    )
}

/// The address a request came from.
fn address(limits: &Limits, request: &Request) -> Option<String> {
    if limits.address_from_forwarded_for {
        let forwarded =
            request.headers().get_all("x-forwarded-for").iter().filter_map(|value| value.to_str().ok()).next_back();
        if let Some(last) = forwarded.and_then(|value| value.rsplit(',').next()) {
            return Some(last.trim().to_string());
        }
    }
    request.extensions().get::<ConnectInfo<SocketAddr>>().map(|info| info.0.ip().to_string())
}

/// How much of a body sent in chunks the host reads before it refuses it, and
/// for how long.
const CHUNKED_READ_BYTES: usize = 64 * 1024;
const CHUNKED_READ_TIME: Duration = Duration::from_secs(2);

/// Count every request by its address, and give `Retry-After` with a 429.
pub(crate) async fn per_address(State(state): State<Shared>, request: Request, next: Next) -> Response {
    // The byte limits count `Content-Length`, so a body sent without one, in
    // chunks, is refused. A small body is read to its end first, so the client
    // finishes writing and then reads the refusal: a connection closed with
    // unread data is reset, and the client may never see the answer. A larger
    // or slower body is not read further.
    let chunked = request.headers().contains_key(header::TRANSFER_ENCODING);
    if chunked && !request.headers().contains_key(header::CONTENT_LENGTH) {
        let body = request.into_body();
        let _ = tokio::time::timeout(CHUNKED_READ_TIME, axum::body::to_bytes(body, CHUNKED_READ_BYTES)).await;
        return ApiError::new(
            StatusCode::LENGTH_REQUIRED,
            "invalid",
            "Send the request body with a Content-Length header. This host does not take a body sent in chunks.",
        )
        .into_response();
    }
    let path = request.uri().path();
    if path != "/v1/health" && path != "/v1/ready" {
        let limits = &state.config.limits;
        if let Some(address) = address(limits, &request) {
            let counted = state.limiter.take(
                &format!("address {address}"),
                request_bytes(request.headers()),
                limits.requests_per_address_per_minute,
                limits.request_bytes_per_address_per_minute,
            );
            if let Err(wait) = counted {
                return with_retry(too_many("this address", wait).into_response(), wait);
            }
        }
    }
    let response = next.run(request).await;
    if response.status() == StatusCode::TOO_MANY_REQUESTS && !response.headers().contains_key(header::RETRY_AFTER) {
        return with_retry(response, WINDOW.as_secs());
    }
    response
}

fn with_retry(mut response: Response, wait: u64) -> Response {
    if let Ok(value) = HeaderValue::from_str(&wait.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_takes_its_requests_and_bytes_and_no_more() {
        let limiter = Limiter::default();
        assert!(limiter.take("one", 10, 2, 100).is_ok());
        assert!(limiter.take("one", 10, 2, 100).is_ok());
        assert!(limiter.take("one", 10, 2, 100).is_err(), "a third request");
        assert!(limiter.take("two", 90, 5, 100).is_ok());
        assert!(limiter.take("two", 20, 5, 100).is_err(), "more bytes than the minute allows");
        assert!(limiter.take("two", 10, 5, 100).is_ok(), "a refused request counts nothing");
    }
}
