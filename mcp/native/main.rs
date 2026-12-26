//! One local operation per process. Only the companion constructs these requests.
//! File names, access descriptions and write approvals never come from MCP.

mod edit;
mod log;
pub mod machine;
mod workflow;
use std::io::{self, BufRead, Read};

use athleticstandard::access::{AccessDescription, Filter, RecipientKind, RecordLookup};
use athleticstandard::cli::spec::{self, CommandSpec, DefaultValue};
use athleticstandard::model::{schema, time::now_utc, RecordType};
use athleticstandard::store::{OpenOptions, Store};
use athleticstandard::{Error, Result};
use serde_json::{json, Value};

fn inventory(command: &CommandSpec, path: &str, entries: &mut Vec<Value>) {
    let arguments: Vec<_> = command
        .arguments
        .iter()
        .map(|a| {
            json!({
                "name":a.name, "required":a.required, "variadic":a.variadic, "description":a.description
            })
        })
        .collect();
    let options: Vec<_> = command.options.iter().map(|o| json!({
        "name":o.id, "flags":o.flags, "flag":o.long(), "value":o.value_name(), "required":o.mandatory,
        "parser":format!("{:?}",o.parser),"repeatable":o.repeatable, "description":o.description, "default": match o.default {
            DefaultValue::None => Value::Null,
            DefaultValue::Integer(n) => json!(n),
            DefaultValue::Text(text) => json!(text),
        }
    })).collect();
    entries.push(json!({"command":path,"description":command.description,"arguments":arguments,
        "options":options,"action":command.action}));
    for child in command.subcommands {
        inventory(child, &format!("{path} {}", child.name), entries);
    }
}

struct Lookup<'a>(&'a Store);
impl RecordLookup for Lookup<'_> {
    fn current(&self, id: &str) -> Option<Value> {
        self.0.get_record(id).ok().flatten().map(|r| r.to_value())
    }
}

fn field<'a>(input: &'a Value, key: &str) -> Result<&'a str> {
    input[key].as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::refused("missing input"))
}

