//! The host test kit (D314) passes against `ath-host` in directory and remote
//! mode, and fails a host whose export is not the complete record (3.0.0 spec
//! section 15, step 9). Every record is invented.

mod support;

use athleticstandard::runtime::host_kit;
use athleticstandard::runtime::host_sync::Host as Client;
use axum::extract::Path as UrlPath;
use axum::http::HeaderValue;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use support::*;

fn with_demo(host: &Host, owner: &str) -> String {
    let created = call("POST", &format!("{}/v1/athletes", host.url), owner, Some(json!({})), None);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let loaded = send_bytes("PUT", &format!("{}/v1/athletes/{id}/package", host.url), owner, &demo_package_zip());
    assert_eq!(loaded.status, 200, "{}", loaded.json);
    id
}

fn kit(url: &str, owner: &str, id: &str, write: bool) -> host_kit::KitReport {
    let folder = temporary("ath-host-kit-");
    host_kit::run(&Client::new(url, owner), url, id, write, &folder).unwrap()
}

fn passes(host: &Host) {
    let owner = token("athlete-1", ATHLETE_APP);
    let id = with_demo(host, &owner);
    let report = kit(&host.url, &owner, &id, true);
    let failed: Vec<_> = report.checks.iter().filter(|check| !check.passed).collect();
    assert!(report.passed && failed.is_empty(), "{failed:#?}");
    let names: Vec<&str> = report.checks.iter().map(|check| check.name).collect();
    assert_eq!(
        names,
        [
            "export_downloads",
            "export_is_a_complete_package",
            "manifest_digest",
            "export_restores",
            "export_holds_every_listed_record",
            "export_is_repeatable",
            "export_after_a_write",
            "sync_support",
        ]
    );
}

#[test]
fn ath_host_passes_the_test_kit_in_directory_mode() {
    let jwks = key_server();
    passes(&host(config(&temporary("ath-host-kit-dir-"), Mode::Directory, &jwks)));
}

#[test]
fn ath_host_passes_the_test_kit_in_remote_mode() {
    let jwks = key_server();
    let (bucket_url, _bucket) = bucket_server();
    let server = temporary("ath-host-kit-server-");
    passes(&host(config(
        &temporary("ath-host-kit-remote-"),
        Mode::LocalServer { server: &server, bucket: &bucket_url },
        &jwks,
    )));
}

/// A host that serves a real export with a wrong digest and leaves a listed
/// record out.
#[test]
fn a_host_whose_export_is_not_the_complete_record_fails() {
    let zip = demo_package_zip();
    let missing = "01890f3e-e7d3-7cc0-88c8-0000000000aa";
    let router = Router::new()
        .route(
            "/v1/athletes/{id}/export",
            get(move |UrlPath(_): UrlPath<String>| {
                let zip = zip.clone();
                async move {
                    let mut response = zip.into_response();
                    response.headers_mut().insert("content-type", HeaderValue::from_static("application/zip"));
                    response.headers_mut().insert("x-manifest-digest", HeaderValue::from_static("0000"));
                    response
                }
            }),
        )
        .route(
            "/v1/athletes/{id}/changes",
            get(move |UrlPath(_): UrlPath<String>| async move {
                Json(json!({ "from": 0, "to": 1, "complete": true,
                    "changes": [{ "database_revision": 1, "record_id": missing, "record_revision": 1, "kind": "revision" }] }))
            }),
        );
    let address = serve_router(router);
    let url = format!("http://{address}");
    let report = kit(&url, "any-token", "ath_00000000000000000000000000000000", false);
    assert!(!report.passed);
    let failed: Vec<&str> = report.checks.iter().filter(|check| !check.passed).map(|check| check.name).collect();
    assert!(failed.contains(&"manifest_digest"), "{failed:?}");
    assert!(failed.contains(&"export_holds_every_listed_record"), "{failed:?}");
    assert!(failed.contains(&"sync_support"), "{failed:?}");
}
