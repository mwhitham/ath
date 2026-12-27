//! The provider rules against a fake provider on 127.0.0.1 (spec 3.2.0
//! section 8): code exchange and refresh rotation; a 401, a refresh, and one
//! retry; 429 and Withings 601 back-off; paging and window splitting;
//! revocation; and a key or token never appearing in any message. Waits are
//! recorded, not slept. Every key, token, and value is invented.

#[path = "support/fake_server.rs"]
mod fake_server;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use athleticstandard_connect::fetch::{self, Page};
use athleticstandard_connect::http::Client;
use athleticstandard_connect::login::{Login, LoginStore, MemoryLoginStore};
use athleticstandard_connect::oauth::{self, Credentials, Endpoints, Pkce, Revoked};
use athleticstandard_connect::pace::RecordingWaiter;
use athleticstandard_connect::providers::ProviderId;
use athleticstandard_connect::session::Session;
use athleticstandard_connect::window::Window;
use athleticstandard_connect::ConnectError;
use chrono::NaiveDate;
use fake_server::{Answer, FakeServer};
use serde_json::json;

const NOW: i64 = 1_790_000_000;
const SECRET: &str = "invented-client-secret";

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn login(access: &str, refresh: &str, expires_at: i64) -> Login {
    Login {
        client_id: Some("invented-client".into()),
        client_secret: Some(SECRET.into()),
        access_token: Some(access.into()),
        refresh_token: Some(refresh.into()),
        expires_at: Some(expires_at),
        ..Login::default()
    }
}

fn session<'a>(
    provider: ProviderId,
    server: &FakeServer,
    store: &'a MemoryLoginStore,
    waiter: &'a RecordingWaiter,
) -> Session<'a> {
    let endpoints = Endpoints::at(provider.connection(), &server.root).unwrap();
    Session::new(provider, endpoints, store, waiter, NOW).unwrap()
}

#[test]
fn a_code_is_exchanged_and_a_rotated_refresh_token_is_saved_first() {
    let server = FakeServer::start(|seen| match (seen.path(), seen.param("grant_type").as_deref()) {
        ("/oauth/oauth2/token", Some("authorization_code")) => {
            Answer::json(200, json!({"access_token": "access-1", "refresh_token": "refresh-1", "expires_in": 3600}))
        }
        ("/oauth/oauth2/token", Some("refresh_token"))
            if seen.param("refresh_token").as_deref() == Some("refresh-1") =>
        {
            Answer::json(200, json!({"access_token": "access-2", "refresh_token": "refresh-2", "expires_in": 3600}))
        }
        ("/oauth/oauth2/token", Some("refresh_token")) => {
            Answer::json(200, json!({"access_token": "access-3", "expires_in": 3600}))
        }
        ("/developer/v2/user/measurement/body", _) => Answer::json(200, json!({"weight_kilogram": 70.5})),
        _ => Answer::text(404, ""),
    });
    let connection = ProviderId::Whoop.connection();
    let endpoints = Endpoints::at(connection, &server.root).unwrap();
    let client = Client::new(connection.label);
    let oauth = connection.oauth().unwrap();
    let credentials = Credentials { client_id: "invented-client", client_secret: SECRET };
    let answer = oauth::exchange_code(
        &client,
        oauth,
        &endpoints,
        credentials,
        "code-1",
        "http://127.0.0.1:48120/callback",
        None,
    )
    .unwrap();
    assert_eq!((answer.access_token.as_str(), answer.refresh_token.as_deref()), ("access-1", Some("refresh-1")));
    let exchange = &server.seen_at("/oauth/oauth2/token")[0];
    assert_eq!(exchange.param("client_secret").as_deref(), Some(SECRET));
    assert_eq!(exchange.param("code").as_deref(), Some("code-1"));

    // The token expires within 5 minutes, so the first data call refreshes.
    let mut saved = login("access-1", "refresh-1", NOW + 200);
    saved.absorb(answer, NOW - 3400);
    let store = MemoryLoginStore::with(ProviderId::Whoop, saved);
    let waiter = RecordingWaiter::new();
    let whoop = session(ProviderId::Whoop, &server, &store, &waiter);
    let body = whoop.get_json("/v2/user/measurement/body", "the body measurements").unwrap();
    assert_eq!(body["weight_kilogram"], 70.5);
    let kept = store.load(ProviderId::Whoop).unwrap();
    assert_eq!((kept.access_token.as_deref(), kept.refresh_token.as_deref()), (Some("access-2"), Some("refresh-2")));
    assert_eq!(store.save_count(), 1, "the rotated token was saved before the data call");
    let data = server.seen_at("/developer/v2/user/measurement/body");
    assert_eq!(data[0].header("authorization"), Some("Bearer access-2"));

    // An answer without a refresh token keeps the one saved.
    let mut stale = kept.clone();
    stale.expires_at = Some(NOW);
    let store = MemoryLoginStore::with(ProviderId::Whoop, stale);
    let again = session(ProviderId::Whoop, &server, &store, &waiter);
    again.get_json("/v2/user/measurement/body", "the body measurements").unwrap();
    let kept = store.load(ProviderId::Whoop).unwrap();
    assert_eq!((kept.access_token.as_deref(), kept.refresh_token.as_deref()), (Some("access-3"), Some("refresh-2")));
}

