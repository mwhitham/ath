//! Run a call on this computer, where the record is: for `ath mcp serve`, and for
//! a computer linked to a hosted connector (spec sections 12 and 15.2).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::cli::runtime::AskPerson;
use crate::json::{Map, Value};

use super::access;
use super::handler::{parse, Backend, Executed, ToolCall};
use super::run::{self, Call, Mode, Ran};
use super::settings::Access;

/// Run one call: check it against the access, run the command, and filter what
/// it returned. `hosted` is true for a call that came through a hosted
/// connector, which never names a file on this computer (D384).
pub fn execute(
    call: &ToolCall,
    record: &Path,
    env: &BTreeMap<String, String>,
    access: &Access,
    hosted: bool,
    person: Option<Arc<dyn AskPerson>>,
) -> Result<Executed, String> {
    let tool = call.spec()?;
    if !access::allows(access, tool) {
        return Err(access::not_allowed(&tool.name(), call.agent.as_deref(), hosted));
    }
    // A secret or a browser sign-in on this computer is never started from a
    // hosted chat (D384), even when the host sends one.
    if hosted && tool.person.is_some() {
        return Err(format!(
            "{} needs a secret or a sign-in on this computer, which a hosted connector never starts. Run `ath {}` on the computer instead.",
            tool.name(),
            tool.path.join(" ")
        ));
    }
    // The host turns the chat app's file addresses into files; an address never
    // reaches the computer.
    if call.inputs.contains_key(super::files::PHOTOS) {
        return Err(
            "photos reach this computer as files the host downloaded, but this host sent the chat app's addresses. Update ath-host".to_string(),
        );
    }
    if !hosted && !call.files.is_empty() {
        return Err("only a hosted connector passes files the athlete sent in a chat".to_string());
    }
    let received = super::files::receive(tool, &call.files)?;
    let attachments: Vec<PathBuf> = received.as_ref().map(|received| received.paths.clone()).unwrap_or_default();
    let mut inputs = call.inputs.clone();
    access::check_read(access, tool, &inputs)?;
    // A record the app may not see is run as one that does not exist: each
    // such ID is swapped for a new one, and swapped back in what the command
    // says. A hidden record then gets the command's own answer for a missing
    // one, word for word (spec section 13.1).
    let swapped = Swapped::new(&access::unseen(access, tool, &inputs, record)?);
    if swapped.is_empty() {
        access::before(access, tool, &mut inputs, record)?;
    }
    let run_inputs = swapped.inputs(&inputs);
    let services = || {
        let mut services = run::services();
        services.agent_version = call.agent_version.clone();
        services.person = person.clone();
        services
    };
    let run_in = |mode: Mode, inputs: &Map<String, Value>| {
        let borrowed = Call {
            tool,
            inputs,
            record,
            mode,
            hosted,
            confirmation: call.confirmation.clone(),
            confirmed_list: call.confirmed_list.clone(),
            agent: call.agent.clone(),
        };
        run::run_attaching(&borrowed, env, &[], services(), &attachments)
    };
    // With chosen data, `log` checks what it would add before it saves, and
    // `correct` checks the files it would attach, which are records of their own.
    let attaching = !attachments.is_empty() || inputs.contains_key("attachment");
    let checks_first = match tool.path {
        ["log"] => true,
        ["correct"] => attaching,
        _ => false,
    };
    let chosen = access.description().is_some();
    let checks_plan = checks_first && chosen && call.mode != Mode::Run;
    // A save of `log`, `grade`, or `apply` plans again from the record as it
    // is now. When this connector showed its preview, the new plan must be the
    // one shown (spec section 12.4, D409, D415).
    let key = remembers_preview(tool).then(|| preview_key(call, record));
    let compares = call.mode == Mode::Save && key.as_deref().and_then(previews::shown).is_some();
    if checks_plan || compares {
        let preview = run_in(Mode::Preview, &run_inputs)?;
        if preview.status == 0 {
            if let Some(planned) = parse(&preview.stdout) {
                if checks_plan {
                    access::check_planned(access, &planned)?;
                    access::check_planned_links(access, &planned, &open(record)?)?;
                    access::check_attached(access, &planned)?;
                }
                if compares {
                    check_shown_preview(call, record, &planned)?;
                }
            }
        }
    }
    let mut ran = run_in(call.mode, &run_inputs)?;
    // `ath repair --json` names no database ID, which the athlete types to
    // rebuild records from their revisions, so the preview gets it here.
    if call.mode == Mode::Preview && tool.typed == Some(super::catalog::Typed::RevisionAlign) && ran.status == 0 {
        ran.stdout = with_database_id(&ran.stdout, record);
    }
    swapped.restore(&mut ran);
    if let (Some(key), 0) = (&key, ran.status) {
        match call.mode {
            Mode::Preview => {
                if let Some(planned) = parse(&ran.stdout) {
                    previews::remember(key, plan_of(&planned));
                }
            }
            Mode::Save => previews::forget(key),
            Mode::Run => {}
        }
    }
    let value = match value_of(call.mode, &ran) {
        Some(value) if ran.status == 0 => Some(access::after(access, tool, &inputs, value, record)?),
        // With chosen data only a filtered result leaves this function. A
        // failed command can print the whole record first, such as `correct`
        // with the parts the app cannot read put back (D374).
        _ if chosen => None,
        other => other,
    };
    if chosen {
        ran.stdout.clear();
        ran.outcome = value.clone();
    }
    Ok(Executed { ran, value })
}

