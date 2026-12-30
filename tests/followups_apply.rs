//! A chat save of `apply` saves only the calculation its preview showed (spec
//! section 12.4). `ath apply --save --yes` runs the calculation again from the
//! record as it is at the save, so the connector compares that plan with the
//! preview it showed, as it does for `log` and `grade`. Every value is
//! invented.

mod mcp_support;

use std::process::Stdio;
use std::sync::OnceLock;

use mcp_support::*;
use rmcp::transport::TokioChildProcess;
use serde_json::json;

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap())
}

/// Start `ath mcp serve` on the computer's record, as an AI app starts it.
fn serve(computer: &Computer) -> Client {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_ath"));
    command
        .args(["mcp", "serve", "--app", APP, "--file"])
        .arg(&computer.record)
        .current_dir(computer.training())
        .env_clear()
        .envs(computer.env());
    let _inside = runtime().enter();
    let (transport, _) = TokioChildProcess::builder(command).stderr(Stdio::null()).spawn().unwrap();
    Client::connect(runtime().handle(), transport, Protocol::Initialize).expect("the connector greets the client")
}

fn saved_results(record: &LocalRecord) -> usize {
    record.records(Some("calculation_result")).len()
}

#[test]
fn a_chat_apply_saves_only_the_calculation_its_preview_showed() {
    let computer = Computer::new(true);
    let record = LocalRecord(computer.record.clone());
    let mut client = serve(&computer);
    let inputs = json!({ "calculation": "best-efforts", "record": WORKOUT });
    let before = saved_results(&record);

    // A save right after its preview saves what the preview showed.
    let preview = done("preview", &client.preview("apply", inputs.clone()));
    assert_eq!(preview["write_confirmed"], false, "{preview}");
    let saved = client.call("apply", inputs.clone());
    assert_eq!(done("apply", &saved)["write_confirmed"], true, "{saved}");
    assert_eq!(saved_results(&record), before + 1);

    // The athlete corrects the workout after the next preview, so the
    // calculation would now name another revision of it.
    let shown = done("preview", &client.preview("apply", inputs.clone()));
    let evidence = &shown["would_save"]["data"]["authorship"]["evidence"];
    assert!(evidence.to_string().contains(WORKOUT), "{shown}");
    let workout = record.record(WORKOUT).unwrap();
    let mut data = workout["data"].clone();
    data["activity_type"] = json!("hyrox");
    let revision = workout["current_revision"].as_u64().unwrap();
    done("correct", &client.call("correct", json!({ "record_id": WORKOUT, "revision": revision, "data": data })));

    let stale = client.call("apply", json!({ "record": WORKOUT, "calculation": "best-efforts" }));
    refused("apply", &stale, "The record changed after the preview, so apply would now save something else");
    assert_eq!(saved_results(&record), before + 1, "nothing was saved");

    // A new preview shows the new revision, and its save goes through.
    done("preview", &client.preview("apply", inputs.clone()));
    let saved = client.call("apply", inputs);
    assert!(text(&saved).starts_with("Done: ath apply "), "{saved}");
    assert_eq!(saved_results(&record), before + 2);
}