#[test]
fn a_refused_refresh_needs_a_new_sign_in() {
    let server = FakeServer::start(|seen| match seen.path() {
        "/oauth/oauth2/token" => Answer::json(400, json!({"error": "invalid_grant"})),
        _ => Answer::json(200, json!({})),
    });
    let store = MemoryLoginStore::with(ProviderId::Whoop, login("access-1", "refresh-1", NOW - 1));
    let waiter = RecordingWaiter::new();
    let whoop = session(ProviderId::Whoop, &server, &store, &waiter);
    let error = whoop.get_json("/v2/cycle", "cycles").unwrap_err();
    assert!(error.reconnect_needed(), "{error}");
    assert_eq!(error.to_string(), "the WHOOP login no longer works. Sign in again with ath connect whoop");
    assert!(store.load(ProviderId::Whoop).unwrap().reconnect_needed);
    let endpoints = Endpoints::at(ProviderId::Whoop.connection(), &server.root).unwrap();
    assert!(Session::new(ProviderId::Whoop, endpoints, &store, &waiter, NOW).err().unwrap().reconnect_needed());
}

#[test]
fn a_401_refreshes_once_and_retries_once() {
    let server = FakeServer::start(|seen| match seen.path() {
        "/oauth/oauth2/token" => {
            Answer::json(200, json!({"access_token": "access-2", "refresh_token": "refresh-2", "expires_in": 3600}))
        }
        "/developer/v2/cycle" if seen.header("authorization") == Some("Bearer access-2") => {
            Answer::json(200, json!({"records": [], "next_token": null}))
        }
        _ => Answer::json(401, json!({})),
    });
    let store = MemoryLoginStore::with(ProviderId::Whoop, login("access-1", "refresh-1", NOW + 7200));
    let waiter = RecordingWaiter::new();
    let whoop = session(ProviderId::Whoop, &server, &store, &waiter);
    whoop.get_json("/v2/cycle", "cycles").unwrap();
    assert_eq!(server.seen_at("/oauth/oauth2/token").len(), 1);
    assert_eq!(server.seen_at("/developer/v2/cycle").len(), 2);

    // A second 401 after the refresh is reported, and noted as a refusal.
    let refusing = FakeServer::start(|seen| match seen.path() {
        "/oauth/oauth2/token" => {
            Answer::json(200, json!({"access_token": "access-2", "refresh_token": "refresh-2", "expires_in": 3600}))
        }
        _ => Answer::json(401, json!({})),
    });
    let store = MemoryLoginStore::with(ProviderId::Whoop, login("access-1", "refresh-1", NOW + 7200));
    let whoop = session(ProviderId::Whoop, &refusing, &store, &waiter);
    let error = whoop.get_json("/v2/cycle", "cycles").unwrap_err();
    assert_eq!(error, ConnectError::Status { provider: "WHOOP", what: "cycles".into(), status: 401 });
    assert_eq!(refusing.seen_at("/oauth/oauth2/token").len(), 1, "one refresh only");
    assert_eq!(refusing.seen_at("/developer/v2/cycle").len(), 2, "one retry only");
    let since = store.load(ProviderId::Whoop).unwrap().denied_since.unwrap();
    assert!((NOW..NOW + 60).contains(&since), "the refusal was noted at {since}");
}

#[test]
fn a_full_day_of_refusals_needs_a_new_sign_in() {
    let server = FakeServer::start(|_| Answer::json(403, json!({})));
    let mut refused = login("access-1", "refresh-1", NOW + 7200);
    refused.denied_since = Some(NOW - 24 * 60 * 60);
    let store = MemoryLoginStore::with(ProviderId::Polar, refused);
    let waiter = RecordingWaiter::new();
    let polar = session(ProviderId::Polar, &server, &store, &waiter);
    assert!(polar.get_json("/v3/exercises", "exercises").unwrap_err().reconnect_needed());
    assert!(store.load(ProviderId::Polar).unwrap().reconnect_needed);
}

