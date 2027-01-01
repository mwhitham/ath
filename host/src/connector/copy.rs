//! The tools on a copy of the record kept on this host (spec section 15.3, D380).
//!
//! A read and a preview run the command itself, in this process, on the copy,
//! inside the host's read path, so the result has the shape `--json` prints. A
//! save runs the library operations the command calls, inside the host's write
//! path: the access epoch guards it, and a receipt in the record makes a
//! repeated call return the first result instead of saving twice. The record's
//! change log then carries the change to the athlete's computer on its next
//! `ath host sync`.
//!
//! `grade` builds its plan with the library and saves it the same way. A save
//! of `log` or `grade` plans again from the copy, so it saves only the plan its
//! preview showed (spec section 12.4).
//!
//! `erase` saves through the host's own erasure, as the host API's erasure
//! does, so it is noted in the directory first and a restore from an older
//! backup erases it again (D264, D427). It takes an app with full
//! access and the record ID the athlete typed in the form, for the list the
//! form showed.
//!
//! Commands that need the athlete's computer are refused: provider
//! connections, pulls, schedules, keys, skills, models, imports, exports,
//! and updates. A migration and a repair are refused on the copy too, and
//! each refusal says what is true for a copy and the route that works
//! (D424). A copy may have no record on any computer, because an app can
//! make one on the host.

use std::collections::BTreeMap;
use std::path::Path;

use athleticstandard::cli::parse::{self, Args, Outcome, Parsed};
use athleticstandard::follow_up::Answers;
use athleticstandard::json::{self, Map, Value};
use athleticstandard::log::{add_attachments, plan_log_entry, LogRecord, LogRequest};
use athleticstandard::mcp::access;
use athleticstandard::mcp::catalog::{self, ToolSpec};
use athleticstandard::mcp::handler::{Executed, ToolCall};
use athleticstandard::mcp::local;
use athleticstandard::mcp::run::{self, Call, Mode, Ran};
use athleticstandard::mcp::settings::Access;
use athleticstandard::model::{
    record_id, BecameKnownAtBasis, CurrentRecord, ErasureReasonCode, PathSegment, RecordActor, RecordData, RecordType,
    RETIRED_WORKOUT_FIELDS,
};
use athleticstandard::package::{apply_with_attachments, prepare_attachments, PreparedAttachment};
use athleticstandard::prediction::grade::{
    plan_prediction_grade, tool_actor, GradeRequest, GradeWritten, PlannedRecord, PredictionGradePlan,
};
use athleticstandard::store::hosting::WriteReceipt;
use athleticstandard::store::write::StaleStyle;
use athleticstandard::store::{Applied, Changes, Correction, Deletion, ExtensionsUpdate, NewRecord, Store};
use sha2::{Digest, Sha256};

use crate::api::{Erasure, ErasureStopped, Shared};
use crate::directory::{hex, Athlete};

/// The same save from the same app with the same inputs, within this many
/// seconds, is one request: a retry after a lost reply gets the first result.
const REPEAT_SECONDS: u64 = 600;

/// True when the tool runs on a copy on this host. The list is in the tool
/// catalog, so the tools reference and the host cannot disagree.
pub fn runs_on_copy(tool: &ToolSpec) -> bool {
    catalog::runs_on_host_copy(tool)
}

/// The refusal for a tool that does not run on a copy on this host.
pub fn refusal(tool: &ToolSpec) -> String {
    match tool.path {
        ["migrate"] => MIGRATE_ON_COPY.to_string(),
        ["repair"] => REPAIR_ON_COPY.to_string(),
        _ => needs_computer(tool),
    }
}

/// The refusal for an app that cannot show the form a change on the copy
/// needs. No terminal reaches a copy on the host, so it names the routes that
/// work instead of a command (D427). `None` for a tool whose
/// form this copy never asks for.
pub fn without_forms(tool: &ToolSpec) -> Option<String> {
    (tool.path == ["erase"]).then(|| ERASE_WITHOUT_FORMS.to_string())
}

/// The host opens a copy only at its own SQL step, older and newer ones are
/// refused, and `ath-host migrate` moves every copy when the operator
/// upgrades the host. `ath migrate` changes one file on a computer.
const MIGRATE_ON_COPY: &str = "migrate does not run on the copy of the record on this host. The host opens a copy only when its database is at the version this host uses, so this copy needs no update. When the person who runs this host upgrades it, they update every copy on it with `ath-host migrate`. A record on the athlete's computer is a separate file. The athlete updates it there with `ath migrate`, or links the computer with `ath mcp link` so chat reaches it while it is on.";

/// A repair rebuilds rows from each record's saved version and saves no new
/// version, so the change log has nothing for `ath host sync` to send, and
/// `ath-host` has no repair.
const REPAIR_ON_COPY: &str = "repair does not run on the copy of the record on this host, and the host has no repair of its own. Run `check` on this copy: if it finds a problem, ask the person who runs this host. A repair on the athlete's computer changes only the file there, because it saves no new version for `ath host sync` to send. The athlete repairs that file with `ath repair` on the computer, or links the computer with `ath mcp link` so chat reaches it while it is on.";

/// An erase on the copy needs the record ID typed in the form, and no
/// terminal reaches the copy. An app that can show forms, and that the
/// athlete approved with full access, erases here. A main app erases through
/// the host API, and an erasure on a computer kept in step travels in the
/// packages of `ath host sync`.
const ERASE_WITHOUT_FORMS: &str = "erase cannot be undone, so the athlete confirms it by typing the record ID in a form, and this app cannot show forms. Nothing was erased. This record is the copy on this host, which no terminal reaches, so there is no command to run instead. The athlete can erase it here from a chat app that can show forms and that the athlete approved with full access. Or the athlete can use a main app for this record on the host, which gets the whole record and erases through the host's API. Or the athlete runs `ath erase` on a computer whose record `ath host connect` keeps in step with this copy, then `ath host sync`, which erases it here too.";