fn run(input: &Value) -> Result<Value> {
    let op = field(input, "op")?;
    if op == "inventory" {
        let mut entries = Vec::new();
        inventory(&spec::ROOT, "ath", &mut entries);
        return Ok(json!(entries));
    }
    if op == "categories" {
        use athleticstandard::access::{is_private, SharingLevel, CATEGORIES};
        let choices: Vec<_> = CATEGORIES
            .iter()
            .filter_map(|info| {
                let detail = info.top_level();
                let level = info.level_for(detail)?;
                if is_private(info.category) || level == SharingLevel::NeverShared {
                    return None;
                }
                Some(json!({"category":info.category,"detail":detail,"covers":info.covers,"reveals":info.reveals,
                "restricted":level == SharingLevel::Restricted, "summary":info.summary.is_some()}))
            })
            .collect();
        return Ok(Value::Array(choices));
    }
    if op == "asset" {
        use athleticstandard::assets::{resolve_calculation, resolve_mapping};
        use athleticstandard::files::durable::sha256_hex;
        let cwd = std::path::Path::new(field(input, "cwd")?);
        let name = field(input, "name")?;
        let asset = match field(input, "kind")? {
            "mapping" => resolve_mapping(name, cwd)?,
            "calculation" => resolve_calculation(name, cwd)?,
            _ => return Err(Error::refused("unknown asset")),
        };
        return Ok(json!({"file":asset.path,"origin":asset.origin,"digest":sha256_hex(asset.text.as_bytes())}));
    }
    if op == "impact" {
        return workflow::impact(input);
    }
    if op == "reuse" {
        return workflow::reuse_preview(input);
    }
    if op == "jobs" {
        return workflow::jobs(field(input, "provider")?, std::path::Path::new(field(input, "path")?));
    }
    if op == "workflow" {
        return workflow::run(input);
    }
    let path = field(input, "path")?;
    let mut store = Store::open(
        path,
        OpenOptions { read_only: !matches!(op, "commit" | "revoke"), allow_outdated_schema: op == "identity" },
    )?;
    #[cfg(unix)]
    if let Some(file) = input["file"].as_str() {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::symlink_metadata(path)?;
        if !meta.is_file() || !file.starts_with(&format!("{}/{}/", meta.dev(), meta.ino())) {
            return Err(Error::refused("file changed"));
        }
    }
    if op == "backtest_inputs" {
        return Ok(json!(athleticstandard::prediction::backtest::preview_inputs(&store)?));
    }
    if op == "identity" {
        // Older layouts can be inspected for a migration. They cannot serve shared reads.
        let epoch = (store.metadata().sql_schema_version == athleticstandard::store::SQL_SCHEMA_VERSION)
            .then(|| store.current_access_epoch())
            .transpose()?;
        return Ok(json!({"id":store.metadata().database_id, "revision":store.database_revision()?, "epoch":epoch}));
    }
    if field(input, "database_id")? != store.metadata().database_id {
        return Err(Error::refused("record changed"));
    }
    if op == "revoke" {
        return Ok(json!(store.raise_access_epoch()?));
    }
    let access = schema::decode::<AccessDescription>(&input["access"]).map_err(|_| Error::refused("invalid access"))?;
    access.check().map_err(Error::refused)?;
    let now = now_utc();
    if access.recipient_kind != RecipientKind::App
        || access.is_full()
        || access.author_id.is_some()
        || access.has_ended(&now)
    {
        return Err(Error::refused("no access"));
    }
    if matches!(op, "owner_name" | "commit") {
        return edit::edit(&mut store, input, &access);
    }
    if op == "query" {
        return athleticstandard::calculate::shared::query(&store, &access, input["query"].clone()).map(|r| r.0);
    }
    let lookup = Lookup(&store);
    let filter = Filter::new(&access, &now, &lookup);
    match op {
        "list" => {
            let kind = RecordType::parse(field(input, "record_type")?).ok_or_else(|| Error::refused("unknown type"))?;
            if kind == RecordType::MeasurementSample {
                return Err(Error::refused("use the series workflow"));
            }
            let limit = input["limit"].as_u64().unwrap_or(20).clamp(1, 100) as usize;
            let after = input["after"].as_str().unwrap_or_default();
            let mut page = Vec::new();
            let mut last = String::new();
            store.each_current_record(Some(kind), false, |record| {
                if page.len() > limit {
                    return Ok(());
                }
                let key = format!("{}~{}", record.created_at, record.record_id);
                if key.as_str() > after {
                    if let Some(shown) = filter.record(&record.to_value()) {
                        page.push(shown);
                        if page.len() == limit {
                            last = key;
                        }
                    }
                }
                Ok(())
            })?;
            let next = (page.len() > limit).then_some(last);
            page.truncate(limit);
            Ok(json!({"records":page,"next":next}))
        }
        "history" | "recording" => {
            let id = field(input, "record_id")?;
            let current = store
                .get_record(id)?
                .filter(|row| !row.is_deleted && filter.shows_record(&row.to_value()))
                .ok_or_else(|| Error::refused("unavailable"))?;
            if op == "history" {
                let revisions: Vec<_> =
                    store.revisions(id)?.iter().filter_map(|row| filter.record(&row.to_value())).collect();
                return Ok(json!({"record":filter.record(&current.to_value()),"revisions":revisions}));
            }
            let athleticstandard::model::RecordData::DeviceRecording(data) = &current.data else {
                return Err(Error::refused("unavailable"));
            };
            let readings = store.recording_readings(id, None)?;
            let blocks = athleticstandard::model::BlockReadings::from_readings(&readings);
            Ok(
                json!({"record_id":id,"revision":current.current_revision,"start_at":data.start_at,"offsets_ms":blocks.offsets_ms,"values":blocks.values}),
            )
        }
        "get" => {
            let found = store
                .get_record(field(input, "record_id")?)?
                .filter(|r| !r.is_deleted)
                .and_then(|r| filter.record(&r.to_value()))
                .ok_or_else(|| Error::refused("unavailable"))?;
            Ok(found)
        }
        _ => Err(Error::refused("unknown operation")),
    }
}

pub fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = if args.is_empty() {
        let mut line = String::new();
        let read = io::stdin().lock().take(1024 * 1024 + 1).read_line(&mut line);
        match read {
            Ok(n) if n <= 1024 * 1024 => {
                serde_json::from_str(&line).map_err(|_| Error::refused("invalid input")).and_then(|v| run(&v))
            }
            _ => Err(Error::refused("invalid input")),
        }
    } else {
        workflow::scheduled(&args)
    };
    match result {
        Ok(result) => println!("{result}"),
        Err(_) => {
            // Database errors may include paths or private record data.
            eprintln!("The selected record or operation is unavailable.");
            std::process::exit(1);
        }
    }
}
