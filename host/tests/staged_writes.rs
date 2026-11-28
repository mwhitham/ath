//! Large writes in pieces (3.0.0 spec release gate 2, #62): a three-hour ride
//! with eight recordings and a 24-hour ride, sent in pieces, interrupted at
//! several points, committed exactly once, with nothing partial visible before
//! the commit. Directory mode, and remote mode with two host copies sharing a
//! stand-in server. Every reading is invented.

mod support;

use std::path::{Path, PathBuf};

use athleticstandard::model::{ReadingValue, RecordData};
use serde_json::{json, Value};
use support::*;

const SOURCE: &str = "01890f3e-e7d3-7cc0-88c8-000000000b01";
const RIDE: &str = "01890f3e-e7d3-7cc0-88c8-000000000b02";
const LONG_RIDE: &str = "01890f3e-e7d3-7cc0-88c8-000000000b03";
const LONG_POWER: &str = "01890f3e-e7d3-7cc0-88c8-000000000b04";
const RIDE_START: &str = "2026-06-01T07:00:00.000Z";
const LONG_START: &str = "2026-06-03T00:00:00.000Z";
/// One hour of readings at one a second.
const PIECE: u64 = 3_600;

/// The eight quantities a bike computer records, with a unit each.
const CHANNELS: [(&str, &str); 8] = [
    ("heart_rate", "bpm"),
    ("power", "W"),
    ("cadence", "rpm"),
    ("speed", "m/s"),
    ("distance", "m"),
    ("altitude", "m"),
    ("temperature", "°C"),
    ("position", "deg"),
];

fn channel_id(index: usize) -> String {
    format!("01890f3e-e7d3-7cc0-88c8-00000000c0{index:02}")
}

fn receipt(at: &str) -> Value {
    json!({ "timestamp_text": at, "utc_offset_text": "Z", "utc_offset_meaning": "documented_recording_offset", "timestamp_basis": "source_instant" })
}

fn workout(id: &str, start: &str, end: &str) -> Value {
    json!({ "record_type": "workout_session", "record_id": id, "data": {
        "source_id": SOURCE, "received_at": end, "received_at_basis": "import_time",
        "start_at": start, "end_at": end, "input_start_timestamp": receipt(start),
        "input_end_timestamp": receipt(end), "source_reported_summaries": [],
        "sport": "cycling", "machine": "none" } })
}

fn recording(id: &str, workout: &str, start: &str, quantity: &str, unit: &str, pieces: u64) -> Value {
    json!({ "record_type": "device_recording", "record_id": id, "piece_count": pieces, "data": {
        "source_id": SOURCE, "received_at": start, "received_at_basis": "import_time",
        "quantity": quantity, "unit": unit, "reading_kind": "instant", "start_at": start, "end_at": start,
        "input_start_timestamp": receipt(start), "window_ms": 1, "reading_count": 0,
        "workout_session_id": workout, "blocks": [] } })
}

/// An invented reading for `quantity` at `second`.
fn value(quantity: &str, second: u64) -> Value {
    let wave = (second * 37 % 90) as f64;
    match quantity {
        "heart_rate" => json!(120.0 + wave / 3.0),
        "power" => json!(180.0 + wave),
        "cadence" => json!(80.0 + wave / 10.0),
        "speed" => json!(8.0 + wave / 100.0),
        "distance" => json!(second as f64 * 8.5),
        "altitude" => json!(400.0 + wave / 2.0),
        "temperature" => json!(18.0 + wave / 30.0),
        "position" => json!([46.0 + second as f64 * 1e-5, 7.0 + second as f64 * 2e-5]),
        other => panic!("{other}"),
    }
}

/// Readings `piece * PIECE .. (piece + 1) * PIECE` seconds, as one piece body.
fn piece_body(quantity: &str, piece: u64) -> Value {
    let seconds = piece * PIECE..(piece + 1) * PIECE;
    json!({
        "offsets_ms": seconds.clone().map(|second| second * 1000).collect::<Vec<_>>(),
        "values": seconds.map(|second| value(quantity, second)).collect::<Vec<_>>(),
    })
}

fn put(_host: &Host, owner: &str, base: &str, record: usize, piece: u64, body: Value) -> Reply {
    call("PUT", &format!("{base}/pieces/{record}/{piece}"), owner, Some(body), None)
}