#[test]
fn a_429_waits_15_30_then_60_seconds_and_then_stops() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let server = FakeServer::start(move |_| {
        if counter.fetch_add(1, Ordering::SeqCst) < 2 {
            Answer::json(429, json!({}))
        } else {
            Answer::json(200, json!([]))
        }
    });
    let store = MemoryLoginStore::with(ProviderId::Polar, login("access-1", "", NOW + 7200));
    let waiter = RecordingWaiter::new();
    let polar = session(ProviderId::Polar, &server, &store, &waiter);
    polar.get_json("/v3/exercises", "exercises").unwrap();
    let backed: Vec<Duration> = waiter.waits().into_iter().filter(|wait| *wait >= Duration::from_secs(15)).collect();
    assert_eq!(backed, [Duration::from_secs(15), Duration::from_secs(30)]);

    let always = FakeServer::start(|_| Answer::json(429, json!({})));
    let waiter = RecordingWaiter::new();
    let polar = session(ProviderId::Polar, &always, &store, &waiter);
    let error = polar.get_json("/v3/exercises", "exercises").unwrap_err();
    assert_eq!(error, ConnectError::RateLimited { provider: "Polar" });
    assert!(error.stops_provider());
    let backed: Vec<Duration> = waiter.waits().into_iter().filter(|wait| *wait >= Duration::from_secs(15)).collect();
    assert_eq!(backed, [Duration::from_secs(15), Duration::from_secs(30), Duration::from_secs(60)]);
    assert_eq!(always.seen().len(), 4);
}

#[test]
fn retry_after_is_honoured() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let server = FakeServer::start(move |_| {
        if counter.fetch_add(1, Ordering::SeqCst) == 0 {
            Answer::json(429, json!({})).header("Retry-After", "7")
        } else {
            Answer::json(200, json!([]))
        }
    });
    let store = MemoryLoginStore::with(ProviderId::Polar, login("access-1", "", NOW + 7200));
    let waiter = RecordingWaiter::new();
    let polar = session(ProviderId::Polar, &server, &store, &waiter);
    polar.get_json("/v3/exercises", "exercises").unwrap();
    assert!(waiter.waits().contains(&Duration::from_secs(7)));
    assert!(!waiter.waits().contains(&Duration::from_secs(15)));
}

#[test]
fn withings_status_601_backs_off_like_a_429() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let server = FakeServer::start(move |seen| {
        assert_eq!(seen.method, "POST");
        if counter.fetch_add(1, Ordering::SeqCst) < 2 {
            Answer::json(200, json!({"status": 601, "error": "Too many requests"}))
        } else {
            Answer::json(200, json!({"status": 0, "body": {"measuregrps": [], "more": 0}}))
        }
    });
    let store = MemoryLoginStore::with(ProviderId::Withings, login("access-1", "refresh-1", NOW + 7200));
    let waiter = RecordingWaiter::new();
    let withings = session(ProviderId::Withings, &server, &store, &waiter);
    withings.post_form("/measure", &[("action", "getmeas".into())], "body measures").unwrap();
    let backed: Vec<Duration> = waiter.waits().into_iter().filter(|wait| *wait >= Duration::from_secs(15)).collect();
    assert_eq!(backed, [Duration::from_secs(15), Duration::from_secs(30)]);
}