/// Erasing is for the record's owner, so only an app with full access
/// erases (D343, D427).
const ERASE_NEEDS_FULL_ACCESS: &str =
    "erase is for the record's owner, so only an app with full access can use it. Nothing was erased.";

/// The model never confirms an erasure: only the ID the athlete typed in the
/// form does (D378).
const ERASE_NOT_TYPED: &str = "erase on the copy needs the record ID the athlete typed in the form, so nothing was erased. Call erase again so the athlete sees the form.";

const MOVING: &str = "This record is moving to another host, so it takes no changes now.";

/// The refusal for a tool that needs the athlete's computer.
fn needs_computer(tool: &ToolSpec) -> String {
    format!(
        "{} needs the athlete's computer, and this chat reaches the copy of the record on this host. The athlete can run `ath {}` on the computer, or link the computer with `ath mcp link` so chat reaches it while it is on.",
        tool.name(),
        if tool.path.is_empty() { "--update".to_string() } else { tool.path.join(" ") }
    )
}

/// The copy of one record on this host, for one person and one chat app.
pub struct HostCopy {
    pub state: Shared,
    pub athlete: Athlete,
    pub principal_id: String,
    pub client_id: String,
    /// The record's database ID, which the approval names.
    pub database_id: String,
}

/// What the copy answers: the result, and a sentence for the summary when a
/// save repeats an earlier one.
pub type CopyAnswer = (Executed, Option<String>);

impl HostCopy {
    /// Run one call on the copy. `remembered` is the plan the host remembers
    /// for a `log` or `grade` save: the preview ran here, or on the athlete's
    /// computer.
    pub async fn execute(
        &self,
        call: ToolCall,
        access: Access,
        remembered: Option<super::ShownPlan>,
    ) -> Result<CopyAnswer, String> {
        let tool = call.spec()?;
        if !runs_on_copy(tool) {
            return Err(refusal(tool));
        }
        match call.mode {
            Mode::Save if tool.path == ["erase"] => self.erase(call, access).await,
            Mode::Save => self.save(call, access, remembered).await,
            Mode::Run | Mode::Preview => self.read(call, access).await.map(|executed| (executed, None)),
        }
    }

    /// The first result of an `erase` this app made on the copy with the same
    /// inputs, when this call repeats it, such as a retry after a lost reply
    /// (D389). `None` for any other call.
    pub async fn repeated(&self, call: &ToolCall) -> Result<Option<CopyAnswer>, String> {
        if call.tool != "erase" || call.mode != Mode::Save {
            return Ok(None);
        }
        let (_, shown) = erase_arguments(call)?;
        self.erased_before(&self.erase_receipts(call), &shown).await
    }

    /// `ath erase` on the copy, through the host's own erasure, which the
    /// host API's erasure uses too (D264, D427). It takes an app with
    /// full access, the record ID the athlete typed in the form, and the code
    /// of the list that form named (D378, D403). The erasure notes each
    /// record it erases in the directory first, and erases only that list. A
    /// repeat of the same call gets the first result, from a receipt the
    /// directory keeps, because the library's erasure keeps none in the
    /// record.
    async fn erase(&self, call: ToolCall, access: Access) -> Result<CopyAnswer, String> {
        let state = &self.state;
        let id = &self.athlete.resource_id;
        if self.athlete.state != "active" {
            return Err(MOVING.to_string());
        }
        if access != Access::Full {
            return Err(ERASE_NEEDS_FULL_ACCESS.to_string());
        }
        // Only the handler's form fills these, never the app's inputs (D378).
        let (Some(typed), Some(confirmed_list)) = (call.confirmation.clone(), call.confirmed_list.clone()) else {
            return Err(ERASE_NOT_TYPED.to_string());
        };
        let (args, shown) = erase_arguments(&call)?;
        let record_id = args.argument("record-id").ok_or("record_id is required")?.to_string();
        if typed != record_id {
            return Err("The ID the athlete typed did not match the record ID, so nothing was erased.".to_string());
        }
        let expected_revision = expected(&args)?;
        let reason_text = args.value("reason").unwrap_or("athlete_request");
        let reason = ErasureReasonCode::parse(reason_text).ok_or_else(|| {
            format!("unknown erasure reason '{reason_text}'. Use {}", ErasureReasonCode::NAMES.join(", "))
        })?;
        let receipts = self.erase_receipts(&call);
        if let Some(first) = self.erased_before(&receipts, &shown).await? {
            return Ok(first);
        }
        // The epoch is read before the approval is checked again, as for the
        // other saves (D262).
        let epoch = state.storage.access_epoch(id).await.map_err(|error| error.message)?;
        if !super::still_approved(state, &self.principal_id, &self.client_id, &self.database_id, &access).await? {
            return Err(super::APPROVAL_CHANGED.to_string());
        }
        let erasure = Erasure { record_id, expected_revision, reason, confirmed_list: Some(confirmed_list) };
        match crate::api::erase_listed(state, id, epoch, erasure).await {
            // The records are gone, so the answer says so, and the receipt is
            // kept, even when a file is still to be removed
            // (D428).
            Ok(erased) => {
                let value = object(vec![
                    ("erased_record_ids", json::to_value(&erased.result.erased_record_ids)),
                    ("erased_attachment_count", Value::from(erased.result.erased_attachment_count)),
                    ("database_revision", Value::from(erased.result.database_revision)),
                ]);
                self.keep_receipt(&receipts.now, &value).await;
                Ok((done(shown, value), files_left(erased.files_left)))
            }
            // The library's words can name the copy's file, which is the
            // host's own path, so it is taken out.
            Err(ErasureStopped::Library(error)) => {
                let path = state.storage.record_file(id);
                Ok((scrubbed(stopped(shown, &error.to_string()), &path), None))
            }
            Err(ErasureStopped::Host(error)) if error.code == "host_moving" => Err(MOVING.to_string()),
            Err(ErasureStopped::Host(error)) => Err(error.message),
        }
    }