fn received(host: &Host, owner: &str, base: &str) -> Vec<(u64, u64)> {
    let _ = host;
    let view = call("GET", base, owner, None, None);
    assert_eq!(view.status, 200, "{}", view.json);
    view.json["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|piece| (piece["record_index"].as_u64().unwrap(), piece["piece"].as_u64().unwrap()))
        .collect()
}

fn count(host: &Host, owner: &str, id: &str, record_type: &str) -> usize {
    let url = format!("{}/v1/athletes/{id}/records?record_type={record_type}", host.url);
    let listed = call("GET", &url, owner, None, None);
    assert_eq!(listed.status, 200, "{}", listed.json);
    listed.json["records"].as_array().unwrap().len()
}

/// Nothing from a staged write is visible on any host copy before its commit.
fn nothing_visible(hosts: &[Host], owner: &str, id: &str, workouts: usize, recordings: usize) {
    for host in hosts {
        assert_eq!(count(host, owner, id, "workout_session"), workouts);
        assert_eq!(count(host, owner, id, "device_recording"), recordings);
    }
}

fn start(host: &Host, owner: &str, id: &str, records: Vec<Value>) -> String {
    let started = call(
        "POST",
        &format!("{}/v1/athletes/{id}/staged-writes", host.url),
        owner,
        Some(json!({ "records": records })),
        None,
    );
    assert_eq!(started.status, 201, "{}", started.json);
    assert_eq!(started.json["pieces"], json!([]));
    let write_id = started.json["write_id"].as_str().unwrap();
    format!("{}/v1/athletes/{id}/staged-writes/{write_id}", host.url)
}

fn commit(owner: &str, base: &str, key: &str) -> Reply {
    call("POST", &format!("{base}/commit"), owner, None, Some(key))
}

fn staged_rides(hosts: &[Host], server: Option<&Path>) {
    let writer = &hosts[0];
    let reader = hosts.last().unwrap();
    let owner = token("athlete-1", ATHLETE_APP);
    let id = create_athlete(writer, &owner);
    let source = json!({ "record_type": "source", "data": { "source_type": "wearable",
        "data_writer": "Example bike computer", "data_route": "fit_file" } });
    let mut source = source;
    source["record_id"] = json!(SOURCE);
    // The reader builds its working copy now, so later it must follow the log.
    assert_eq!(call("GET", &format!("{}/v1/athletes/{id}/export", reader.url), &owner, None, None).status, 200);

    // ---- The three-hour ride: a source, a workout, eight recordings, 24 pieces.
    let mut records = vec![source, workout(RIDE, RIDE_START, "2026-06-01T10:00:00.000Z")];
    for (index, (quantity, unit)) in CHANNELS.iter().enumerate() {
        records.push(recording(&channel_id(index), RIDE, RIDE_START, quantity, unit, 3));
    }
    let base = start(writer, &owner, &id, records);

    // Interrupted after the first hour of every channel.
    for (index, (quantity, _)) in CHANNELS.iter().enumerate() {
        assert_eq!(put(writer, &owner, &base, index + 2, 0, piece_body(quantity, 0)).status, 200);
    }
    let after_first_hour: Vec<(u64, u64)> = (2..10).map(|record| (record, 0)).collect();
    assert_eq!(received(writer, &owner, &base), after_first_hour);
    let early = commit(&owner, &base, "ride-early");
    assert_eq!(early.status, 422, "{}", early.json);
    nothing_visible(hosts, &owner, &id, 0, 0);

    // A piece sent again changes nothing; a different piece under its number
    // is refused, and so is a piece that does not fit its recording.
    assert_eq!(put(writer, &owner, &base, 2, 0, piece_body("heart_rate", 0)).status, 200);
    assert_eq!(put(writer, &owner, &base, 2, 0, piece_body("heart_rate", 1)).status, 409);
    assert_eq!(put(writer, &owner, &base, 9, 1, piece_body("power", 1)).status, 422);
    assert_eq!(put(writer, &owner, &base, 1, 0, piece_body("power", 0)).status, 422);
    assert_eq!(put(writer, &owner, &base, 10, 0, piece_body("power", 0)).status, 404);
    assert_eq!(put(writer, &owner, &base, 2, 3, piece_body("heart_rate", 3)).status, 404);
    assert_eq!(received(writer, &owner, &base), after_first_hour);

    // Interrupted again with one piece in the middle missing.
    for (index, (quantity, _)) in CHANNELS.iter().enumerate() {
        for piece in 1..3 {
            if (index, piece) != (3, 1) {
                assert_eq!(put(writer, &owner, &base, index + 2, piece, piece_body(quantity, piece)).status, 200);
            }
        }
    }
    let missing = commit(&owner, &base, "ride-missing");
    assert_eq!(missing.status, 422, "{}", missing.json);
    assert!(
        missing.json["error"]["message"].as_str().unwrap().contains("piece 1 of record 5 is missing"),
        "{}",
        missing.json
    );
    nothing_visible(hosts, &owner, &id, 0, 0);

    // The last piece arrives, and the commit is sent twice with one key.
    assert_eq!(put(writer, &owner, &base, 5, 1, piece_body("speed", 1)).status, 200);
    assert_eq!(received(writer, &owner, &base).len(), 24);
    let first = commit(&owner, &base, "ride");
    assert_eq!(first.status, 201, "{}", first.json);
    assert_eq!(first.json["records"].as_array().unwrap().len(), 10);
    let repeat = commit(&owner, &base, "ride");
    assert_eq!((repeat.status, &repeat.json), (201, &first.json));
    assert_eq!(commit(&owner, &base, "ride-other").status, 404);
    assert_eq!(call("GET", &base, &owner, None, None).status, 404);
    nothing_visible(hosts, &owner, &id, 1, 8);

    // ---- The 24-hour ride: one power recording in 24 pieces.
    let long = start(
        writer,
        &owner,
        &id,
        vec![
            workout(LONG_RIDE, LONG_START, "2026-06-04T00:00:00.000Z"),
            recording(LONG_POWER, LONG_RIDE, LONG_START, "power", "W", 24),
        ],
    );
    let empty = commit(&owner, &long, "long-empty");
    assert_eq!(empty.status, 422, "{}", empty.json);
    assert!(
        empty.json["error"]["message"].as_str().unwrap().contains("piece 0 of record 1 is missing"),
        "{}",
        empty.json
    );
    assert_eq!(put(writer, &owner, &long, 1, 24, piece_body("power", 24)).status, 404);
    // Sent out of order, interrupted twice, resuming from what the host lists.
    for piece in (0..24).rev().step_by(2) {
        assert_eq!(put(writer, &owner, &long, 1, piece, piece_body("power", piece)).status, 200);
    }
    assert_eq!(commit(&owner, &long, "long-half").status, 422);
    nothing_visible(hosts, &owner, &id, 1, 8);
    let have = received(writer, &owner, &long);
    for piece in 0..24 {
        if !have.contains(&(1, piece)) {
            assert_eq!(put(writer, &owner, &long, 1, piece, piece_body("power", piece)).status, 200);
        }
    }
    let long_commit = commit(&owner, &long, "long");
    assert_eq!(long_commit.status, 201, "{}", long_commit.json);
    assert_eq!(commit(&owner, &long, "long").json, long_commit.json);
    nothing_visible(hosts, &owner, &id, 2, 9);

    // ---- Every reading arrived once, as sent, on the other host copy too.
    let export = call("GET", &format!("{}/v1/athletes/{id}/export", reader.url), &owner, None, None);
    assert_eq!(export.status, 200);
    let (_, store) = open_on_another_device(&export.bytes);
    for (index, (quantity, _)) in CHANNELS.iter().enumerate() {
        let readings = store.recording_readings(&channel_id(index), None).unwrap();
        assert_eq!(readings.len(), 10_800, "{quantity}");
        let check = |second: u64| {
            let expected = value(quantity, second);
            match readings[second as usize].value {
                ReadingValue::Number(number) => assert_eq!(json!(number), expected, "{quantity} at {second}"),
                ReadingValue::Position(lat, lon) => assert_eq!(json!([lat, lon]), expected, "at {second}"),
            }
            assert_eq!(readings[second as usize].offset_ms, second * 1000);
        };
        check(0);
        check(3_599);
        check(3_600);
        check(10_799);
    }
    let long_readings = store.recording_readings(LONG_POWER, None).unwrap();
    assert_eq!(long_readings.len(), 86_400);
    assert!(long_readings.windows(2).all(|pair| pair[1].offset_ms == pair[0].offset_ms + 1000));
    match store.get_record(LONG_POWER).unwrap().unwrap().data {
        RecordData::DeviceRecording(data) => {
            assert_eq!(data.reading_count, 86_400);
            assert_eq!(data.end_at, "2026-06-03T23:59:59.000Z");
        }
        other => panic!("{other:?}"),
    }

    // ---- In remote mode, a change too large for one server value is not
    // logged, so the reader rebuilt its working copy instead of following it.
    if let Some(server) = server {
        let database = server.join(format!("{}.sqlite", id.replace('_', "-")));
        let connection = rusqlite::Connection::open(database).unwrap();
        let long_revision = long_commit.json["database_revision"].as_i64().unwrap();
        let logged: i64 = connection
            .query_row(
                "SELECT count(*) FROM internal_replication_log WHERE database_revision = ?1",
                [long_revision],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(logged, 0, "the 24-hour ride's change was logged");
        let largest: i64 = connection
            .query_row("SELECT coalesce(max(length(changeset)), 0) FROM internal_replication_log", [], |row| row.get(0))
            .unwrap();
        assert!(largest as usize <= athleticstandard::store::replica::MAX_LOGGED_CHANGESET_BYTES);
    }
}

fn create_athlete(host: &Host, owner: &str) -> String {
    let reply = call("POST", &format!("{}/v1/athletes", host.url), owner, Some(json!({})), None);
    assert_eq!(reply.status, 201, "{}", reply.json);
    reply.json["athlete_id"].as_str().unwrap().to_string()
}

#[test]
fn directory_mode_large_rides_arrive_in_pieces_exactly_once() {
    let jwks = key_server();
    let host = host(config(&temporary("ath-host-staged-"), Mode::Directory, &jwks));
    staged_rides(&[host], None);
}

#[test]
fn remote_mode_large_rides_arrive_in_pieces_exactly_once() {
    let jwks = key_server();
    let (bucket_url, _bucket) = bucket_server();
    let server: PathBuf = temporary("ath-host-staged-server-");
    let hosts: Vec<Host> = (0..2)
        .map(|_| {
            host(config(
                &temporary("ath-host-staged-remote-"),
                Mode::LocalServer { server: &server, bucket: &bucket_url },
                &jwks,
            ))
        })
        .collect();
    staged_rides(&hosts, Some(&server));
}
