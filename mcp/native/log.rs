//! A chat entry uses the CLI planner and the package writer. Replay the
//! planner with the same IDs on confirmation and compare the entire preview.
//! A changed file or an extra automatic grade needs another review.
use super::field;
use athleticstandard::{
    cli::Args,
    follow_up::Answers,
    ids::new_record_id,
    log::{add_attachments, manual_workout, plan_log_entry, LogPlan, LogRecord, LogRequest},
    model::{RecordActor, RecordData},
    package::{apply_with_attachments, prepare_attachments, PreparedAttachment},
    store::{OpenOptions, Store},
    Error, Result,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn answers(values: &[String]) -> Result<Vec<(String, String)>> {
    values
        .iter()
        .map(|pair| {
            let (id, value) = pair
                .split_once('=')
                .filter(|(id, _)| !id.trim().is_empty())
                .ok_or_else(|| Error::refused("Use question=answer"))?;
            Ok((id.trim().to_owned(), value.trim().to_owned()))
        })
        .collect()
}

// Photos belong to athlete reports. A session has a typed report link.
// A standalone score has no session, so name its record ID in the note.
fn workout_note(
    store: &Store,
    plan: &mut LogPlan,
    request: &LogRequest,
    next: &mut dyn FnMut() -> String,
) -> Result<()> {
    if plan.inputs.iter().any(|item| matches!(item.data, RecordData::AthleteReport(_) | RecordData::NutritionEntry(_)))
    {
        return Ok(());
    }
    let mut workouts = plan
        .inputs
        .iter()
        .filter(|item| matches!(item.data, RecordData::WorkoutSession(_) | RecordData::BenchmarkResult(_)));
    let Some(workout) = workouts.next() else { return Ok(()) };
    if workouts.next().is_some() {
        return Err(Error::refused("Include one athlete report to identify the workout for these files"));
    }
    let mut note = plan_log_entry(
        store,
        &LogRequest {
            text: "Workout attachment".to_owned(),
            actor: request.actor.clone(),
            created_at: request.created_at.clone(),
            benchmark: None,
            answers: Answers::default(),
        },
        next,
    )?;
    let [report] = note.inputs.as_mut_slice() else { return Err(Error::refused("Missing workout note")) };
    let RecordData::AthleteReport(data) = &mut report.data else { return Err(Error::refused("Missing workout note")) };
    data.note = Some(format!("Attachment for {} {}", workout.record_type(), workout.record_id));
    data.workout_session_id = match &workout.data {
        RecordData::WorkoutSession(_) => Some(workout.record_id.clone()),
        RecordData::BenchmarkResult(score) => score.workout_session_id.clone(),
        _ => None,
    };
    plan.inputs.append(&mut note.inputs);
    Ok(())
}

pub fn run(input: &Value, args: &Args, path: &Path) -> Result<Value> {
    let reviewing = input["review_only"] == true;
    let write = !reviewing && args.flag("yes") && !args.flag("json") && !args.flag("dry_run");
    let mut store = Store::open(path, OpenOptions { read_only: !write, ..Default::default() })?;
    let timestamp = args.value("at").ok_or_else(|| Error::refused("Missing log time"))?;
    let text = field(input, "stdin")?;
    let text = if input["manual_workout"] == true {
        let data = serde_json::from_str(text).map_err(|_| Error::refused("Invalid workout"))?;
        manual_workout(&store, data, timestamp)?.to_string()
    } else {
        text.to_owned()
    };
    let request = LogRequest {
        text,
        actor: RecordActor::Agent { agent: field(input, "chat_agent")?.to_owned(), agent_version: None },
        created_at: Some(timestamp.into()),
        benchmark: args.value("benchmark").map(str::to_owned),
        answers: Answers { answers: answers(&args.values("answer"))?, assumed: answers(&args.values("assume"))? },
    };
    // Keep the proof opaque across JavaScript. A JSON number such as 4.0
    // would otherwise come back as an integer and fail the exact comparison.
    let approved: Value = if reviewing {
        Value::Null
    } else {
        serde_json::from_str(field(input, "approved_log")?).map_err(|_| Error::refused("Invalid log review"))?
    };
    let mut ids = Vec::new();
    let mut next = || {
        let id = approved["ids"][ids.len()].as_str().map_or_else(new_record_id, str::to_owned);
        ids.push(id.clone());
        id
    };
    let mut plan = plan_log_entry(&store, &request, &mut next)?;
    let paths: Vec<PathBuf> = args.values("attachment").iter().map(PathBuf::from).collect();
    let mut files = prepare_attachments(&store, &paths, &request.actor, timestamp)?;
    if !files.is_empty() {
        workout_note(&store, &mut plan, &request, &mut next)?;
        for file in &mut files {
            *file = PreparedAttachment::from_parts(
                &store,
                next(),
                file.created_at.clone(),
                file.changed_by.clone(),
                file.data.clone(),
                file.bytes().to_vec(),
            )?;
        }
        plan = add_attachments(
            plan,
            files
                .iter()
                .map(|f| {
                    LogRecord::attachment(
                        f.record_id.clone(),
                        f.created_at.clone(),
                        f.changed_by.clone(),
                        f.data.clone(),
                    )
                })
                .collect(),
        )?;
    }
    let preview = json!(plan.preview(field(input, "path")?));
    let proof =
        json!({"ids":ids, "preview":preview, "expected":plan.expected_current_revisions, "actor":request.actor});
    if reviewing {
        return Ok(json!({"status":0, "output":preview.to_string(), "proof":proof.to_string()}));
    }
    if proof != approved {
        return Err(Error::refused("The log preview changed"));
    }
    if !write {
        return Ok(json!({"status":0, "output":preview.to_string()}));
    }
    let applied = apply_with_attachments(&mut store, &files, plan.changes())?;
    let records: Vec<_> =
        applied.records.iter().map(|r| json!({"record_id":r.record_id, "record_type":r.record_type()})).collect();
    Ok(json!({"status":0, "output":json!({"saved":records}).to_string(), "saved":records}))
}