    /// The receipts of an erase on this copy. The directory keeps them, not
    /// the record, so they hold the copy's ID: the same inputs on another
    /// copy, which may hold the same record IDs, are another erasure.
    fn erase_receipts(&self, call: &ToolCall) -> Receipts {
        let copy = Some(self.athlete.resource_id.as_str());
        receipts(&self.state.receipt_key, &self.principal_id, &self.client_id, call, copy)
    }

    /// Keep the result of an erase, so a repeat finds it. It holds the record
    /// IDs the erasure names, which its notes hold too, and no value. A
    /// deletion of the copy removes it with the copy's other rows, because it
    /// names the copy.
    async fn keep_receipt(&self, receipt: &WriteReceipt, value: &Value) {
        let kept = object(vec![
            ("athlete_id", Value::String(self.athlete.resource_id.clone())),
            ("first_saved_at", Value::String(athleticstandard::model::time::now_utc())),
            ("result", value.clone()),
        ]);
        let stored = self
            .state
            .directory
            .store_request(
                &receipt.principal_id,
                &receipt.client_id,
                &receipt.request_id,
                &receipt.operation,
                &receipt.request_digest,
                &json::to_string(&kept),
            )
            .await;
        if let Err(error) = stored {
            // The record is erased, so a repeat finds nothing left to erase.
            crate::error::log("keeping an erase's receipt", error);
        }
    }

    /// The first result of the same erase on this copy, marked as a repeat,
    /// when the directory keeps one for this window of time or the one before.
    /// A kept result that names another copy is never used.
    async fn erased_before(&self, receipts: &Receipts, shown: &str) -> Result<Option<CopyAnswer>, String> {
        for receipt in [&receipts.now, &receipts.before] {
            let found = self
                .state
                .directory
                .find_request(&receipt.principal_id, &receipt.client_id, &receipt.request_id)
                .await
                .map_err(|error| error.to_string())?;
            let Some((operation, digest, kept)) = found else { continue };
            if operation != receipt.operation || digest != receipt.request_digest {
                continue;
            }
            let kept = json::parse(&kept).map_err(|error| error.message)?;
            if kept["athlete_id"].as_str() != Some(self.athlete.resource_id.as_str()) {
                continue;
            }
            let (Some(mut value), Some(at)) = (kept.get("result").cloned(), kept["first_saved_at"].as_str()) else {
                continue;
            };
            if let Some(fields) = value.as_object_mut() {
                let mut repeat = Map::new();
                repeat.insert("first_saved_at".into(), Value::String(at.to_string()));
                repeat.insert("changed_since".into(), Value::Array(Vec::new()));
                fields.insert("repeat".into(), Value::Object(repeat));
            }
            let note = format!(
                "This erase repeats one made at {at} with the same inputs, so nothing more was erased. The records it erased are gone for good."
            );
            return Ok(Some((done(shown.to_string(), value), Some(note))));
        }
        Ok(None)
    }

    async fn read(&self, call: ToolCall, access: Access) -> Result<Executed, String> {
        let ran = self
            .state
            .storage
            .read(&self.athlete.resource_id, move |store| {
                let path = store.path().to_path_buf();
                Ok(local::execute(&call, &path, &BTreeMap::new(), &access, true, None)
                    .map(|executed| scrubbed(executed, &path)))
            })
            .await
            .map_err(|error| error.message)?;
        ran
    }

    async fn save(
        &self,
        call: ToolCall,
        access: Access,
        remembered: Option<super::ShownPlan>,
    ) -> Result<CopyAnswer, String> {
        let state = &self.state;
        let id = &self.athlete.resource_id;
        if self.athlete.state != "active" {
            return Err(MOVING.to_string());
        }
        // The epoch is read before the approval is checked again. Withdrawing
        // the approval raises it, so a save that waited fails (D262).
        let epoch = state.storage.access_epoch(id).await.map_err(|error| error.message)?;
        if !super::still_approved(state, &self.principal_id, &self.client_id, &self.database_id, &access).await? {
            return Err(super::APPROVAL_CHANGED.to_string());
        }
        // A move freezes the record and then raises the epoch. The state this
        // copy was found in is read again after the epoch, so a save that
        // read the epoch before the freeze fails on it, and one that read it
        // after sees the freeze (D428).
        if !still_active(state, id).await? {
            return Err(MOVING.to_string());
        }
        let receipts = receipts(&state.receipt_key, &self.principal_id, &self.client_id, &call, None);
        state
            .storage
            .write(id, Some(epoch), move |store, epoch| {
                Ok(save_on(store, epoch, &call, &access, &receipts, remembered.as_ref()))
            })
            .await
            .map_err(|error| error.message)
    }
}

/// True while the record is active, as the directory has it now.
async fn still_active(state: &Shared, id: &str) -> Result<bool, String> {
    let athlete = state.directory.athlete(id).await.map_err(|error| error.to_string())?;
    Ok(athlete.is_some_and(|athlete| athlete.state == "active"))
}

/// The sentence for the summary when an erasure's records are gone and some
/// of its files are not removed yet. The library's own sentence names the next
/// `ath` command, which never runs on a copy on the host.
fn files_left(count: usize) -> Option<String> {
    (count > 0).then(|| {
        let files = if count == 1 { "1 file".to_string() } else { format!("{count} files") };
        format!("The records are erased for good, but {files} could not be removed from the host yet. The host tries again when it next starts.")
    })
}

