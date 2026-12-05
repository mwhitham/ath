//! Invented provider pages for the live-connection readers. Each fixture in
//! `tests/fixtures/exports/connect/<provider>/<kind>.json` is one page as a
//! provider connection would fetch it. Garmin activities named in
//! `fit_files` get an invented FIT file, zipped as Garmin sends it.
#![allow(dead_code)]

#[path = "../fit_support/mod.rs"]
mod fit_support;

use std::io::Write;
use std::path::PathBuf;

use athleticstandard_connect::window::Window;
use athleticstandard_connect::{DownloadedFile, Page, ProviderId};
use fit_support::{fit_time, semicircles, FitWriter, V};

/// The fixture folder.
pub fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/exports/connect")
}

/// One invented page.
pub fn page(provider: &str, kind: &str) -> Page {
    let path = folder().join(provider).join(format!("{kind}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let id = ProviderId::from_name(value["provider"].as_str().unwrap()).unwrap();
    let kind = id.connection().kind(value["kind"].as_str().unwrap()).unwrap().name;
    let day =
        |index: usize| chrono::NaiveDate::parse_from_str(value["window"][index].as_str().unwrap(), "%Y-%m-%d").unwrap();
    let mut page = Page::new(id, kind, Window::new(day(0), day(1)));
    page.items = value["items"].as_array().cloned().unwrap_or_default();
    for item_id in value["fit_files"].as_array().into_iter().flatten() {
        let item_id = item_id.as_str().unwrap().to_string();
        page.files
            .push(DownloadedFile { bytes: zipped(&format!("{item_id}_ACTIVITY.fit"), &invented_ride()), item_id });
    }
    page
}

/// Every invented page, in provider and file order.
pub fn all_pages() -> Vec<Page> {
    let mut pages = Vec::new();
    for id in ProviderId::ALL {
        let mut names: Vec<String> = std::fs::read_dir(folder().join(id.as_str()))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".json"))
            .collect();
        names.sort();
        for name in names {
            pages.push(page(id.as_str(), name.trim_end_matches(".json")));
        }
    }
    pages
}

/// Bytes in a zip archive with one entry, as Garmin sends an activity.
pub fn zipped(name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut cursor);
    zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(bytes).unwrap();
    zip.finish().unwrap();
    cursor.into_inner()
}

/// The start of the invented ride, as Garmin's activity list has it.
pub const RIDE_START: &str = "2026-08-09T13:00:00Z";

/// An invented 10-second road ride with positions, heart rate, power,
/// cadence, speed, distance, and altitude, and the device's zone settings:
/// threshold power 250 W and maximum heart rate 188.
pub fn invented_ride() -> Vec<u8> {
    let t0 = fit_time(RIDE_START);
    let mut fit = FitWriter::new();
    fit.message(0, &[(0, V::Enum(4)), (1, V::U16(1)), (2, V::U16(3121)), (4, V::U32(t0))]);
    fit.message(7, &[(3, V::U16(250)), (2, V::U8(168)), (1, V::U8(188)), (5, V::Enum(3)), (7, V::Enum(1))]);
    for second in 0..10u32 {
        fit.message(
            20,
            &[
                (253, V::U32(t0 + second)),
                (0, V::S32(semicircles(46.5 + f64::from(second) * 1e-4))),
                (1, V::S32(semicircles(7.25 + f64::from(second) * 2e-4))),
                (3, V::U8(140 + second as u8)),
                (7, V::U16(200 + second as u16)),
                (4, V::U8(88)),
                (73, V::U32(8_000 + second * 10)),
                (5, V::U32(second * 800)),
                (78, V::U32(2_600 + second * 5)),
            ],
        );
    }
    fit.message(
        18,
        &[
            (253, V::U32(t0 + 9)),
            (2, V::U32(t0)),
            (5, V::Enum(2)),
            (6, V::Enum(7)),
            (7, V::U32(10_000)),
            (8, V::U32(10_000)),
            (9, V::U32(7_200)),
            (20, V::U16(205)),
            (21, V::U16(209)),
        ],
    );
    fit.finish()
}