#[test]
fn lists_follow_their_pages_and_a_failing_window_is_split() {
    // WHOOP pages through next_token.
    let server = FakeServer::start(|seen| match seen.param("nextToken").as_deref() {
        None => Answer::json(200, json!({"records": [{"id": 1}, {"id": 2}], "next_token": "page-2"})),
        Some("page-2") => Answer::json(200, json!({"records": [{"id": 3}], "next_token": ""})),
        _ => Answer::text(500, ""),
    });
    let store = MemoryLoginStore::with(ProviderId::Whoop, login("access-1", "refresh-1", NOW + 7200));
    let waiter = RecordingWaiter::new();
    let whoop = session(ProviderId::Whoop, &server, &store, &waiter);
    let kind = ProviderId::Whoop.connection().kind("cycles").unwrap();
    let mut pages: Vec<Page> = Vec::new();
    let failed = fetch::fetch(&whoop, kind, Window::new(day("2026-08-01"), day("2026-08-10")), false, &mut |page| {
        pages.push(page);
        Ok(())
    })
    .unwrap();
    assert!(failed.is_empty());
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].items.len(), 3);
    let first = &server.seen()[0];
    assert_eq!(first.param("start").as_deref(), Some("2026-08-01T00:00:00.000Z"));
    assert_eq!(first.param("end").as_deref(), Some("2026-08-11T00:00:00.000Z"));
    assert_eq!(first.param("limit").as_deref(), Some("25"));

    // A Polar window that holds a failing day is split down to that day.
    let polar_server = FakeServer::start(|seen| {
        let from = seen.param("from").unwrap();
        let to = seen.param("to").unwrap();
        if from.as_str() <= "2026-08-03" && "2026-08-03" <= to.as_str() {
            Answer::text(503, "")
        } else {
            Answer::json(200, json!([{ "start_time": format!("{from}T00:00:00"), "steps": 100 }]))
        }
    });
    let store = MemoryLoginStore::with(ProviderId::Polar, login("access-1", "", NOW + 7200));
    let polar = session(ProviderId::Polar, &polar_server, &store, &waiter);
    let kind = ProviderId::Polar.connection().kind("activity").unwrap();
    let mut windows = Vec::new();
    let failed = fetch::fetch(&polar, kind, Window::new(day("2026-08-01"), day("2026-08-04")), true, &mut |page| {
        windows.push(page.window.texts().0);
        Ok(())
    })
    .unwrap();
    assert_eq!(windows, ["2026-08-01", "2026-08-04"]);
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0.texts().0, "2026-08-03");
}

#[test]
fn a_repeated_page_token_stops_the_list() {
    let server = FakeServer::start(|_| Answer::json(200, json!({"records": [{"id": 1}], "next_token": "same"})));
    let store = MemoryLoginStore::with(ProviderId::Whoop, login("access-1", "refresh-1", NOW + 7200));
    let waiter = RecordingWaiter::new();
    let whoop = session(ProviderId::Whoop, &server, &store, &waiter);
    let kind = ProviderId::Whoop.connection().kind("sleep").unwrap();
    let error = fetch::fetch(&whoop, kind, Window::new(day("2026-08-01"), day("2026-08-02")), false, &mut |_| Ok(()))
        .unwrap_err();
    assert_eq!(error.to_string(), "WHOOP's answer for sleep and naps could not be read");
}

#[test]
fn logins_are_cancelled_at_the_provider() {
    let server = FakeServer::start(|seen| match (seen.method.as_str(), seen.path()) {
        ("DELETE", "/developer/v2/user/access") | ("DELETE", "/v3/users/4242") => Answer::text(204, ""),
        ("POST", "/api/partners/oauth/revoke") => Answer::json(200, json!({})),
        _ => Answer::text(400, ""),
    });
    let client = Client::new("test");
    let mut polar = login("access-p", "", NOW + 7200);
    polar.user_id = Some("4242".into());
    for (provider, saved) in [
        (ProviderId::Whoop, login("access-w", "refresh-w", NOW + 7200)),
        (ProviderId::Polar, polar),
        (ProviderId::Ultrahuman, login("access-u", "refresh-u", NOW + 7200)),
    ] {
        let endpoints = Endpoints::at(provider.connection(), &server.root).unwrap();
        assert_eq!(
            oauth::revoke(&client, provider.connection(), &endpoints, &saved).unwrap(),
            Revoked::Done,
            "{provider}"
        );
    }
    let revoke = &server.seen_at("/api/partners/oauth/revoke")[0];
    assert_eq!(revoke.param("token").as_deref(), Some("refresh-u"));
    assert_eq!(server.seen_at("/v3/users/4242")[0].header("authorization"), Some("Bearer access-p"));
    let withings = Endpoints::at(ProviderId::Withings.connection(), &server.root).unwrap();
    assert_eq!(
        oauth::revoke(&client, ProviderId::Withings.connection(), &withings, &login("a", "r", NOW)).unwrap(),
        Revoked::NotOffered
    );
}