/// A result without the host's own path to the copy: the `file` a preview
/// names, and the path in any message. The path of an attached file, as the
/// preview of `erase` names it, starts at the record's folder.
fn scrubbed(mut executed: Executed, path: &Path) -> Executed {
    let shown = path.display().to_string();
    let folder = path.parent().map(|folder| format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR));
    for text in [&mut executed.ran.stdout, &mut executed.ran.stderr, &mut executed.ran.shown] {
        *text = text.replace(&shown, "the record");
        if let Some(folder) = &folder {
            *text = text.replace(folder.as_str(), "");
        }
    }
    for value in [&mut executed.value, &mut executed.ran.outcome].into_iter().flatten() {
        if let Some(object) = value.as_object_mut() {
            object.remove("file");
            let files = object.get_mut("attachments").and_then(Value::as_array_mut).into_iter().flatten();
            for file in files {
                if let (Some(folder), Some(Value::String(file_path))) = (&folder, file.get_mut("path")) {
                    if let Some(within) = file_path.strip_prefix(folder.as_str()) {
                        *file_path = within.to_string();
                    }
                }
            }
        }
    }
    executed
}

/// The receipts a save may have: one for this window of time and one for the
/// window before, so a retry just after a window ends still finds the first.
struct Receipts {
    now: WriteReceipt,
    before: WriteReceipt,
}

/// `copy` names the copy for a receipt the directory keeps. A receipt kept in
/// the record needs none, because it is found only in that record.
fn receipts(key: &str, principal_id: &str, client_id: &str, call: &ToolCall, copy: Option<&str>) -> Receipts {
    let mut request = Map::new();
    request.insert("tool".into(), Value::String(call.tool.clone()));
    if let Some(copy) = copy {
        request.insert("copy".into(), Value::String(copy.to_string()));
    }
    request.insert("inputs".into(), Value::Object(call.inputs.clone()));
    // Other photos with the same words are another save.
    let files: Vec<Value> = call
        .files
        .iter()
        .map(|file| Value::String(format!("{}:{}", file.name, hex(&Sha256::digest(file.data.as_bytes())))))
        .collect();
    request.insert("files".into(), Value::Array(files));
    let body = crate::api::canonical_body(json::to_string(&Value::Object(request)).as_bytes());
    let operation = format!("mcp {}", call.tool);
    let mut digest = Sha256::new();
    digest.update(key.as_bytes());
    digest.update([0]);
    digest.update(operation.as_bytes());
    digest.update([0]);
    digest.update(&body);
    let digest = hex(&digest.finalize());
    let window = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() / REPEAT_SECONDS)
        .unwrap_or_default();
    let receipt = |window: u64| WriteReceipt {
        principal_id: principal_id.to_string(),
        client_id: client_id.to_string(),
        request_id: format!("mcp-{window}-{}", &digest[..32]),
        operation: operation.clone(),
        request_digest: digest.clone(),
    };
    Receipts { now: receipt(window), before: receipt(window.saturating_sub(1)) }
}

/// What a save reports, filtered as the app may see it.
fn done(shown: String, value: Value) -> Executed {
    Executed {
        ran: Ran { shown, status: 0, stdout: String::new(), stderr: String::new(), outcome: Some(value.clone()) },
        value: Some(value),
    }
}

/// A save the command refused, with its own message.
fn stopped(shown: String, message: &str) -> Executed {
    Executed {
        ran: Ran { shown, status: 1, stdout: String::new(), stderr: format!("ath: {message}\n"), outcome: None },
        value: None,
    }
}

fn save_on(
    store: &mut Store,
    epoch: Option<u64>,
    call: &ToolCall,
    access: &Access,
    receipts: &Receipts,
    remembered: Option<&super::ShownPlan>,
) -> CopyAnswer {
    let path = store.path().to_path_buf();
    let mut shown = format!("ath {}", call.tool.replace('_', " "));
    let request = Request { call, access, receipts, remembered };
    match saved(store, epoch, &request, &path, &mut shown) {
        Ok((value, note)) => {
            // The save is done, so its preview is too.
            if call.spec().is_ok_and(local::remembers_preview) {
                local::forget_shown_preview(call, &path);
            }
            (scrubbed(done(shown, value), &path), note)
        }
        Err(message) => (scrubbed(stopped(shown, &message), &path), None),
    }
}

/// The command's words, read by the command line's own parser.
fn arguments(
    call: &ToolCall,
    tool: &'static ToolSpec,
    inputs: &Map<String, Value>,
    path: &Path,
) -> Result<(Args, String), String> {
    let borrowed = Call {
        tool,
        inputs,
        record: path,
        mode: Mode::Save,
        hosted: true,
        confirmation: None,
        confirmed_list: None,
        agent: call.agent.clone(),
    };
    parsed(call, &borrowed)
}

/// The words of `ath erase` for a call, with the ID the athlete typed and the
/// code of the list, as a computer runs it, read by the command line's own
/// parser. The record's path is a placeholder: the host's erasure opens the
/// copy itself, and the shown line leaves the path out.
fn erase_arguments(call: &ToolCall) -> Result<(Args, String), String> {
    let borrowed = Call {
        tool: call.spec()?,
        inputs: &call.inputs,
        record: Path::new("athlete.ath.sqlite"),
        mode: Mode::Save,
        hosted: true,
        confirmation: call.confirmation.clone(),
        confirmed_list: call.confirmed_list.clone(),
        agent: call.agent.clone(),
    };
    parsed(call, &borrowed)
}

fn parsed(call: &ToolCall, borrowed: &Call<'_>) -> Result<(Args, String), String> {
    let words = run::words(borrowed)?;
    let shown = run::shown(&words);
    match parse::parse(&words) {
        Parsed::Run(args) => Ok((args, shown)),
        Parsed::Done(Outcome::CommanderError(text) | Outcome::ValueRefused(text)) => Err(text),
        Parsed::Done(_) => Err(format!("the inputs of {} were not accepted", call.tool)),
    }
}

/// One save on the copy: the call, the access it runs with, its receipts, and
/// the plan the host remembers its preview showed.
struct Request<'a> {
    call: &'a ToolCall,
    access: &'a Access,
    receipts: &'a Receipts,
    remembered: Option<&'a super::ShownPlan>,
}

