//! Data categories and the access filter for apps that serve records from a
//! local file (D339, D361). The host and `ath export --share` use the same
//! filter in `athleticstandard_core::access`.

use crate::access::{self, AccessDescription, Class, Filter, CATEGORIES};
use crate::json::{self, Value};
use crate::model::RecordType;
use crate::protocol::definition::{Kind, Operation, TargetUse};
use crate::protocol::worker::{Call, Failure, Outcome};

use super::input;

macro_rules! access_description {
    () => {
        "{ recipient_kind: \"person\" | \"app\" | \"service\"; permissions: Array<{ category: string; detail: \"status\" | \"summary\" | \"detail\"; operations: Array<\"read\" | \"add\" | \"change\" | \"delete\">; window_start?: string; window_end?: string; ends_at?: string }>; ends_at?: string; full?: boolean; author_id?: string }"
    };
}

pub const OPERATIONS: &[Operation] = &[
    Operation {
        name: "access.categories",
        kind: Kind::Sync,
        target: TargetUse::None,
        input: "Record<string, never>",
        output: "Array<{ category: string; group: string; covers: string; reveals: string | null; summary: string | null; detail: string | null }>",
        items: None,
        callbacks: &[],
        run: categories,
    },
    Operation {
        name: "access.classify",
        kind: Kind::Async,
        target: TargetUse::None,
        input: "{ record_type: string; data: unknown }",
        output: "{ category: string | null; level: string | null; unclassified: boolean; never_shared: boolean; derived_inputs: string[] }",
        items: None,
        callbacks: &[],
        run: classify,
    },
    Operation {
        name: "access.filter",
        kind: Kind::Async,
        target: TargetUse::Read,
        input: concat!("{ access: ", access_description!(), "; now?: string; record_ids?: string[] }"),
        output: "{ records: unknown[] }",
        items: None,
        callbacks: &[],
        run: filter,
    },
];

fn level_text(level: Option<access::SharingLevel>) -> Value {
    level.map_or(Value::Null, |level| Value::String(level.as_str().into()))
}

/// Every category, in published order, with its group and default levels.
fn categories(_: &mut Call<'_>) -> Outcome {
    Ok(Value::Array(
        CATEGORIES
            .iter()
            .map(|info| {
                serde_json::json!({
                    "category": info.category.as_str(),
                    "group": info.group.as_str(),
                    "covers": info.covers,
                    "reveals": info.reveals,
                    "summary": level_text(info.summary),
                    "detail": level_text(info.detail),
                })
            })
            .collect(),
    ))
}

/// A record's main category, and the records a derived record was built from.
fn classify(call: &mut Call<'_>) -> Outcome {
    let record_type = input::decode::<RecordType>(input::required(&call.input, "record_type")?)?;
    let data = input::required(&call.input, "data")?.clone();
    let class = access::record_class(record_type, &data);
    let (category, level) = match class {
        Class::In(category, level) => (Value::String(category.as_str().into()), Value::String(level.as_str().into())),
        _ => (Value::Null, Value::Null),
    };
    Ok(serde_json::json!({
        "category": category,
        "level": level,
        "unclassified": class == Class::Unclassified,
        "never_shared": class == Class::NeverShared,
        "derived_inputs": access::derived_inputs(record_type, &data),
    }))
}

struct StoreLookup<'a> {
    store: &'a crate::store::Store,
}

impl access::RecordLookup for StoreLookup<'_> {
    fn current(&self, record_id: &str) -> Option<Value> {
        self.store.get_record(record_id).ok().flatten().map(|record| record.to_value())
    }
}

/// The database's current records as `access` may see them at `now`: every
/// record the filter shows, or only the named ones.
fn filter(call: &mut Call<'_>) -> Outcome {
    let description: AccessDescription = input::decode(input::required(&call.input, "access")?)?;
    description.check().map_err(Failure::Input)?;
    let now = input::string(&call.input, "now")?.unwrap_or_else(crate::model::time::now_utc);
    let ids: Option<Vec<String>> = match input::get(&call.input, "record_ids") {
        None => None,
        Some(value) => Some(input::decode(value)?),
    };
    let store = call.store()?;
    let records = match ids {
        Some(ids) => {
            let lookup = StoreLookup { store };
            let filter = Filter::new(&description, &now, &lookup);
            let mut shown = Vec::new();
            for id in ids {
                if let Some(record) = store.get_record(&id)? {
                    shown.extend(filter.record(&record.to_value()));
                }
            }
            shown
        }
        None => crate::package::shared_copy::shared_records(store, &description, &now)?,
    };
    Ok(serde_json::json!({ "records": json::to_value(&records) }))
}
