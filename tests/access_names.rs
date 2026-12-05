//! Every name an importer or a shipped mapping file creates has a category
//! (D359).
//!
//! Each importer, and each live-connection reader, runs on its invented
//! fixtures. The names it creates are the
//! provider summary names, the provider score names, and the source-reported
//! summary names on workouts, laps, and sleeps. Each must be in the
//! classification table in `core/src/access/names.rs`. Supplied fields keep
//! values under the names the file gave them, so they are not created by the
//! importer and stay unclassified unless the table names them.

mod connect_support;
mod import_support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use athleticstandard::access::{self, Class};
use athleticstandard::import::{self, mapping, ImportOptions, SharedImport};
use athleticstandard::json::Value;
use athleticstandard::model::RecordType;
use athleticstandard::store::read::ListOptions;
use athleticstandard::store::Store;
use import_support::{new_store, repository_root, TempDir};

fn options() -> ImportOptions {
    ImportOptions { received_at: Some("2026-12-01T00:00:00.000Z".into()) }
}

fn exports(name: &str) -> PathBuf {
    repository_root().join("tests/fixtures/exports").join(name)
}

/// Import `path` with the route `ath import` would choose.
fn import_any(store: &mut Store, path: &Path) {
    let preview = import::preview(store, path, &options())
        .or_else(|_| import::preview_shared(store, path, SharedImport::Garmin, &options()))
        .or_else(|_| import::preview_shared(store, path, SharedImport::Strava, &options()))
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    preview.apply(store).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

fn import_mapped(store: &mut Store, path: &Path, name: &str) {
    let mapping = mapping::load_mapping(athleticstandard::assets::shipped_mapping(name).unwrap()).unwrap();
    let preview = import::preview_mapped(store, path, &mapping, &options())
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    preview.apply(store).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

/// Every name the store's records were created with, as `kind record_type name`,
/// with its class.
fn created_names(store: &Store) -> Vec<(String, Class)> {
    let records = store.list_records(&ListOptions { record_type: None, include_deleted: true, limit: 10_000 }).unwrap();
    let mut names = Vec::new();
    for record in records {
        let record_type = record.record_type();
        let data = record.data.to_value();
        let main = access::record_class(record_type, &data);
        match record_type {
            RecordType::ProviderSummary => {
                let name = data["summary_type"].as_str().unwrap().to_string();
                names.push((format!("provider_summary {name}"), main));
            }
            RecordType::ProviderScore => {
                let name = data["metric"].as_str().unwrap().to_string();
                names.push((format!("provider_score {name}"), main));
            }
            _ => {}
        }
        let mut summaries: Vec<&Value> =
            data.get("source_reported_summaries").and_then(Value::as_array).into_iter().flatten().collect();
        for segment in data.get("segments").and_then(Value::as_array).into_iter().flatten() {
            summaries.extend(segment.get("source_reported_summaries").and_then(Value::as_array).into_iter().flatten());
        }
        for summary in summaries {
            let name = summary["summary_type"].as_str().unwrap();
            names.push((
                format!("source summary {record_type} {name}"),
                access::source_summary_class(record_type, name, main),
            ));
        }
    }
    names
}

#[test]
fn every_name_an_importer_creates_has_a_category() {
    let mut unclassified = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut check = |store: &Store| {
        for (name, class) in created_names(store) {
            seen.insert(name.clone());
            if !matches!(class, Class::In(..)) {
                unclassified.insert(name);
            }
        }
    };
    for fixture in [
        "apple",
        "apple-file-reference",
        "apple-inline-route",
        "whoop",
        "oura",
        "oura-member-portal",
        "oura-membership",
        "oura-offset",
        "oura-portal",
        "oura-spo2",
        "strava",
    ] {
        let directory = TempDir::new();
        let mut store = new_store(directory.path());
        import_any(&mut store, &exports(fixture));
        check(&store);
    }
    for file in ["garmin/park-loop.json", "garmin/namespaced-hr.gpx", "garmin/synthetic-position.fit"] {
        let directory = TempDir::new();
        let mut store = new_store(directory.path());
        import_any(&mut store, &exports(file));
        check(&store);
    }
    for (file, mapping) in [
        ("open-wearables/page-raw.json", "open-wearables"),
        ("open-wearables/page-sleep.json", "open-wearables"),
        ("open-wearables/page-workouts.json", "open-wearables"),
        ("open-wearables/summaries.json", "open-wearables"),
        ("junction/summaries.json", "junction"),
    ] {
        let directory = TempDir::new();
        let mut store = new_store(directory.path());
        import_mapped(&mut store, &exports(file), mapping);
        check(&store);
    }
    // The live-connection readers, on their invented pages (D359).
    for page in connect_support::all_pages() {
        let label = format!("{} {}", page.provider, page.kind);
        let directory = TempDir::new();
        let mut store = new_store(directory.path());
        let preview = import::preview_page(&store, page, &options()).unwrap_or_else(|error| panic!("{label}: {error}"));
        preview.apply(&mut store).unwrap_or_else(|error| panic!("{label}: {error}"));
        check(&store);
    }
    assert!(!seen.is_empty(), "the importers created no names");
    assert!(
        unclassified.is_empty(),
        "these names have no category; add each to core/src/access/names.rs:\n{}",
        unclassified.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn every_shipped_mapping_line_that_creates_a_name_declares_its_category() {
    let files = athleticstandard::assets::mapping_files();
    assert!(!files.is_empty());
    for file in files {
        let name = &file.path;
        let mapping = mapping::load_mapping(std::str::from_utf8(file.bytes).unwrap())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        for section in &mapping.sections {
            for line in &section.lines {
                let creates = matches!(
                    line.target,
                    mapping::Target::Summary(_) | mapping::Target::Score(_) | mapping::Target::WorkoutSummary(..)
                );
                assert_eq!(
                    creates,
                    line.category.is_some(),
                    "{name}: {} -> {} {}",
                    line.their_field,
                    line.our_field,
                    if creates { "creates a name and needs `category`" } else { "creates no name" }
                );
            }
        }
    }
}

#[test]
fn a_mapping_category_must_agree_with_the_table() {
    let text = |category: &str| {
        format!(
            "```ath-mapping\nname: n\nroute: r\nwriter_field: source.provider\nvalue_basis: provider\n\n[timeseries]\ntime_field: at\ntype_field: kind\nvalue_field: reading\nunit_field: unit\nkind.stress: provider_score.garmin_stress_level score score scale 1-100 category {category}\n```"
        )
    };
    mapping::load_mapping(&text("daily_recovery")).unwrap();
    let refused = mapping::load_mapping(&text("location")).unwrap_err().to_string();
    assert!(refused.contains("is classified as daily_recovery, not location"), "{refused}");
    let unknown = mapping::load_mapping(&text("everything")).unwrap_err().to_string();
    assert!(unknown.contains("unknown category everything"), "{unknown}");
}

/// Issue 76, gap 5: WHOOP journal answers are personal notes (D341). A coach
/// with every category that is not private sees none of them.
#[test]
fn whoop_journal_answers_reach_no_coach_without_personal_notes() {
    use athleticstandard::access::{
        AccessDescription, AccessOperation, CategoryPermission, Filter, MemoryLookup, RecipientKind, SharingLevel,
        CATEGORIES,
    };
    let directory = TempDir::new();
    let mut store = new_store(directory.path());
    import_any(&mut store, &exports("whoop"));
    let records: Vec<Value> = store
        .list_records(&ListOptions { record_type: None, include_deleted: false, limit: 10_000 })
        .unwrap()
        .iter()
        .map(|record| record.to_value())
        .collect();
    let permissions = CATEGORIES
        .iter()
        .filter(|info| {
            [info.summary, info.detail].into_iter().flatten().all(|level| level != SharingLevel::Private)
                && info.level_for(info.top_level()) != Some(SharingLevel::NeverShared)
                && info.category != access::Category::DataFreshness
        })
        .map(|info| CategoryPermission {
            category: info.category,
            detail: info.top_level(),
            operations: vec![AccessOperation::Read],
            window_start: None,
            window_end: None,
            ends_at: None,
        })
        .collect();
    let coach = AccessDescription {
        recipient_kind: RecipientKind::Person,
        permissions,
        ends_at: None,
        full: None,
        author_id: None,
    };
    let lookup = MemoryLookup::new(records.iter().cloned());
    let filter = Filter::new(&coach, "2026-12-01T00:00:00.000Z", &lookup);
    let shown: Vec<Value> = records.iter().filter_map(|record| filter.record(record)).collect();
    assert!(!shown.is_empty(), "the coach sees the workouts and recovery");
    let text = Value::Array(shown).to_string();
    for words in ["alcoholic", "two beers", "breathwork", "ten minutes", "stretching", "unwell"] {
        assert!(!text.contains(words), "journal text {words:?} reached the coach");
    }
    let everything: Vec<Value> = records
        .iter()
        .filter_map(|record| {
            Filter::new(&AccessDescription::full(), "2026-12-01T00:00:00.000Z", &lookup).record(record)
        })
        .collect();
    assert!(Value::Array(everything).to_string().contains("two beers"), "the owner sees the journal");
}