fn saved(
    store: &mut Store,
    epoch: Option<u64>,
    request: &Request<'_>,
    path: &Path,
    shown: &mut String,
) -> Result<(Value, Option<String>), String> {
    let Request { call, access, receipts, remembered } = *request;
    let tool = call.spec()?;
    let (sent, words) = arguments(call, tool, &call.inputs, path)?;
    *shown = words;
    let failed = |error: athleticstandard::Error| error.to_string();
    if let Some(expected) = epoch {
        if store.current_access_epoch().map_err(failed)? != expected {
            return Err("Access to this record changed while the request was waiting; try again".to_string());
        }
    }
    // A repeat gets the first result, even when the record it changed is gone.
    for receipt in [&receipts.now, &receipts.before] {
        if let Some(found) =
            store.find_receipt(&receipt.principal_id, &receipt.client_id, &receipt.request_id).map_err(failed)?
        {
            if found.request_digest == receipt.request_digest {
                let hidden = hidden_now(store, access, &found.result);
                let value = repeated(store, tool, &sent, &found.result, &hidden)
                    .and_then(|value| shown_to(access, tool, &call.inputs, value, path))?;
                return Ok(marked_repeat(store, tool, &found.result, value));
            }
        }
    }
    // Chosen data: a change keeps the parts the app cannot read, and stays in
    // the shared categories (D374).
    let mut inputs = call.inputs.clone();
    access::before(access, tool, &mut inputs, path)?;
    let (args, _) = arguments(call, tool, &inputs, path)?;
    if tool.path == ["grade"] {
        let plan = grade_plan(store, &args)?;
        // The grade must be the one the athlete saw in its preview, as a `log`
        // entry must (D409).
        shown_plan(call, path, remembered, access, &json::to_value(&plan.preview("")))?;
        let mut changes = grade_changes(&plan);
        changes.receipt = Some(receipts.now.clone());
        changes.expected_access_epoch = epoch;
        let applied = store.apply(changes).map_err(failed)?;
        return Ok((shown_to(access, tool, &inputs, graded_value(&plan, &applied)?, path)?, None));
    }
    let actor = || match args.value("agent") {
        None => RecordActor::Athlete,
        Some(agent) => RecordActor::Agent { agent: agent.to_string(), agent_version: call.agent_version.clone() },
    };
    // Files a chat sent, checked and written under their own names.
    let received = athleticstandard::mcp::files::receive(tool, &call.files)?;
    let files: Vec<std::path::PathBuf> = received.as_ref().map(|received| received.paths.clone()).unwrap_or_default();
    let mut prepared = Vec::new();
    let (mut changes, outcome): (Changes, fn(&Applied, &Args) -> Value) = match tool.path {
        ["log"] => {
            let changes = log_changes(store, &args, actor(), access, &files, &mut prepared, (call, path, remembered))?;
            (changes, applied_value)
        }
        ["correct"] => {
            let mut changes = correct_changes(store, &args, actor(), &files, &mut prepared)?;
            // The attachment records go in the same change, and with chosen
            // data the app must be able to add attachments (D374).
            let attached: Vec<Value> =
                prepared.iter().map(|file| object(vec![("data", json::to_value(&file.data))])).collect();
            access::check_attached(access, &object(vec![("attachments", Value::Array(attached))]))?;
            changes.creates.extend(prepared.iter().map(PreparedAttachment::new_record));
            (changes, applied_value)
        }
        ["delete"] => (delete_changes(store, &args, actor())?, deleted_value),
        ["link"] => (link_changes(store, &args, actor())?, applied_value),
        _ => return Err(format!("{} saves nothing on a copy on this host", tool.name())),
    };
    changes.receipt = Some(receipts.now.clone());
    changes.expected_access_epoch = epoch;
    let applied = apply_with_attachments(store, &prepared, changes).map_err(failed)?;
    drop(received);
    Ok((shown_to(access, tool, &inputs, outcome(&applied, &args), path)?, None))
}

/// A repeated save's result, marked as a repeat: when the first save was, and
/// a sentence for the summary that says nothing new was saved and how to save
/// it again. The result shows each record as that save wrote it, so a record
/// that changed since is named under `repeat.changed_since` with its current
/// revision, and the sentence says so. Only a record the result shows the app
/// is named: `value` already leaves out each record the app may not see now,
/// and is filtered as the app may see it. A record erased since is left out of
/// the result, and the sentence says so without its ID.
fn marked_repeat(
    store: &Store,
    tool: &ToolSpec,
    stored: &serde_json::Value,
    mut value: Value,
) -> (Value, Option<String>) {
    let mut first_saved_at = None;
    let mut gone = false;
    let mut changed = Vec::new();
    let mut erased = false;
    let shown = shown_ids(&value);
    for (id, revision) in written(stored) {
        if first_saved_at.is_none() {
            first_saved_at = store.revision(id, revision).ok().flatten().map(|revision| revision.became_known_at);
        }
        match store.get_record(id).ok().flatten() {
            None => erased = true,
            Some(record) => {
                gone |= record.is_deleted;
                if record.current_revision > revision && shown.iter().any(|shown| shown == id) {
                    changed.push((id, revision, record.current_revision));
                }
            }
        }
    }
    let when =
        first_saved_at.as_deref().map_or_else(|| "an earlier save".to_string(), |at| format!("one made at {at}"));
    let mut note = format!("This save repeats {when} with the same inputs, so nothing new was saved.");
    if gone && tool.path != ["delete"] {
        note.push_str(" The record that save made has since been deleted.");
    }
    for (id, revision, now) in &changed {
        note.push_str(&format!(
            " Record {id} has changed since that save: the result shows it as that save wrote it, at revision {revision}, and it is now at revision {now}."
        ));
    }
    if erased {
        note.push_str(" A record that save made has since been erased, so the result leaves it out.");
    }
    note.push_str(match tool.path {
        ["log"] => " To save it again as a new entry, call log again with `at` set to when it happened, an exact UTC time with milliseconds.",
        ["correct"] | ["link"] | ["delete"] => {
            " To change the record again, call it with the record's current revision."
        }
        _ => " To save it again, change one of its inputs, or call it again after 20 minutes.",
    });
    if let Some(fields) = value.as_object_mut() {
        let mut repeat = Map::new();
        repeat.insert("first_saved_at".into(), first_saved_at.map_or(Value::Null, Value::String));
        let changed_since = changed
            .iter()
            .map(|(id, _, now)| {
                object(vec![("record_id", Value::String(id.to_string())), ("current_revision", Value::from(*now))])
            })
            .collect();
        repeat.insert("changed_since".into(), Value::Array(changed_since));
        fields.insert("repeat".into(), Value::Object(repeat));
    }
    (value, Some(note))
}