/// The saving tools whose save makes its plan again from the record and takes
/// no revision to check it against: `ath log`, `ath grade`, and `ath apply`
/// (spec section 12.4, D409, D415). A hosted connector keeps
/// the plan of these too, for each person, and checks a save on another home
/// of the record, or on its copy (D404). `apply` runs only on the computer.
pub fn remembers_preview(tool: &super::catalog::ToolSpec) -> bool {
    matches!(tool.path, ["log"] | ["grade"] | ["apply"])
}

/// Refuse a save of `log`, `grade`, or `apply` whose new plan differs from the
/// preview this process showed for the same call, apart from the new record IDs
/// and the time the plan takes from the clock (spec section 12.4). `planned` is the
/// plan as `--json` prints it. A call with no preview shown here has nothing
/// to match. A connector that saves with its own code, such as the host's copy,
/// calls this with its plan before it writes. This memory is shared by every
/// call in the process and keeps at most 100 previews, so a hosted connector
/// also checks a save against the previews it keeps for each person.
pub fn check_shown_preview(call: &ToolCall, record: &Path, planned: &Value) -> Result<(), String> {
    let Some(shown) = previews::shown(&preview_key(call, record)) else { return Ok(()) };
    if shown == plan_of(planned) {
        return Ok(());
    }
    Err(format!(
        "The record changed after the preview, so {} would now save something else. Call preview again and show the athlete the new result before saving.",
        call.tool
    ))
}

/// Forget the preview of a call once its save is done, as a save here does. A
/// connector that saves with its own code, such as the host's copy, calls this
/// after it writes, so a later save of the same call is not compared with a
/// plan the athlete already approved.
pub fn forget_shown_preview(call: &ToolCall, record: &Path) {
    previews::forget(&preview_key(call, record));
}

