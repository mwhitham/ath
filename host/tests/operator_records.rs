//! What an operator's ready check says (spec section 15.4): `/v1/ready` under
//! many checks at once and with each kind of storage. The breach report's
//! line for a reader or a record that was deleted is tested in `connector.rs`,
//! beside the account page's deletions.

mod support;

use std::path::Path;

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

/// Every file under `folder` whose name starts with `.ath-host-ready`.
fn ready_files(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else { return found };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with(".ath-host-ready") {
            found.push(path.display().to_string());
        }
        if path.is_dir() {
            found.extend(ready_files(&path));
        }
    }
    found
}

/// 200 checks from 16 threads at once.
fn many_checks(url: &str) -> Vec<(u16, Value)> {
    let threads: Vec<_> = (0..16)
        .map(|thread| {
            let url = format!("{url}/v1/ready");
            std::thread::spawn(move || {
                let count = if thread < 8 { 13 } else { 12 };
                (0..count).map(|_| get(&url)).collect::<Vec<_>>()
            })
        })
        .collect();
    threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
}

/// Many `/v1/ready` checks at once all pass on storage that works, and leave
/// no file behind. Each check writes and removes a file of its own, so two
/// checks never remove each other's file.
#[test]
fn many_ready_checks_at_once_all_pass_and_leave_no_files() {
    let data = temporary("ath-host-ready-many-");
    let host = host(config(&data, Mode::Directory, &key_server()));
    let answers = many_checks(&host.url);
    assert_eq!(answers.len(), 200);
    let failed: Vec<&(u16, Value)> = answers.iter().filter(|(status, _)| *status != 200).collect();
    assert!(failed.is_empty(), "{} of 200 checks failed, such as {:?}", failed.len(), failed.first());
    assert_eq!(ready_files(&data), Vec::<String>::new(), "no check left its file");

    let (bucket, _objects) = bucket_server();
    let server = temporary("ath-host-ready-server-");
    let data = temporary("ath-host-ready-remote-");
    let remote = support::host(config(&data, Mode::LocalServer { server: &server, bucket: &bucket }, &key_server()));
    let answers = many_checks(&remote.url);
    let failed: Vec<&(u16, Value)> = answers.iter().filter(|(status, _)| *status != 200).collect();
    assert!(failed.is_empty(), "{} of 200 checks failed, such as {:?}", failed.len(), failed.first());
    assert_eq!(ready_files(&data), Vec::<String>::new(), "no check left its file");
    assert_eq!(ready_files(&server), Vec::<String>::new(), "no check wrote to the server's folder");
}

/// With libSQL storage, the host writes a working copy of each record in its
/// data folder. So the storage check also writes there, and a folder the host
/// cannot write makes the host not ready. The problem names no path.
#[test]
fn with_remote_storage_the_ready_check_writes_where_the_working_copies_go() {
    let (bucket, objects) = bucket_server();
    let server = temporary("ath-host-ready-server-");
    let data = temporary("ath-host-ready-remote-");
    let remote = host(config(&data, Mode::LocalServer { server: &server, bucket: &bucket }, &key_server()));
    let (status, ready) = get(&format!("{}/v1/ready", remote.url));
    assert_eq!(status, 200, "{ready}");
    assert!(objects.objects.lock().unwrap().is_empty(), "the check writes nothing to the bucket");

    // A file where the working copies' folder goes: nothing can be written there.
    let working = data.join("working");
    let _ = std::fs::remove_dir_all(&working);
    std::fs::write(&working, b"not a folder").unwrap();
    let (status, ready) = get(&format!("{}/v1/ready", remote.url));
    assert_eq!(status, 503, "{ready}");
    let storage = ready["checks"].as_array().unwrap().iter().find(|check| check["name"] == "storage").unwrap();
    assert_eq!(storage["ok"], false, "{ready}");
    let problem = storage["problem"].as_str().unwrap();
    assert!(problem.contains("working copies"), "{problem}");
    let directory = ready["checks"].as_array().unwrap().iter().find(|check| check["name"] == "directory").unwrap();
    assert_eq!(directory["ok"], true, "the directory still answers: {ready}");
    let text = ready.to_string();
    for private in [data.display().to_string(), server.display().to_string(), bucket.clone()] {
        assert!(!text.contains(&private), "a problem names no path or address: {text}");
    }
}