/// The IDs of the records a save's result shows: each in `records`, or the
/// `link` and the `grade` of `ath grade`.
fn shown_ids(value: &Value) -> Vec<String> {
    let records = value["records"].as_array().into_iter().flatten();
    let graded = [&value["link"], &value["grade"]];
    records.chain(graded).filter_map(|record| record["record_id"].as_str().map(ToString::to_string)).collect()
}

/// Each record the first save wrote, with the revision it wrote, as its
/// receipt keeps them.
fn written(stored: &serde_json::Value) -> impl Iterator<Item = (&str, u64)> {
    stored["records"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|written| Some((written["record_id"].as_str()?, written["revision"].as_u64()?)))
}

/// A record as one save wrote it: that revision's data, in the shape of a
/// current record. A deletion is not a revision, so the record says whether
/// it is deleted now, as a read of it does. `None` when the record has been
/// erased since.
fn as_written(store: &Store, id: &str, revision: u64) -> Result<Option<CurrentRecord>, String> {
    let failed = |error: athleticstandard::Error| error.to_string();
    let Some(current) = store.get_record(id).map_err(failed)? else { return Ok(None) };
    let Some(written) = store.revision(id, revision).map_err(failed)? else { return Ok(None) };
    Ok(Some(CurrentRecord {
        record_id: current.record_id,
        created_at: current.created_at,
        current_revision: written.revision,
        is_deleted: current.is_deleted,
        extensions: written.extensions,
        data: written.data,
    }))
}

/// With chosen data, the records the first save wrote that the app may not
/// see as they are now: deleted since, erased, or moved by a later change into
/// a category the app does not share. A record's category can follow its data,
/// so the version the save wrote can pass the filter while the current one
/// does not. A repeat leaves these records out and names them nowhere, as a
/// read of them would (spec section 13.1). Empty for full access and read only.
fn hidden_now(store: &Store, access: &Access, stored: &serde_json::Value) -> Vec<String> {
    let Some(description) = access.description() else { return Vec::new() };
    let lookup = crate::api::StoreLookup(store);
    let now = athleticstandard::model::time::now_utc();
    let filter = athleticstandard::access::Filter::new(&description, &now, &lookup);
    written(stored).filter(|(id, _)| !filter.sees(id)).map(|(id, _)| id.to_string()).collect()
}

/// The result as the app may see it.
fn shown_to(
    access: &Access,
    tool: &ToolSpec,
    inputs: &Map<String, Value>,
    value: Value,
    path: &Path,
) -> Result<Value, String> {
    access::after(access, tool, inputs, value, path)
}