/// The call a preview stands for: the record, the tool, its inputs, the app,
/// and the files the chat sent, by their names and fingerprints. The names of
/// each object are sorted, so the same inputs in another order are the same
/// call: a chat app can send them in any order.
fn preview_key(call: &ToolCall, record: &Path) -> String {
    use sha2::{Digest, Sha256};
    let files: Vec<Value> = call
        .files
        .iter()
        .map(|file| {
            let digest: String =
                Sha256::digest(file.data.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect();
            Value::String(format!("{}:{digest}", file.name))
        })
        .collect();
    let key = serde_json::json!({
        "record": record.display().to_string(),
        "tool": call.tool,
        "inputs": call.inputs,
        "agent": call.agent,
        "files": files,
    });
    crate::json::to_sorted_string(&key)
}

/// A plan as the athlete reads it in a preview, without what changes each time
/// it is made: the new records' IDs, the entry time a plan takes from the
/// clock, and the record's path. A `log` plan lists its new records; a `grade`
/// plan names its new grade, the link it makes when there is none, and the
/// time it is made; an `apply` plan names the calculation result it would
/// save and the time it is made. Two plans are the same plan when this text is
/// the same.
pub fn plan_of(preview: &Value) -> String {
    let mut plan = preview.clone();
    if let Some(map) = plan.as_object_mut() {
        map.remove("file");
    }
    let mut made = Vec::new();
    for (index, record) in preview.get("records").and_then(Value::as_array).into_iter().flatten().enumerate() {
        if let Some(id) = record.get("record_id").and_then(Value::as_str) {
            made.push((id.to_string(), format!("<new record {index}>")));
        }
        if let Some(at) = record.get("created_at").and_then(Value::as_str) {
            made.push((at.to_string(), "<entry time>".to_string()));
        }
    }
    if let Some(grade) = preview.get("grade") {
        if let Some(id) = grade.get("record_id").and_then(Value::as_str) {
            made.push((id.to_string(), "<new grade>".to_string()));
        }
        if let Some(at) = grade.pointer("/data/authorship/authored_at").and_then(Value::as_str) {
            made.push((at.to_string(), "<entry time>".to_string()));
        }
    }
    if let Some(at) = preview.pointer("/would_save/data/authorship/authored_at").and_then(Value::as_str) {
        made.push((at.to_string(), "<entry time>".to_string()));
    }
    let link = preview.get("prediction_result_link");
    if link.and_then(|link| link.get("action")).and_then(Value::as_str) == Some("create") {
        if let Some(id) = link.and_then(|link| link.get("record_id")).and_then(Value::as_str) {
            made.push((id.to_string(), "<new link>".to_string()));
        }
    }
    for (from, to) in &made {
        replace_text(&mut plan, from, to);
    }
    crate::json::to_string(&plan)
}

/// The previews this process showed, for the saves that follow them. Each is
/// kept for an hour, and at most 100 are kept.
mod previews {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const KEPT: Duration = Duration::from_secs(60 * 60);
    const MOST: usize = 100;

    static SHOWN: Mutex<Vec<(String, String, Instant)>> = Mutex::new(Vec::new());

    fn kept<T>(work: impl FnOnce(&mut Vec<(String, String, Instant)>) -> T) -> T {
        let mut shown = SHOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        shown.retain(|(_, _, at)| at.elapsed() < KEPT);
        work(&mut shown)
    }

    /// The plan the last preview of this call showed.
    pub fn shown(key: &str) -> Option<String> {
        kept(|shown| shown.iter().find(|(seen, _, _)| seen == key).map(|(_, plan, _)| plan.clone()))
    }

    pub fn remember(key: &str, plan: String) {
        kept(|shown| {
            shown.retain(|(seen, _, _)| seen != key);
            if shown.len() >= MOST {
                shown.remove(0);
            }
            shown.push((key.to_string(), plan, Instant::now()));
        });
    }

    pub fn forget(key: &str) {
        kept(|shown| shown.retain(|(seen, _, _)| seen != key));
    }
}

/// The record IDs a call runs without, each with the new ID that stands in for
/// it. A new ID is a fresh UUIDv7, so no record holds it and no other text
/// matches it.
struct Swapped(Vec<(String, String)>);

impl Swapped {
    fn new(unseen: &[String]) -> Swapped {
        Swapped(unseen.iter().map(|id| (id.clone(), crate::ids::new_record_id())).collect())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The inputs with each swapped ID replaced in the text inputs that name it.
    fn inputs(&self, inputs: &Map<String, Value>) -> Map<String, Value> {
        let mut out = inputs.clone();
        for value in out.values_mut() {
            if let Value::String(text) = value {
                for (id, stand_in) in &self.0 {
                    *text = text.replace(id.as_str(), stand_in);
                }
            }
        }
        out
    }

    /// Put each original ID back in what the command printed and reported.
    fn restore(&self, ran: &mut Ran) {
        for (id, stand_in) in &self.0 {
            for text in [&mut ran.shown, &mut ran.stdout, &mut ran.stderr] {
                *text = text.replace(stand_in.as_str(), id);
            }
            if let Some(outcome) = &mut ran.outcome {
                replace_text(outcome, stand_in, id);
            }
        }
    }
}

fn replace_text(value: &mut Value, from: &str, to: &str) {
    match value {
        Value::String(text) => *text = text.replace(from, to),
        Value::Array(items) => items.iter_mut().for_each(|item| replace_text(item, from, to)),
        Value::Object(map) => map.values_mut().for_each(|item| replace_text(item, from, to)),
        _ => {}
    }
}

/// The JSON a command printed, with the record's database ID added when it
/// has none.
fn with_database_id(stdout: &str, record: &Path) -> String {
    let Some(Value::Object(mut map)) = parse(stdout) else { return stdout.to_string() };
    if map.contains_key("database_id") {
        return stdout.to_string();
    }
    let options = crate::store::OpenOptions { read_only: true, allow_outdated_schema: true };
    let Ok(store) = crate::store::Store::open(record, options) else { return stdout.to_string() };
    map.insert("database_id".into(), Value::String(store.metadata().database_id.clone()));
    crate::json::to_string(&Value::Object(map))
}

/// The record, read only, for the checks that read other records.
fn open(record: &Path) -> Result<crate::store::Store, String> {
    let options = crate::store::OpenOptions { read_only: true, allow_outdated_schema: false };
    crate::store::Store::open(record, options).map_err(|error| error.to_string())
}

/// The result a command printed or reported.
fn value_of(mode: Mode, ran: &Ran) -> Option<Value> {
    match (mode, &ran.outcome) {
        (Mode::Save, Some(outcome)) => Some(outcome.clone()),
        _ => parse(&ran.stdout),
    }
}

/// Calls run in this process, on one record.
pub struct Local {
    pub record: PathBuf,
    pub env: BTreeMap<String, String>,
    pub hosted: bool,
}

impl Backend for Local {
    fn record_shown(&self) -> Option<String> {
        Some(self.record.display().to_string())
    }

    async fn execute(&self, call: ToolCall, access: Access) -> Result<Executed, String> {
        let record = self.record.clone();
        let env = self.env.clone();
        let hosted = self.hosted;
        tokio::task::spawn_blocking(move || execute(&call, &record, &env, &access, hosted, None))
            .await
            .map_err(|error| error.to_string())?
    }

    async fn execute_person(
        &self,
        call: ToolCall,
        access: Access,
        person: Arc<dyn AskPerson>,
    ) -> Result<Executed, String> {
        let record = self.record.clone();
        let env = self.env.clone();
        let hosted = self.hosted;
        tokio::task::spawn_blocking(move || execute(&call, &record, &env, &access, hosted, Some(person)))
            .await
            .map_err(|error| error.to_string())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log_call(inputs: Value) -> ToolCall {
        ToolCall {
            tool: "log".into(),
            inputs: inputs.as_object().cloned().unwrap(),
            mode: Mode::Save,
            confirmation: None,
            confirmed_list: None,
            agent: Some("probe".into()),
            agent_version: None,
            files: Vec::new(),
        }
    }

    /// The same inputs in another order are the same call, and a save that is
    /// done forgets its preview.
    #[test]
    fn a_preview_is_found_by_its_inputs_in_any_order_until_it_is_forgotten() {
        let record = Path::new("/invented/folder/athlete.ath.sqlite");
        let shown = log_call(serde_json::json!({ "entry": "sore quads 3/5", "answer": { "a": "1", "b": "2" } }));
        let reordered = log_call(serde_json::json!({ "answer": { "b": "2", "a": "1" }, "entry": "sore quads 3/5" }));
        previews::remember(&preview_key(&shown, record), plan_of(&serde_json::json!({ "plan": "shown" })));
        let other = serde_json::json!({ "plan": "other" });
        assert!(check_shown_preview(&reordered, record, &other).is_err(), "the save is compared with its preview");
        assert!(check_shown_preview(&reordered, record, &serde_json::json!({ "plan": "shown" })).is_ok());
        forget_shown_preview(&reordered, record);
        assert!(check_shown_preview(&shown, record, &other).is_ok(), "a forgotten preview has nothing to match");
    }

    /// A grade plan is the same plan when only its new IDs and its time differ.
    #[test]
    fn a_grade_plan_without_its_new_ids_and_time() {
        let plan = |grade: &str, link: &str, at: &str| {
            serde_json::json!({
                "file": "/invented/athlete.ath.sqlite",
                "prediction": { "record_id": "p", "revision": 1 },
                "result": { "record_id": "r", "revision": 2 },
                "prediction_result_link": { "action": "create", "record_id": link, "data": { "linked_at": at } },
                "grade": { "record_id": grade, "data": {
                    "authorship": { "authored_at": at },
                    "prediction_result_link": { "record_id": link, "revision": 1 } } },
                "write_confirmed": false
            })
        };
        let first = plan("g1", "l1", "2026-12-30T10:00:00.000Z");
        let again = plan("g2", "l2", "2026-12-30T10:05:00.000Z");
        assert_eq!(plan_of(&first), plan_of(&again));
        let mut rescored = again.clone();
        rescored["result"]["revision"] = serde_json::json!(3);
        assert_ne!(plan_of(&first), plan_of(&rescored));
    }

    /// An `apply` plan is the same plan when only the time it is made
    /// differs. A calculation that read another revision is another plan.
    #[test]
    fn an_apply_plan_without_its_time() {
        let plan = |at: &str, revision: u64| {
            serde_json::json!({
                "result": { "calculation": "best-efforts", "result": { "max_gap_s": 5 } },
                "would_save": { "record_type": "calculation_result", "data": {
                    "authorship": { "authored_at": at, "evidence": [{ "record_id": "w", "revision": revision }] },
                    "results": [{ "name": "max_gap_s", "value": 5, "unit": "s" }] } },
                "write_confirmed": false
            })
        };
        let first = plan("2026-12-30T10:00:00.000Z", 1);
        assert_eq!(plan_of(&first), plan_of(&plan("2026-12-30T10:05:00.000Z", 1)));
        assert_ne!(plan_of(&first), plan_of(&plan("2026-12-30T10:05:00.000Z", 2)));
        assert!(remembers_preview(super::super::catalog::find("apply").unwrap()));
    }
}
