//! The read commands: `check`, `stats`, `records list`, `records show`,
//! `series`, `calculate`, and `apply`. They open the database read-only and
//! never change it.

use super::shared::{file_or_argument, required_argument, with_store, with_store_at, Open};
use crate::calculate::{self, CalculateOptions, Group, Operation, RecordKind};
use crate::cli::parse::Args;
use crate::cli::runtime::{refuse, CommandResult, Context, Failure};
use crate::json;
use crate::model::recording::RecordingQuantity;
use crate::model::{CurrentRecord, ProviderReportingPeriodType, RecordType, SeriesQuantity, ATHLETIC_STANDARD_VERSION};
use crate::package::{export_package, ExportOptions};
use crate::store::check::{self, Severity};
use crate::store::read::{ListOptions, ListOrder};
use crate::store::stats;
use crate::store::{OpenOptions, Store};
use crate::view::recordings::{self, RecordingsOptions};
use crate::view::records::{self, ShowOptions};
use crate::view::series::{self, SeriesViewOptions};
use serde::Serialize;

/// A positive-integer option as a `u32` limit. Larger values saturate; the
/// library refuses any limit above its maximum.
fn limit(args: &Args) -> u32 {
    let value = args.positive_integer("limit").expect("--limit has a default").get();
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// `ath check`. `--validate-export` also writes a complete package into a
/// new temporary folder, which is removed afterwards.
pub fn check(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let json = args.flag("json");
    let validate_export = args.flag("validate_export");
    let path = context.find_database(file_or_argument(args))?;
    let mut valid = true;
    with_store_at(context, &path, json, Open::ReadOnly, |context, store, path| {
        let validator = |store: &Store| -> crate::Result<()> {
            let temporary = crate::files::make_temporary_directory("ath-check-export-")?;
            let exported = export_package(store, &temporary.join("package"), &ExportOptions::default());
            let _ = std::fs::remove_dir_all(&temporary);
            exported.map(|_| ())
        };
        let validate: Option<check::ExportValidator<'_>> = if validate_export { Some(&validator) } else { None };
        let report = check::check(store, validate)?;
        valid = report.result.valid;
        if json {
            return context.say_json(&json::to_value(&report));
        }
        for issue in &report.result.issues {
            let target = issue.record_id.as_ref().map(|id| format!(" {id}")).unwrap_or_default();
            let severity = match issue.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            context.note(&format!("{severity}  {}{target}: {}", issue.check, issue.message));
        }
        if report.result.valid {
            let version = report
                .result
                .metadata
                .as_ref()
                .map(|metadata| metadata.athleticstandard_version.clone())
                .unwrap_or_else(|| ATHLETIC_STANDARD_VERSION.to_string());
            context.say(&format!(
                "{}: valid Athletic Standard {version} database ({} records)",
                path.display(),
                report.result.record_count
            ))?;
            if report.export_validated {
                context.say("ok  export: complete JSON package validated")?;
            }
        } else {
            let errors = report.result.issues.iter().filter(|issue| issue.severity == Severity::Error).count();
            context.note(&format!("\n{}: INVALID — {errors} error(s)", path.display()));
        }
        Ok(())
    })?;
    if valid {
        Ok(())
    } else {
        Err(Failure::Exit(1))
    }
}

/// `ath stats`.
pub fn stats(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let json = args.flag("json");
    let path = context.find_database(file_or_argument(args))?;
    with_store_at(context, &path, json, Open::ReadOnly, |context, store, _| {
        let stats = stats::database_stats(store)?;
        if json {
            context.say_json(&json::to_value(&stats))
        } else {
            context.say(&stats::render_database_stats(&stats))
        }
    })
}

/// `ath records list`.
pub fn records_list(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let record_type = match args.value("type") {
        None => None,
        Some(text) => Some(RecordType::parse(text).ok_or_else(|| {
            let names: Vec<&str> = RecordType::ALL.iter().map(|record_type| record_type.as_str()).collect();
            refuse(format!("unknown record type '{text}'. Known types: {}", names.join(", ")))
        })?),
    };
    let options = ListOptions { record_type, include_deleted: args.flag("include_deleted"), limit: limit(args) };
    let order = if args.flag("newest") { ListOrder::Newest } else { ListOrder::Oldest };
    let json = args.flag("json");
    with_store(context, args, Open::ReadOnly, |context, store, _| {
        let page = store.list_record_page(&options, order)?;
        if json {
            let listed =
                ListedRecords { file: store.path().display().to_string(), records: page.records, more: page.more };
            context.say_json(&json::to_value(&listed))
        } else {
            context.say(&records::render_record_list(&page.records))
        }
    })
}

/// The `ath records list --json` object. `more` is true when more records
/// match past `--limit` (D417). It follows the records,
/// so the two fields 2.1.0 printed keep their places.
#[derive(Serialize)]
struct ListedRecords {
    file: String,
    #[serde(serialize_with = "crate::view::serialize_records")]
    records: Vec<CurrentRecord>,
    more: bool,
}

/// `ath records show`.
pub fn records_show(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let record_id = required_argument(args, "record-id").to_string();
    let options = ShowOptions {
        revision: args.positive_integer("revision").map(|revision| revision.get()),
        history: args.flag("history"),
        links: args.flag("links"),
    };
    let json = args.flag("json");
    with_store(context, args, Open::ReadOnly, |context, store, _| {
        let shown = records::show_record(store, &record_id, options)?;
        if json {
            context.say_json(&json::to_value(&shown))
        } else {
            context.say(&records::render_record(&shown))
        }
    })
}

/// `ath series`.
pub fn series(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let quantity_text = required_argument(args, "quantity").to_string();
    let quantity = SeriesQuantity::parse(&quantity_text).ok_or_else(|| {
        refuse(format!(
            "unknown quantity '{quantity_text}'. Known quantities: {}. `ath stats` lists the ones this database actually holds.",
            SeriesQuantity::NAMES.join(", ")
        ))
    })?;
    let source = args.value("source").map(ToString::to_string);
    let options = SeriesViewOptions {
        from: args.value("from").map(ToString::to_string),
        to: args.value("to").map(ToString::to_string),
        source_id: source.clone(),
        time_zone: args.value("timezone").map(ToString::to_string),
        raw: args.flag("raw"),
        limit: Some(limit(args)),
    };
    let json = args.flag("json");
    with_store(context, args, Open::ReadOnly, |context, store, _| {
        let view = series::read_series_view(store, quantity, &options)?;
        if view.row_count() == 0 {
            return Err(refuse(match &source {
                Some(source) => format!(
                    "no {quantity_text} samples from '{source}'. Drop --source or run `ath stats` for source IDs."
                ),
                None => format!("no {quantity_text} samples matched. Run `ath stats` to see the recorded series."),
            }));
        }
        if json {
            context.say_json(&json::to_value(&view))
        } else {
            context.say(&series::render_series_view(&view))
        }
    })
}

/// `ath recordings`. The quantity is checked before the database is found.
pub fn recordings(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let quantity = match args.value("quantity") {
        None => None,
        Some(text) => Some(RecordingQuantity::parse(text).ok_or_else(|| {
            refuse(format!("unknown quantity '{text}'. Use {}", RecordingQuantity::NAMES.join(", ")))
        })?),
    };
    let text = |id: &str| args.value(id).map(ToString::to_string);
    let options = RecordingsOptions {
        recording_id: args.argument("recording").map(ToString::to_string),
        quantity,
        from: text("from"),
        to: text("to"),
        time_zone: text("timezone"),
        revision: args.positive_integer("revision").map(|value| value.get()),
        limit: Some(limit(args)),
    };
    if options.recording_id.is_none() && options.revision.is_some() {
        return Err(refuse("--revision needs a recording ID"));
    }
    let json = args.flag("json");
    with_store(context, args, Open::ReadOnly, |context, store, _| {
        let view = recordings::read_recordings(store, &options)?;
        if view.reading_count() == 0 && !json {
            return Err(refuse(match &options.recording_id {
                Some(id) => format!("{id} has no readings in that range."),
                None => format!(
                    "no {} readings in that range. `ath records list --type device_recording` lists the recordings.",
                    view.quantity
                ),
            }));
        }
        if json {
            context.say_json(&json::to_value(&view))
        } else {
            context.say(&recordings::render_recordings(&view))
        }
    })
}

/// `ath lookup`. A text reference is read before the database is found.
pub fn lookup(context: &mut Context<'_>, args: &Args) -> CommandResult {
    use crate::store::lookup::{Answer, StandardReference, PREFIX};
    let text = required_argument(args, "reference").trim().to_string();
    let parsed = if text.starts_with(PREFIX) { Some(StandardReference::parse(&text)?) } else { None };
    let json = args.flag("json");
    with_store(context, args, Open::ReadOnly, |context, store, _| {
        let reference = match &parsed {
            Some(reference) => reference.clone(),
            None => {
                let (record_id, revision) = match text.split_once('@') {
                    Some((id, revision)) => (
                        id.to_string(),
                        Some(
                            revision
                                .parse::<u64>()
                                .map_err(|_| refuse(format!("{revision} is not a revision number")))?,
                        ),
                    ),
                    None => (text.clone(), None),
                };
                store.reference_to(&record_id, revision)?
            }
        };
        let found = store.lookup(&reference)?;
        if json {
            return context.say_json(&json::to_value(&found));
        }
        let line = match found.answer {
            Answer::Available => format!("available: revision {} is the current revision", reference.revision),
            Answer::ChangedSince => format!(
                "changed since: revision {} is kept, and revision {} is current since {}",
                reference.revision,
                found.current_revision.unwrap_or_default(),
                found.changed_at.clone().unwrap_or_default()
            ),
            Answer::Deleted => {
                format!("deleted at {}; its revisions are kept", found.deleted_at.clone().unwrap_or_default())
            }
            Answer::Erased => format!(
                "erased at {}; only a marker without values is left",
                found.erased_at.clone().unwrap_or_default()
            ),
            Answer::NotFound => "not found: this database has no such record or revision".to_string(),
            Answer::WrongDatabase => {
                format!("another database: this one is {}", found.this_database_id.clone().unwrap_or_default())
            }
        };
        context.say(&format!("{}\n{line}", found.reference))
    })
}

/// `ath calculate`. The names are checked before the database is found.
pub fn calculate(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let operation_text = required_argument(args, "operation");
    let operation = Operation::parse(operation_text)
        .ok_or_else(|| refuse(format!("unknown calculation '{operation_text}'. Use {}", Operation::names())))?;
    let group_text = args.value("group").expect("--group has a default");
    let group =
        Group::parse(group_text).ok_or_else(|| refuse("unknown --group value. Use none, day, week, or month"))?;
    let kind_text = args.value("record_kind").expect("--record-kind has a default");
    let record_kind = RecordKind::parse(kind_text)
        .ok_or_else(|| refuse(format!("unknown --record-kind '{kind_text}'. Use {}", RecordKind::names())))?;
    let provider_period_type = match args.value("period_type") {
        None => None,
        Some(text) => Some(ProviderReportingPeriodType::parse(text).ok_or_else(|| {
            refuse(format!("unknown --period-type '{text}'. Use {}", ProviderReportingPeriodType::NAMES.join(", ")))
        })?),
    };
    let text = |id: &str| args.value(id).map(ToString::to_string);
    let mut options = CalculateOptions::new(operation, required_argument(args, "quantity"));
    options.record_kind = record_kind;
    options.provider_period_type = provider_period_type;
    options.group = group;
    options.source_id = text("source");
    options.compare_source_id = text("compare_source");
    options.other_quantity = text("other_quantity");
    options.workout_session_id = text("session");
    options.from = text("from");
    options.to = text("to");
    options.time_zone = text("timezone");
    let json = args.flag("json");
    with_store(context, args, Open::ReadOnly, |context, store, _| {
        let receipt = calculate::calculate_range(store, &options)?;
        if json {
            context.say_json(&json::to_value(&receipt))
        } else {
            context.say(&calculate::render_calculation(&receipt))
        }
    })
}

/// `ath apply`: one calculation file on one record. The installed copy in
/// `.agents/skills` wins over the shipped copy. As in 2.1.0, the database is
/// read without the migration check or the file-permission warnings.
pub fn apply(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let name = required_argument(args, "calculation").to_string();
    let record_id = args.value("record").map(str::to_string);
    let mut parameters = std::collections::BTreeMap::new();
    for pair in args.values("set") {
        match pair.split_once('=') {
            Some((key, value)) if !key.trim().is_empty() => {
                parameters.insert(key.trim().to_string(), value.trim().to_string());
            }
            _ => return Err(refuse("--set takes <name>=<value>, such as sport=cycling")),
        }
    }
    // A calculation on one record still needs --record, refused as 2.1.0's
    // parser refused it, before any database is read.
    if record_id.is_none() {
        let file = crate::assets::resolve_calculation(&name, &context.io.cwd)?;
        let threshold = calculate::CalculationFile::parse(&file.text)
            .is_ok_and(|parsed| matches!(parsed.calculation, calculate::OneRecordCalculation::Thresholds { .. }));
        if !threshold {
            let _ = writeln!(context.io.stderr, "error: required option '--record <id>' not specified");
            return Err(Failure::Exit(1));
        }
    }
    let save = args.flag("save");
    if args.flag("yes") && !save {
        return Err(refuse("--yes saves a result only with --save"));
    }
    let path = context.find_database(args.value("file"))?;
    // As in 2.1.0, a calculation reads without the migration check; saving
    // a result writes, so it opens the database for writing.
    let options = OpenOptions { read_only: !(save && args.flag("yes")), allow_outdated_schema: !save };
    let mut store = Store::open(&path, options)?;
    let result = calculate::apply_with(&store, &name, record_id.as_deref(), &parameters, &context.io.cwd);
    let result = match result {
        Ok(result) => result,
        Err(error) => {
            let _ = store.close();
            return Err(error.into());
        }
    };
    if !save {
        store.close()?;
        return if args.flag("json") {
            context.say_json(&json::to_value(&result))
        } else {
            context.say(&calculate::render_apply_result(&result))
        };
    }
    let file = crate::assets::resolve_calculation(&name, &context.io.cwd)?;
    let record = match calculate::result_record(&result, &file.text) {
        Ok(record) => record,
        Err(error) => {
            let _ = store.close();
            return Err(error.into());
        }
    };
    if !args.flag("yes") {
        store.close()?;
        let preview = serde_json::json!({
            "result": json::to_value(&result),
            "would_save": { "record_type": "calculation_result", "data": record.to_value() },
            "write_confirmed": false,
        });
        return if args.flag("json") {
            context.say_json(&preview)
        } else {
            context.say(&format!(
                "{}\nwould save a calculation_result with {} values; nothing written; pass --yes to save it",
                calculate::render_apply_result(&result),
                match &record {
                    crate::model::RecordData::CalculationResult(data) => data.results.len(),
                    _ => 0,
                }
            ))
        };
    }
    let new = crate::store::NewRecord::new(
        record,
        crate::model::RecordActor::Tool {
            tool: "ath".into(),
            tool_version: crate::model::SOFTWARE_VERSION.to_string(),
        },
    );
    let written = store.apply(crate::store::Changes { creates: vec![new], ..Default::default() });
    let closed = store.close();
    let written = written?;
    closed?;
    let saved_id = written.records.first().map(|record| record.record_id.clone()).unwrap_or_default();
    if args.flag("json") {
        context.say_json(
            &serde_json::json!({ "result": json::to_value(&result), "saved": saved_id, "write_confirmed": true }),
        )
    } else {
        context.say(&format!("{}\nsaved calculation_result {saved_id}", calculate::render_apply_result(&result)))
    }
}