/// What a repeated save returns: the first save's result, read again as that
/// save wrote it, so its records match its database revision. A record in
/// `hidden` is left out.
fn repeated(
    store: &Store,
    tool: &ToolSpec,
    args: &Args,
    stored: &serde_json::Value,
    hidden: &[String],
) -> Result<Value, String> {
    let revision = stored["database_revision"].as_u64().unwrap_or_default();
    if tool.path == ["grade"] {
        return repeated_grade(store, stored, revision, hidden);
    }
    if tool.path == ["delete"] {
        return Ok(object(vec![
            ("deleted_record_id", Value::String(args.argument("record-id").unwrap_or_default().to_string())),
            ("database_revision", Value::from(revision)),
            ("retained_history", Value::Bool(true)),
        ]));
    }
    let mut records = Vec::new();
    for (id, written_revision) in written(stored) {
        if hidden.iter().any(|hidden| hidden == id) {
            continue;
        }
        if let Some(record) = as_written(store, id, written_revision)? {
            records.push(record.to_value());
        }
    }
    Ok(object(vec![("database_revision", Value::from(revision)), ("records", Value::Array(records))]))
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in fields {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

/// What `ath log`, `ath correct`, and `ath link` report they saved (D377).
fn applied_value(applied: &Applied, _: &Args) -> Value {
    object(vec![
        ("database_revision", Value::from(applied.database_revision)),
        ("records", Value::Array(applied.records.iter().map(|record| record.to_value()).collect())),
    ])
}

/// What `ath delete` reports.
fn deleted_value(applied: &Applied, args: &Args) -> Value {
    object(vec![
        ("deleted_record_id", Value::String(args.argument("record-id").unwrap_or_default().to_string())),
        ("database_revision", Value::from(applied.database_revision)),
        ("retained_history", Value::Bool(true)),
    ])
}

/// `--answer <id>=<value>` pairs, as `ath log` reads them.
fn pairs(values: &[String], flag: &str) -> Result<Vec<(String, String)>, String> {
    values
        .iter()
        .map(|pair| match pair.split_once('=') {
            Some((id, value)) if !id.trim().is_empty() => Ok((id.trim().to_string(), value.trim().to_string())),
            _ => Err(format!("{flag} takes <question>=<answer>, such as one_full_rep=yes")),
        })
        .collect()
}

/// `ath log`: plan the entry from the copy, as the command does.
fn log_changes(
    store: &Store,
    args: &Args,
    actor: RecordActor,
    access: &Access,
    files: &[std::path::PathBuf],
    prepared: &mut Vec<PreparedAttachment>,
    shown: (&ToolCall, &Path, Option<&super::ShownPlan>),
) -> Result<Changes, String> {
    let words = args.arguments("entry");
    if words.is_empty() {
        return Err("log needs the text of the entry".to_string());
    }
    let request = LogRequest {
        text: words.join(" "),
        actor,
        created_at: args.value("at").map(ToString::to_string),
        benchmark: args.value("benchmark").map(ToString::to_string),
        answers: Answers {
            answers: pairs(&args.values("answer"), "--answer")?,
            assumed: pairs(&args.values("assume"), "--assume")?,
        },
    };
    let failed = |error: athleticstandard::Error| error.to_string();
    let plan = plan_log_entry(store, &request, &mut athleticstandard::ids::new_record_id).map_err(failed)?;
    // The photos sent in the chat, linked to the entry, as `ath log
    // --attachment` links them.
    let created_at =
        plan.inputs.first().map_or_else(athleticstandard::model::time::now_utc, |input| input.created_at.clone());
    *prepared = prepare_attachments(store, files, &request.actor, &created_at).map_err(failed)?;
    let records = prepared
        .iter()
        .map(|file| {
            LogRecord::attachment(
                file.record_id.clone(),
                file.created_at.clone(),
                file.changed_by.clone(),
                file.data.clone(),
            )
        })
        .collect();
    let plan = add_attachments(plan, records).map_err(failed)?;
    let planned = json::to_value(&plan.preview(""));
    if access.description().is_some() {
        access::check_planned(access, &planned)?;
        access::check_planned_links(access, &planned, store)?;
    }
    let (call, path, remembered) = shown;
    shown_plan(call, path, remembered, access, &planned)?;
    Ok(plan.changes())
}

/// Refuse a save whose plan differs from the plan its preview showed on this
/// copy (spec section 12.4), or on the athlete's computer when the preview ran
/// there. The host remembers each person's previews apart, while this
/// process's memory holds every person's, so both are checked. The host's plan
/// is the one the app was shown, so `planned` is compared as the app may see
/// it (D404).
fn shown_plan(
    call: &ToolCall,
    path: &Path,
    remembered: Option<&super::ShownPlan>,
    access: &Access,
    planned: &Value,
) -> Result<(), String> {
    athleticstandard::mcp::local::check_shown_preview(call, path, planned)?;
    if let Some(remembered) = remembered {
        let tool = call.spec()?;
        if !remembered.matches(&access::after(access, tool, &call.inputs, planned.clone(), path)?) {
            return Err(remembered.refusal(&call.tool));
        }
    }
    Ok(())
}

/// A current record, read as the commands read one: the ID must be a record
/// ID, and a deleted record is not current.
fn current(store: &Store, id: &str) -> Result<Option<CurrentRecord>, String> {
    record_id()
        .validate(&Value::String(id.to_string()))
        .map_err(|error| athleticstandard::Error::Invalid(error).to_string())?;
    Ok(store.get_record(id).map_err(|error| error.to_string())?.filter(|record| !record.is_deleted))
}

/// The checks `ath correct` and `ath link` make before they write.
fn at_revision(record: &CurrentRecord, expected: u64) -> Result<(), String> {
    if record.current_revision != expected {
        return Err(format!(
            "Record {} is at revision {}, not expected revision {expected}",
            record.record_id, record.current_revision
        ));
    }
    Ok(())
}

fn expected(args: &Args) -> Result<u64, String> {
    args.positive_integer("revision").map(|revision| revision.get()).ok_or_else(|| "--revision is required".to_string())
}

fn correction(record_id: &str, expected: u64, data: RecordData, changed_by: RecordActor) -> Changes {
    Changes {
        corrections: vec![Correction {
            record_id: record_id.to_string(),
            expected_revision: expected,
            data,
            extensions: ExtensionsUpdate::Keep,
            changed_by,
            became_known_at: None,
            became_known_at_basis: BecameKnownAtBasis::LocalWrite,
            stale_style: StaleStyle::Revision,
        }],
        ..Changes::default()
    }
}

/// `ath correct`.
fn correct_changes(
    store: &Store,
    args: &Args,
    actor: RecordActor,
    files: &[std::path::PathBuf],
    prepared: &mut Vec<PreparedAttachment>,
) -> Result<Changes, String> {
    let id = args.argument("record-id").ok_or("record_id is required")?;
    let expected = expected(args)?;
    let record = current(store, id)?.ok_or_else(|| format!("current record not found: {id}"))?;
    let text = args.value("data").ok_or("data is required")?;
    let mut data = json::parse(text).map_err(|error| {
        let reason = error.message.strip_prefix("Invalid JSON: ").unwrap_or(&error.message).to_string();
        format!("--data is not valid JSON: {reason}")
    })?;
    // A workout saved before 3.0.0 may hold a retired field; the correction
    // drops it, as the command does (D301).
    if record.record_type() == RecordType::WorkoutSession {
        if let Value::Object(fields) = &mut data {
            for field in RETIRED_WORKOUT_FIELDS {
                fields.remove(field);
            }
        }
    }
    at_revision(&record, expected)?;
    // The photos sent in the chat, named in the data, as `ath correct
    // --attachment` names them.
    *prepared = prepare_attachments(store, files, &actor, &athleticstandard::model::time::now_utc())
        .map_err(|error| error.to_string())?;
    if !prepared.is_empty() {
        if !matches!(record.record_type(), RecordType::AthleteReport | RecordType::NutritionEntry) {
            return Err("photos can be added only to an athlete_report or nutrition_entry".to_string());
        }
        let Value::Object(fields) = &mut data else {
            return Err("data must be a complete record data object".to_string());
        };
        let mut ids = match fields.get("attachment_ids") {
            Some(Value::Array(ids)) => ids.clone(),
            _ => Vec::new(),
        };
        ids.extend(prepared.iter().map(|file| Value::String(file.record_id.clone())));
        fields.insert("attachment_ids".into(), Value::Array(ids));
    }
    let decoded = RecordData::decode(record.record_type(), &data).map_err(|error| {
        athleticstandard::Error::Invalid(error.under(&[PathSegment::Key("data".to_string())])).to_string()
    })?;
    Ok(correction(&record.record_id, expected, decoded, actor))
}

/// `ath delete`.
fn delete_changes(store: &Store, args: &Args, actor: RecordActor) -> Result<Changes, String> {
    let id = args.argument("record-id").ok_or("record_id is required")?;
    let expected = expected(args)?;
    let record = current(store, id)?.ok_or_else(|| format!("current record not found: {id}"))?;
    Ok(Changes {
        deletions: vec![Deletion {
            record_id: record.record_id.clone(),
            expected_revision: expected,
            deleted_by: actor,
            deleted_at: None,
        }],
        ..Changes::default()
    })
}

/// `ath grade`: the plan the command makes.
fn grade_plan(store: &Store, args: &Args) -> Result<PredictionGradePlan, String> {
    let request = GradeRequest {
        prediction_id: args.argument("prediction-id").ok_or("prediction_id is required")?.to_string(),
        result_id: args.value("result").ok_or("result is required")?.to_string(),
        actor: tool_actor(),
        calculation_version: args.value("calculation_version").map(ToString::to_string),
        created_at: None,
    };
    plan_prediction_grade(store, &request, &mut athleticstandard::ids::new_record_id).map_err(|error| error.to_string())
}

/// The changes `grade_prediction` writes for a plan, so the host can add its
/// receipt and access epoch.
fn grade_changes(plan: &PredictionGradePlan) -> Changes {
    let mut expected = vec![
        (plan.prediction.record_id.clone(), plan.prediction.current_revision),
        (plan.result.record_id.clone(), plan.result.current_revision),
    ];
    if let Some(link) = &plan.existing_link {
        expected.push((link.record_id.clone(), link.current_revision));
    }
    let corrections = plan
        .link_correction
        .iter()
        .map(|correction| Correction {
            record_id: correction.record_id.clone(),
            expected_revision: correction.expected_revision,
            data: correction.data.clone(),
            extensions: ExtensionsUpdate::Keep,
            changed_by: correction.changed_by.clone(),
            became_known_at: Some(correction.became_known_at.clone()),
            became_known_at_basis: BecameKnownAtBasis::LocalWrite,
            stale_style: StaleStyle::Preview,
        })
        .collect();
    let mut creates: Vec<NewRecord> = plan.link_input.iter().map(PlannedRecord::to_new_record).collect();
    creates.push(plan.grade_input.to_new_record());
    Changes { expected_current_revisions: expected, corrections, creates, ..Changes::default() }
}

/// What `ath grade` reports it saved: the link and the grade.
fn graded_value(plan: &PredictionGradePlan, applied: &Applied) -> Result<Value, String> {
    let link = applied
        .records
        .iter()
        .find(|record| record.record_type() == RecordType::PredictionResultLink)
        .cloned()
        .or_else(|| plan.existing_link.clone());
    let grade = applied.records.iter().find(|record| record.record_type() == RecordType::PredictionGrade).cloned();
    match (link, grade) {
        (Some(link), Some(grade)) => {
            Ok(json::to_value(&GradeWritten { link, grade, database_revision: applied.database_revision }))
        }
        _ => Err("the grade was saved without its link and grade".to_string()),
    }
}

/// A repeated grade's result: the grade the first save made, and the link it
/// names, read again as that save wrote them. A link the save did not change
/// is read as it is now.
fn repeated_grade(
    store: &Store,
    stored: &serde_json::Value,
    revision: u64,
    hidden: &[String],
) -> Result<Value, String> {
    let failed = |error: athleticstandard::Error| error.to_string();
    for (id, grade_revision) in written(stored) {
        let Some(grade) = as_written(store, id, grade_revision)? else { continue };
        let RecordData::PredictionGrade(data) = &grade.data else { continue };
        let link_id = data.prediction_result_link.record_id.clone();
        let link = match written(stored).find(|(written_id, _)| *written_id == link_id) {
            Some((_, link_revision)) => as_written(store, &link_id, link_revision)?,
            None => store.get_record(&link_id).map_err(failed)?,
        };
        let Some(link) = link else { break };
        let mut value = json::to_value(&GradeWritten { link, grade, database_revision: revision });
        // A record the app may not see now is null, as the filter shows a
        // record in a field that it hides.
        for field in ["link", "grade"] {
            if value[field]["record_id"].as_str().is_some_and(|id| hidden.iter().any(|hidden| hidden == id)) {
                value[field] = Value::Null;
            }
        }
        return Ok(value);
    }
    Err("the first grade's records are missing".to_string())
}

/// `ath link`.
fn link_changes(store: &Store, args: &Args, actor: RecordActor) -> Result<Changes, String> {
    let result_id = args.argument("result-id").ok_or("result_id is required")?;
    let session_id = args.argument("session-id").ok_or("session_id is required")?;
    let expected = expected(args)?;
    let result = current(store, result_id)?
        .filter(|record| record.record_type() == RecordType::BenchmarkResult)
        .ok_or_else(|| format!("{result_id} is not a current benchmark result"))?;
    let session = current(store, session_id)?
        .filter(|record| record.record_type() == RecordType::WorkoutSession)
        .ok_or_else(|| format!("{session_id} is not a current workout session"))?;
    let RecordData::BenchmarkResult(data) = &result.data else {
        return Err(format!("{result_id} is not a current benchmark result"));
    };
    at_revision(&result, expected)?;
    let mut linked = data.clone();
    linked.workout_session_id = Some(session.record_id.clone());
    Ok(correction(&result.record_id, expected, RecordData::BenchmarkResult(linked), actor))
}
