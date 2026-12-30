//! What storage leaves behind: a restart clears every staging folder of the
//! last process, the photo list of a record has no limit, and a remote write
//! whose commit fails leaves no photo in the bucket (spec section 15.4). A
//! read or a write that waited while a record was deleted is refused, and a
//! deletion that cannot finish does not keep the host from serving.

mod support;

use std::time::{Duration, Instant};

use ath_host::directory::DeletionTarget;
use athleticstandard::model::{RecordActor, RecordData, RecordType};
use athleticstandard::store::{Changes, NewRecord, Store};
use serde_json::json;
use support::*;

/// A record on `host` with the demo package in it, and its owner's principal ID.
fn demo_copy(host: &Host) -> (String, String) {
    let owner = token("athlete-1", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    assert_eq!(created.status, 201, "{}", created.json);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let restored = send_bytes("PUT", &format!("{}/v1/athletes/{id}/package", host.url), &owner, &demo_package_zip());
    assert_eq!(restored.status, 200, "{}", restored.json);
    let athlete = runtime().block_on(host.state.directory.athlete(&id)).unwrap().unwrap();
    (id, athlete.owner_principal_id)
}

/// A read or a write that waited for the record's lock while the record was
/// deleted is refused, even when the deletion stopped before the record's
/// files went, as when the libSQL server keeps a database the operator made.
/// So it cannot change the record, or add a photo after the photos went.
#[test]
fn a_read_or_write_that_waited_for_a_deletion_is_refused() {
    let jwks = key_server();
    let host = host(config(&temporary("ath-host-waiting-"), Mode::Directory, &jwks));
    let (id, _) = demo_copy(&host);
    let state = host.state.clone();
    let (written, read) = runtime().block_on(async move {
        let deleting = state.storage.deleting(&id).await.unwrap();
        let (writer, reader) = (state.clone(), state.clone());
        let (write_id, read_id) = (id.clone(), id.clone());
        let write = tokio::spawn(async move {
            let raised = writer.storage.write(&write_id, None, |store, _| store.raise_access_epoch());
            raised.await
        });
        let read = tokio::spawn(async move { reader.storage.read(&read_id, |store| store.database_revision()).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        // The deletion stops here, before the record's files go.
        drop(deleting);
        (write.await.unwrap(), read.await.unwrap())
    });
    assert_eq!(written.expect_err("the write is refused").code, "not_found");
    assert_eq!(read.expect_err("the read is refused").code, "not_found");
}

/// The host serves at once after it starts, though a deletion it finishes
/// then waits for a bucket that does not answer. The deletion stays
/// unfinished, so nobody can read the record.
#[test]
fn a_deletion_that_waits_for_the_bucket_does_not_keep_the_host_from_starting() {
    let jwks = key_server();
    let (bucket_url, _bucket) = bucket_server();
    let data = temporary("ath-host-slow-bucket-");
    let server = temporary("ath-host-slow-bucket-server-");
    let host = host(config(&data, Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks));
    let (id, owner) = demo_copy(&host);
    let target = DeletionTarget { athlete_id: Some(id.clone()), database_id: None, shared_rows: false };
    runtime().block_on(host.state.directory.request_deletions(&owner, &[target], false)).unwrap();

    // A bucket that takes each connection and never answers.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_url = format!("http://{}", silent.local_addr().unwrap());
    std::thread::spawn(move || {
        let held: Vec<_> = silent.incoming().collect();
        drop(held);
    });
    let started = Instant::now();
    let restarted = runtime()
        .block_on(ath_host::start(config(&data, Mode::LocalServer { server: &server, bucket: &silent_url }, &jwks)))
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(20), "the host started in {:?}", started.elapsed());
    assert!(runtime().block_on(restarted.directory.deleting(&id)).unwrap(), "the deletion is not finished");
    assert!(runtime().block_on(restarted.directory.athlete(&id)).unwrap().is_none(), "nobody can read the record");
}

/// A restart removes the account downloads and merges that the last process
/// left in the staging folder. Each holds a copy of a whole record.
#[test]
fn a_restart_clears_account_downloads_and_merges() {
    let jwks = key_server();
    let data = temporary("ath-host-staging-");
    let config = config(&data, Mode::Directory, &jwks);
    host(config.clone());
    for folder in ["account-exports", "merges"] {
        let left = data.join("staging").join(folder).join("left-over");
        std::fs::create_dir_all(&left).unwrap();
        std::fs::write(left.join("athlete.ath.sqlite"), b"a copy").unwrap();
    }
    runtime().block_on(ath_host::start(config)).unwrap();
    for folder in ["account-exports", "merges"] {
        assert!(!data.join("staging").join(folder).join("left-over").exists(), "{folder} is cleared");
    }
}

/// A restart while a backup runs leaves the backup's trial restores in
/// `staging/verify/`. With folder storage, a backup runs beside the host and
/// works there. Once no backup holds its lock, a restart clears them.
#[test]
fn a_restart_during_a_backup_leaves_its_trial_restores() {
    let jwks = key_server();
    let data = temporary("ath-host-restart-during-backup-");
    let config = config(&data, Mode::Directory, &jwks);
    host(config.clone());
    let trial = data.join("staging").join("verify").join("running").join("trial").join("record");
    std::fs::create_dir_all(&trial).unwrap();
    std::fs::write(trial.join("athlete.ath.sqlite"), b"a copy").unwrap();
    // A running backup holds this lock.
    let backup = std::fs::File::create(data.join(".ath-host-backup.lock")).unwrap();
    backup.try_lock().unwrap();
    runtime().block_on(ath_host::start(config.clone())).unwrap();
    assert!(trial.join("athlete.ath.sqlite").exists(), "the running backup's trial restore stays");
    drop(backup);
    runtime().block_on(ath_host::start(config)).unwrap();
    assert!(!data.join("staging").join("verify").exists(), "a restart with no backup running clears it");
}

/// More photos than the old limit of 10,000.
const MANY_PHOTOS: usize = 10_001;

/// A record at `path` with `count` photo entries.
fn store_with_photos(path: &std::path::Path, count: usize) -> Store {
    let mut store = Store::create(path, Default::default()).unwrap();
    let mut written = 0;
    while written < count {
        let batch = (count - written).min(1000);
        let creates = (0..batch)
            .map(|index| {
                let data = athleticstandard::json::parse(
                    &json!({
                        "file_name": format!("photo-{}.png", written + index),
                        "media_type": "image/png",
                        "byte_count": 68,
                        "sha256": "d3fe8e599fb1deea9821063c744434802875c26cceeb9f2d55e8566b15a012f4",
                    })
                    .to_string(),
                )
                .unwrap();
                NewRecord::new(RecordData::decode(RecordType::Attachment, &data).unwrap(), RecordActor::Athlete)
            })
            .collect();
        store.apply(Changes { creates, ..Changes::default() }).unwrap();
        written += batch;
    }
    store
}

/// The list of a record's photo files has no limit, so a download reaches
/// every one of them.
#[test]
fn the_photo_list_has_no_limit() {
    let folder = temporary("ath-host-many-photos-");
    let store = store_with_photos(&folder.join("athlete.ath.sqlite"), MANY_PHOTOS);
    let names = ath_host::storage::attachment_names(&store).unwrap();
    assert_eq!(names.len(), MANY_PHOTOS);
}

/// With libSQL storage, deleting a record with more photos than the old limit
/// leaves none of them in the bucket. The deletion reads the list from the
/// server database, with no limit. `local_server` stands in for libSQL.
#[test]
fn deleting_a_record_with_more_photos_than_the_old_limit_leaves_none_in_the_bucket() {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let server = temporary("ath-host-many-photos-server-");
    let host = host(config(
        &temporary("ath-host-many-photos-data-"),
        Mode::LocalServer { server: &server, bucket: &bucket_url },
        &jwks,
    ));
    let directory = &host.state.directory;
    let owner = runtime().block_on(directory.principal(ISSUER, "athlete-1", None)).unwrap().principal_id;
    let id = runtime().block_on(directory.create_athlete_in(&owner, None, "active")).unwrap().resource_id;
    // The server database names the photos, and the bucket holds each one.
    let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
    let store = store_with_photos(&database, MANY_PHOTOS);
    let names = ath_host::storage::attachment_names(&store).unwrap();
    drop(store);
    {
        let mut objects = bucket.objects.lock().unwrap();
        for name in &names {
            objects.insert(ath_host::objects::ObjectStore::key(&id, name), b"a photo".to_vec());
        }
        assert_eq!(objects.len(), MANY_PHOTOS);
    }
    let target = DeletionTarget { athlete_id: Some(id.clone()), database_id: None, shared_rows: false };
    runtime().block_on(directory.request_deletions(&owner, &[target], false)).unwrap();
    let (finished, left) = runtime().block_on(ath_host::connector::account::finish_deletions(&host.state));
    assert_eq!((finished, left), (1, Vec::new()));
    assert!(bucket.objects.lock().unwrap().is_empty(), "every photo is gone");
    assert!(!database.exists(), "the server's database is gone");
}

/// A stand-in bucket whose downloads wait, while `hold` is set, until the test
/// lets them go on, as a slow bucket does. Each download reads the photo when
/// it arrives.
#[derive(Clone, Default)]
struct SlowBucket {
    objects: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>>,
    hold: std::sync::Arc<std::sync::atomic::AtomicBool>,
    asked: std::sync::Arc<tokio::sync::Notify>,
    go_on: std::sync::Arc<tokio::sync::Notify>,
}

fn slow_bucket_server() -> (String, SlowBucket) {
    use axum::body::Bytes;
    use axum::extract::{Path as UrlPath, State};
    use axum::http::StatusCode;
    let bucket = SlowBucket::default();
    async fn put(State(bucket): State<SlowBucket>, UrlPath(key): UrlPath<String>, body: Bytes) -> StatusCode {
        bucket.objects.lock().unwrap().insert(key, body.to_vec());
        StatusCode::OK
    }
    async fn get_object(
        State(bucket): State<SlowBucket>,
        UrlPath(key): UrlPath<String>,
    ) -> Result<Vec<u8>, StatusCode> {
        let found = bucket.objects.lock().unwrap().get(&key).cloned();
        if bucket.hold.load(std::sync::atomic::Ordering::SeqCst) {
            bucket.asked.notify_one();
            bucket.go_on.notified().await;
        }
        found.ok_or(StatusCode::NOT_FOUND)
    }
    async fn remove(State(bucket): State<SlowBucket>, UrlPath(key): UrlPath<String>) -> StatusCode {
        bucket.objects.lock().unwrap().remove(&key);
        StatusCode::NO_CONTENT
    }
    let router = axum::Router::new()
        .route("/test-bucket/{*key}", axum::routing::get(get_object).put(put).delete(remove))
        .with_state(bucket.clone());
    (format!("http://{}", serve_router(router)), bucket)
}

/// With libSQL storage, a download fetches the record's photos into its
/// working copy. A deletion that runs while a photo is on its way leaves no
/// file of the record behind: the photo is not written once the deletion
/// began.
#[test]
fn a_photo_fetched_while_the_record_is_deleted_is_not_written() {
    let jwks = key_server();
    let (bucket_url, bucket) = slow_bucket_server();
    let data = temporary("ath-host-fetch-and-delete-");
    let server = temporary("ath-host-fetch-and-delete-server-");
    let host = host(config(&data, Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks));
    let (id, _) = demo_copy(&host);
    assert_eq!(bucket.objects.lock().unwrap().len(), 1, "the demo record's photo is in the bucket");
    let state = host.state.clone();
    let working = data.join("working").join(&id);
    let fetched = runtime().block_on(async move {
        // The working copy has no photo file, so the download fetches it.
        state.storage.discard_working_copy(&id).await;
        bucket.hold.store(true, std::sync::atomic::Ordering::SeqCst);
        let fetching = state.clone();
        let fetch_id = id.clone();
        let fetch = tokio::spawn(async move { fetching.storage.ensure_attachment_files(&fetch_id).await });
        bucket.asked.notified().await;
        // The photo is on its way. The record is deleted meanwhile.
        let deleted = tokio::time::timeout(Duration::from_secs(20), async {
            let deleting = state.storage.deleting(&id).await.unwrap();
            deleting.delete_photos().await.unwrap();
            deleting.delete_storage().await.unwrap();
        });
        deleted.await.expect("the deletion does not wait for the download");
        bucket.go_on.notify_one();
        fetch.await.unwrap()
    });
    assert!(fetched.is_err(), "the download of a deleted record fails");
    assert!(!working.exists(), "no file of the deleted record is left: {:?}", std::fs::read_dir(&working).ok());
}

/// A remote write sends its new photos to the bucket before it commits. When
/// the commit fails, those photos are removed, so none is left without its
/// record. The retry stores the photo again.
#[test]
fn a_failed_commit_leaves_no_photo_in_the_bucket() {
    let jwks = key_server();
    let (bucket_url, bucket) = bucket_server();
    let server = temporary("ath-host-commit-server-");
    let host =
        host(config(&temporary("ath-host-commit-"), Mode::LocalServer { server: &server, bucket: &bucket_url }, &jwks));
    let owner = token("athlete-1", ATHLETE_APP);
    let created = call("POST", &format!("{}/v1/athletes", host.url), &owner, Some(json!({})), None);
    let id = created.json["athlete_id"].as_str().unwrap().to_string();
    let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
    let sql = "CREATE TRIGGER injected_failure BEFORE INSERT ON athlete_reports BEGIN SELECT RAISE(ABORT, 'injected failure'); END;";
    rusqlite::Connection::open(&database).unwrap().execute_batch(sql).unwrap();
    let uploaded = send_bytes("POST", &format!("{}/v1/athletes/{id}/uploads", host.url), &owner, &demo_photo());
    let request = json!({ "record_type": "athlete_report", "data": report("With a photo."), "attachments": [uploaded.json["upload_id"]] });
    let url = format!("{}/v1/athletes/{id}/records", host.url);
    let failed = call("POST", &url, &owner, Some(request.clone()), Some("photo-1"));
    assert_eq!(failed.status, 500, "{}", failed.json);
    assert!(bucket.objects.lock().unwrap().is_empty(), "no photo is left without its record");

    rusqlite::Connection::open(&database).unwrap().execute_batch("DROP TRIGGER injected_failure;").unwrap();
    let retried = call("POST", &url, &owner, Some(request), Some("photo-1"));
    assert_eq!(retried.status, 201, "{}", retried.json);
    assert_eq!(bucket.objects.lock().unwrap().len(), 1);
}