#[test]
fn a_garmin_key_never_appears_in_a_message_or_an_answer() {
    const KEY: &str = "invented-garmin-personal-key";
    let refused = FakeServer::start(|_| Answer::text(401, KEY));
    let store = MemoryLoginStore::with(ProviderId::Garmin, Login { api_key: Some(KEY.into()), ..Login::default() });
    let waiter = RecordingWaiter::new();
    let garmin = session(ProviderId::Garmin, &refused, &store, &waiter);
    let error = garmin
        .get_json("/usersummary-service/usersummary/daily?calendarDate=2026-08-09", "the daily summary")
        .unwrap_err();
    assert!(!error.to_string().contains(KEY));
    assert_eq!(refused.seen()[0].header("authorization"), Some(format!("ApiKey {KEY}").as_str()));

    let echoing = FakeServer::start(|seen| match seen.path() {
        "/personalapitoken-service/personal-api/personal-api-key/token" => Answer::text(200, "aaaa.bbbbbbbb.cccc"),
        _ => Answer::json(
            200,
            json!({"calendarDate": "2026-08-09", "totalSteps": 1000, "echo": KEY, "accessToken": "aaaa.bbbbbbbb.cccc", "note": "aaaa.bbbbbbbb.cccc"}),
        ),
    });
    let garmin = session(ProviderId::Garmin, &echoing, &store, &waiter);
    let value =
        garmin.get_json("/usersummary-service/usersummary/daily?calendarDate=2026-08-09", "the daily summary").unwrap();
    assert_eq!(value, json!({"calendarDate": "2026-08-09", "totalSteps": 1000}));
    let data = echoing.seen_at("/usersummary-service/usersummary/daily");
    assert_eq!(data[0].header("authorization"), Some("Bearer aaaa.bbbbbbbb.cccc"));
}

#[test]
fn a_file_comes_only_from_the_provider_own_hosts() {
    let server = FakeServer::start(|seen| match seen.path() {
        "/personalapitoken-service/personal-api/personal-api-key/token" => Answer::text(200, "aaaa.bbbbbbbb.cccc"),
        "/download-service/files/activity/1" => Answer::text(302, "").header("Location", "/files/1.zip"),
        "/files/1.zip" => Answer::bytes(b"PK-invented".to_vec()),
        "/download-service/files/activity/2" => {
            Answer::text(302, "").header("Location", "https://files.example.org/2.zip")
        }
        "/download-service/files/activity/3" => Answer::text(302, "").header("Location", "http://cdn.garmin.com/3.zip"),
        _ => Answer::text(404, ""),
    });
    let store =
        MemoryLoginStore::with(ProviderId::Garmin, Login { api_key: Some("k-1234".into()), ..Login::default() });
    let waiter = RecordingWaiter::new();
    let garmin = session(ProviderId::Garmin, &server, &store, &waiter);
    assert_eq!(garmin.download("/download-service/files/activity/1", "a file").unwrap(), b"PK-invented");
    for id in [2, 3] {
        let error = garmin.download(&format!("/download-service/files/activity/{id}"), "a file").unwrap_err();
        assert_eq!(error, ConnectError::ForeignHost { provider: "Garmin" });
    }
}

#[test]
fn the_browser_comes_back_to_this_computer_with_the_code() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let redirect = oauth::loopback_redirect(listener.local_addr().unwrap().port());
    let provider = FakeServer::start(|seen| {
        let redirect = seen.param("redirect_uri").unwrap();
        let state = seen.param("state").unwrap();
        assert_eq!(seen.param("code_challenge_method").as_deref(), Some("S256"));
        Answer::text(302, "").header("Location", &format!("{redirect}?code=code-9&state={state}"))
    });
    let connection = ProviderId::Google.connection();
    let endpoints = Endpoints::at(connection, &provider.root).unwrap();
    let pkce = Pkce::new();
    let state = oauth::random_text();
    let address =
        oauth::authorize_address(connection.oauth().unwrap(), &endpoints, "client-9", &redirect, &state, Some(&pkce));
    let mut browser = move || {
        let _ = ureq::get(&address).call();
        Ok(())
    };
    let code = oauth::wait_for_code(listener, &state, Duration::from_secs(20), &mut browser).unwrap();
    assert_eq!(code, "code-9");
}

#[test]
fn a_declined_sign_in_ends_the_wait_at_once() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let started = std::time::Instant::now();
    let mut declined = || Err("the athlete did not open the sign-in page, so nothing was saved".to_string());
    let error = oauth::wait_for_code(listener, "state", Duration::from_secs(20), &mut declined).unwrap_err();
    assert_eq!(error, ConnectError::SignIn("the athlete did not open the sign-in page, so nothing was saved".into()));
    assert!(started.elapsed() < Duration::from_secs(5), "the wait did not run to its end");
}
