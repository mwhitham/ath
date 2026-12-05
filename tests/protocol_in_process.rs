//! Protocol operations run in this process on an open store (D327). The phone
//! binding calls these, so a phone edit gets the npm client's checks.

use athleticstandard::json::{self, Value};
use athleticstandard::protocol::{run_in_process, Failure};
use athleticstandard::store::{CreateOptions, Store};

fn request(text: &str) -> Value {
    json::parse(text).unwrap()
}

#[test]
fn a_write_and_a_read_share_one_open_store() {
    let folder = tempfile::tempdir().unwrap();
    let path = std::fs::canonicalize(folder.path()).unwrap().join("athlete.ath.sqlite");
    let mut store = Some(Store::create(&path, CreateOptions::default()).unwrap());
    let written = run_in_process(
        "records.write",
        request(
            r#"{"inputs":[{"record_type":"source","data":{"source_type":"wearable","data_writer":"Example Band","data_route":"provider_export"},"changed_by":{"author_type":"athlete"}}]}"#,
        ),
        &mut store,
    )
    .unwrap();
    assert_eq!(written.output["database_revision"], Value::from(1));
    assert!(store.is_some(), "the store stays open after the call");
    let listed = run_in_process("records.list", request("{}"), &mut store).unwrap();
    assert_eq!(listed.output, Value::Null);
    assert_eq!(listed.items.len(), 1);
    assert_eq!(listed.items[0]["record_type"], Value::from("source"));
    store.unwrap().close().unwrap();
}

#[test]
fn unknown_and_callback_operations_are_refused() {
    let mut store = None;
    assert!(matches!(run_in_process("records.nothing", Value::Null, &mut store), Err(Failure::Input(_))));
    let Err(Failure::Input(message)) = run_in_process("backtest.run", Value::Null, &mut store) else {
        panic!("an operation that calls back ran in process");
    };
    assert_eq!(message, "backtest.run calls back to its client and cannot run in this process");
}

#[test]
fn an_operation_that_needs_a_store_says_so() {
    let mut store = None;
    let Err(Failure::Error(error)) = run_in_process("records.list", request("{}"), &mut store) else {
        panic!("a database operation ran without a database");
    };
    assert_eq!(error.to_string(), "records.list needs a database target");
}
