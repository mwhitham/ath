//! Provider imports: detection, reading, matching, preview, and write.
//!
//! See `README.md` in this directory for how a provider reader plugs in.
//!
//! - `detect` chooses the `ath import` route and recognizes provider exports.
//! - `input` reads folders, files, and zip archives within `input_policy`.
//! - `candidate` defines what a reader emits and the receipts all routes share.
//! - `provider` owns the one operation: stage, match, preview, and apply.
//! - `staging` holds the plan in a private temporary SQLite file.
//! - `csv`, `units`, `instant`, and `collate` are shared reading rules.
//! - `whoop` is the WHOOP reader, and `oura` the Oura reader.
//! - `garmin`, `fit`, `fit_workout`, and `strava` read Garmin and Strava files and the
//!   Garmin pull's responses. `shared` holds what they share with `mapping`,
//!   which reads a JSON file through a mapping file.
//! - `apple` is the Apple Health reader, with its routes, ECGs, and HRV.
//! - `route_recording` turns every reader's GPS route into position, altitude,
//!   speed, and distance recordings, with splits and climbing (D349–D351).
//! - `connector` and `<provider>_api` read the pages a live provider
//!   connection fetched: Garmin, Polar, WHOOP, Withings, Ultrahuman, and
//!   Google Health (D357, D358).

pub mod apple;
pub mod candidate;
pub mod collate;
pub mod connector;
pub mod csv;
pub mod detect;
pub mod fit;
pub mod fit_workout;
pub mod garmin;
pub mod garmin_api;
pub mod google_api;
pub mod input;
pub mod instant;
pub mod labels;
pub mod mapping;
pub mod oura;
pub mod polar_api;
pub mod provider;
pub mod route_recording;
mod rules;
pub mod shared;
mod staging;
pub mod strava;
pub mod ultrahuman_api;
pub mod units;
pub mod whoop;
pub mod whoop_api;
pub mod withings_api;

use std::path::Path;

use crate::error::Result;
use crate::store::Store;

pub use candidate::{Candidate, KeyPart, MatchKey, Section};
pub use detect::{classify, detect_export, DetectedExport, ExportFormat, ImportRoute, SharedImport};
pub use garmin::PersonalDay;
pub use mapping::Mapping;
pub use provider::{
    preview, preview_export, preview_route, CandidateSink, ImportConflict, ImportOptions, KeyedPolicy, MatchPolicy,
    PlannedRecordRef, ProviderImportResult, ProviderPreview, ProviderReader, ReportKind, Route, RouteReader,
    RouteReport, Skipped,
};
pub use staging::{Action, PlannedRecord};

/// Preview a Garmin or Strava file, folder, or archive (`ath import`).
pub fn preview_shared(
    store: &Store,
    path: &Path,
    kind: SharedImport,
    options: &ImportOptions,
) -> Result<ProviderPreview> {
    match kind {
        SharedImport::Garmin => preview_route(store, &garmin::GarminReader::new(path), options),
        SharedImport::Strava => preview_route(store, &strava::StravaReader::new(path), options),
    }
}

/// Preview a JSON file read through a checked mapping (`ath import --mapping`).
pub fn preview_mapped(
    store: &Store,
    input: &Path,
    mapping: &Mapping,
    options: &ImportOptions,
) -> Result<ProviderPreview> {
    preview_route(store, &mapping::MappedReader::new(mapping.clone(), input), options)
}

/// Preview one page a live provider connection fetched (`ath pull
/// <provider>`). Each page is one preview and one write (D357).
pub fn preview_page(
    store: &Store,
    page: athleticstandard_connect::Page,
    options: &ImportOptions,
) -> Result<ProviderPreview> {
    use athleticstandard_connect::ProviderId;
    match page.provider {
        ProviderId::Garmin => preview_route(store, &garmin_api::GarminApiReader { page }, options),
        ProviderId::Polar => preview_route(store, &polar_api::PolarApiReader { page }, options),
        ProviderId::Whoop => preview_route(store, &whoop_api::WhoopApiReader { page }, options),
        ProviderId::Withings => preview_route(store, &withings_api::WithingsApiReader { page }, options),
        ProviderId::Ultrahuman => preview_route(store, &ultrahuman_api::UltrahumanApiReader { page }, options),
        ProviderId::Google => preview_route(store, &google_api::GoogleApiReader { page }, options),
    }
}

/// Preview one day the Garmin personal connection returned (`ath pull garmin`).
/// `crate::runtime::garmin_pull::fetch_day` reads the day; no database lock
/// is held while it waits for the network.
pub fn preview_pull(store: &Store, day: PersonalDay, options: &ImportOptions) -> Result<ProviderPreview> {
    preview_route(store, &garmin::PersonalReader { day }, options)
}
