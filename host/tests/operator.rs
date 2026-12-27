//! The duties of storing other people's records, as `ath-host` features (spec
//! section 15.4, D382): health and ready routes, limits, backups kept for a
//! retention setting, the audit log, the breach report, and logs that hold no
//! values from the records. The account page's deletion and export are in
//! `connector.rs`, beside the rest of the account page.

mod support;

use athleticstandard::model::Shape;
use serde_json::Value;
use support::*;

fn get(url: &str) -> (u16, Value) {
    let response = match ureq::get(url).call() {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(error) => panic!("{url}: {error}"),
    };
    (response.status(), response.into_json().unwrap_or(Value::Null))
}

/// `/v1/health` says the process is up. `/v1/ready` checks the directory, the
/// storage, and the sign-in provider's signing keys, and answers 503 when one
/// fails. Neither needs a sign-in.
#[test]
fn health_and_ready_need_no_sign_in() {
    let data = temporary("ath-host-ready-");
    let host = host(config(&data, Mode::Directory, &key_server()));
    let (status, health) = get(&format!("{}/v1/health", host.url));
    assert_eq!(status, 200, "{health}");
    assert_eq!(health["status"], "ok");
    assert!(ath_host::shapes::Health::schema().validate(&health).is_ok(), "{health}");
    let (status, ready) = get(&format!("{}/v1/ready", host.url));
    assert_eq!(status, 200, "{ready}");
    assert_eq!(ready["ready"], true, "{ready}");
    assert!(ath_host::shapes::Ready::schema().validate(&ready).is_ok(), "{ready}");
    let names: Vec<&str> =
        ready["checks"].as_array().unwrap().iter().map(|check| check["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["directory", "storage", "sign_in"]);

    // Nothing listens on port 9 of this machine, so the signing keys cannot be read.
    let unready = host_with_keys_at(&temporary("ath-host-unready-"), "http://127.0.0.1:9/jwks.json");
    let (status, health) = get(&format!("{}/v1/health", unready.url));
    assert_eq!(status, 200, "the process is still up: {health}");
    let (status, ready) = get(&format!("{}/v1/ready", unready.url));
    assert_eq!(status, 503, "{ready}");
    assert_eq!(ready["ready"], false);
    let sign_in = ready["checks"].as_array().unwrap().iter().find(|check| check["name"] == "sign_in").unwrap();
    assert_eq!(sign_in["ok"], false, "{ready}");
    assert!(!ready.to_string().contains("127.0.0.1"), "a problem names no address: {ready}");
}

fn host_with_keys_at(data: &std::path::Path, jwks: &str) -> Host {
    host(config(data, Mode::Directory, jwks))
}
