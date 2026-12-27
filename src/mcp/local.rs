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
    if checks_first && access.description().is_some() && call.mode != Mode::Run {
        let preview = run_in(Mode::Preview, &run_inputs)?;
        if preview.status == 0 {
            if let Some(planned) = parse(&preview.stdout) {
                access::check_planned(access, &planned)?;
                access::check_attached(access, &planned)?;
            }
        }
    }
    let mut ran = run_in(call.mode, &run_inputs)?;
    swapped.restore(&mut ran);
    let chosen = access.description().is_some();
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
