//! The pages each provider's data arrives in.
//!
//! A pull reads one kind of data at a time, one window at a time. Each window
//! becomes one [`Page`]: the provider's items as JSON, any files downloaded
//! for them, and fixed sentences about what could not be read. The caller
//! turns each page into records with one preview and one write, then drops
//! it (D354). No page is kept.
//!
//! The request shapes follow each provider's documentation and the field
//! tables adapted from Open Wearables (MIT); see `NOTICE.md`.

use chrono::{Days, NaiveDate, NaiveTime};
use serde_json::{json, Value};

use crate::error::ConnectError;
use crate::http::{self, encode};
use crate::providers::{self as table, DataKind, ProviderId};
use crate::session::Session;
use crate::window::{self, Window};
use crate::Result;

/// A file downloaded for one item, such as a Garmin activity's FIT file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedFile {
    /// The provider's ID of the item the file belongs to.
    pub item_id: String,
    pub bytes: Vec<u8>,
}

/// One window of one kind of data, as the provider sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub provider: ProviderId,
    /// The data kind's name, such as `sleep`.
    pub kind: &'static str,
    pub window: Window,
    pub items: Vec<Value>,
    pub files: Vec<DownloadedFile>,
    /// Fixed sentences about items that could not be read in full.
    pub notes: Vec<String>,
}

impl Page {
    pub fn new(provider: ProviderId, kind: &'static str, window: Window) -> Page {
        Page { provider, kind, window, items: Vec::new(), files: Vec::new(), notes: Vec::new() }
    }

    /// The downloaded file for an item.
    pub fn file(&self, item_id: &str) -> Option<&[u8]> {
        self.files.iter().find(|file| file.item_id == item_id).map(|file| file.bytes.as_slice())
    }
}

/// What one kind of data left unread: days that failed with a server error.
pub type Failed = Vec<(Window, ConnectError)>;

/// The most pages one list is followed for, so a provider that keeps
/// answering with more cannot keep a run going for ever.
pub const MAX_PAGES: usize = 200;

/// Read one kind of data for `range` and hand each page to `each`.
/// `asked_from` is true when the athlete named the first day.
pub fn fetch(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    asked_from: bool,
    each: &mut dyn FnMut(Page) -> Result<()>,
) -> Result<Failed> {
    let provider = session.connection.id;
    match provider {
        ProviderId::Garmin => garmin(session, kind, range, each),
        ProviderId::Polar => polar(session, kind, range, asked_from, each),
        ProviderId::Whoop => whoop(session, kind, range, each),
        ProviderId::Withings => withings(session, kind, range, each),
        ProviderId::Ultrahuman => per_day(session, kind, range, each, &|date| {
            let value = session.get_json(&format!("/user_data/metrics?date={date}"), "the day's metrics")?;
            Ok(Some(
                json!({ "date": date, "metrics": value.pointer("/data/metric_data").cloned().unwrap_or(Value::Null) }),
            ))
        }),
        ProviderId::Google => google(session, kind, range, each),
    }
}

fn date_text(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// Days read one request each, gathered into pages of the kind's window. A
/// day that fails with a server error is skipped and reported.
fn per_day(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    each: &mut dyn FnMut(Page) -> Result<()>,
    read: &dyn Fn(&str) -> Result<Option<Value>>,
) -> Result<Failed> {
    let mut failed = Vec::new();
    for window in window::windows(range.from, range.to, kind.window_days) {
        let mut page = Page::new(session.connection.id, kind.name, window);
        for date in window.dates() {
            match read(&date_text(date)) {
                Ok(Some(value)) if !value.is_null() => page.items.push(value),
                Ok(_) => {}
                Err(error) if error.is_server_error() => failed.push((Window::new(date, date), error)),
                Err(error) => return Err(error),
            }
        }
        each(page)?;
    }
    Ok(failed)
}

/// Windows read one request (or one list) each. A window that fails with a
/// server error is split down to one day.
fn per_window(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    each: &mut dyn FnMut(Page) -> Result<()>,
    read: &dyn Fn(Window, &mut Page) -> Result<()>,
) -> Result<Failed> {
    let mut failed = Vec::new();
    for outer in window::windows(range.from, range.to, kind.window_days) {
        let mut read_one = |window: Window| -> Result<Page> {
            let mut page = Page::new(session.connection.id, kind.name, window);
            read(window, &mut page)?;
            Ok(page)
        };
        let mut keep = |_: Window, page: Page| each(page);
        failed.extend(window::read_splitting(outer, &mut read_one, &mut keep)?);
    }
    Ok(failed)
}

// ---- Garmin ----------------------------------------------------------------

fn garmin(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    each: &mut dyn FnMut(Page) -> Result<()>,
) -> Result<Failed> {
    match kind.name {
        "daily" => per_day(session, kind, range, each, &|date| {
            session
                .get_json(&format!("{}?calendarDate={date}", table::GARMIN_DAILY_PATH), "the daily summary")
                .map(Some)
        }),
        "sleep" => per_day(session, kind, range, each, &|date| {
            session
                .get_json(
                    &format!("{}?date={date}&nonSleepBufferMinutes=60", table::GARMIN_SLEEP_PATH),
                    "the night's sleep",
                )
                .map(Some)
        }),
        "stress" => per_day(session, kind, range, each, &|date| {
            session.get_json(&format!("{}/{date}", table::GARMIN_STRESS_PATH), "the day's stress").map(Some)
        }),
        "hrv" => per_day(session, kind, range, each, &|date| {
            let value = session.get_json(&format!("{}/{date}", table::GARMIN_HRV_PATH), "the night's HRV")?;
            Ok(Some(if value.is_object() { with_field(value, "requestedDate", json!(date)) } else { value }))
        }),
        "activities" => per_window(session, kind, range, each, &|window, page| {
            let (from, to) = window.texts();
            let mut start = 0;
            for _ in 0..MAX_PAGES {
                let path = format!(
                    "{}?startDate={from}&endDate={to}&start={start}&limit={}",
                    table::GARMIN_ACTIVITIES_PATH,
                    table::GARMIN_ACTIVITY_PAGE
                );
                let list = session.get_json(&path, "the activity list")?;
                let items = list.as_array().cloned().unwrap_or_default();
                let count = items.len();
                for item in items {
                    let id = item.get("activityId").map(id_text).unwrap_or_default();
                    if !id.is_empty() {
                        match session
                            .download(&format!("{}/{}", table::GARMIN_FIT_PATH, encode(&id)), "an activity's FIT file")
                        {
                            Ok(bytes) if !bytes.is_empty() => {
                                page.files.push(crate::DownloadedFile { item_id: id, bytes })
                            }
                            Ok(_) => {}
                            Err(error) if error.stops_provider() => return Err(error),
                            Err(error) => page.notes.push(format!("activity {id}: its FIT file was not read: {error}")),
                        }
                    }
                    page.items.push(item);
                }
                if count < table::GARMIN_ACTIVITY_PAGE {
                    return Ok(());
                }
                start += count;
            }
            Err(ConnectError::Unreadable { provider: session.connection.label, what: "the activity list".into() })
        }),
        _ => Ok(Vec::new()),
    }
}

/// An ID as text: a string as written, a number as written.
pub fn id_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn with_field(mut value: Value, name: &str, field: Value) -> Value {
    if let Value::Object(map) = &mut value {
        map.insert(name.to_string(), field);
    }
    value
}

// ---- Polar -----------------------------------------------------------------

/// The local date of a Polar time such as `2026-08-09T07:00:00`.
fn local_date(text: Option<&str>) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text?.get(..10)?, "%Y-%m-%d").ok()
}

fn polar(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    asked_from: bool,
    each: &mut dyn FnMut(Page) -> Result<()>,
) -> Result<Failed> {
    let in_range = |date: Option<NaiveDate>| date.is_some_and(|date| range.from <= date && date <= range.to);
    let provider = session.connection.id;
    match kind.name {
        "exercises" => {
            // Polar serves the last 30 days at once, with no date filter.
            let list = session.get_json("/v3/exercises?samples=true&zones=true&route=true", "the exercise list")?;
            let mut page = Page::new(provider, kind.name, range);
            page.items = array(list)
                .into_iter()
                .filter(|item| in_range(local_date(item.get("start_time").and_then(Value::as_str))))
                .collect();
            each(page)?;
            Ok(Vec::new())
        }
        "sleep" => {
            // Nights appear in the list after the watch syncs, often after
            // their date left the window, so every listed night up to the
            // last day is read unless the athlete named the first day.
            let available = session.get_json("/v3/users/sleep/available", "the list of nights")?;
            let mut dates: Vec<NaiveDate> = available
                .get("available")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|night| local_date(night.get("date").and_then(Value::as_str)))
                .filter(|date| *date <= range.to && (!asked_from || *date >= range.from))
                .collect();
            dates.sort();
            dates.dedup();
            let mut page = Page::new(provider, kind.name, range);
            let mut failed = Vec::new();
            for date in dates {
                match session.get_json(&format!("/v3/users/sleep/{}", date_text(date)), "a night's sleep") {
                    Ok(value) if !value.is_null() => page.items.push(value),
                    Ok(_) => {}
                    Err(error) if error.is_server_error() => failed.push((Window::new(date, date), error)),
                    Err(error) => return Err(error),
                }
            }
            each(page)?;
            Ok(failed)
        }
        "nightly_recharge" => {
            let value = session.get_json("/v3/users/nightly-recharge", "Nightly Recharge")?;
            let mut page = Page::new(provider, kind.name, range);
            page.items = value
                .get("recharges")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|item| in_range(local_date(item.get("date").and_then(Value::as_str))))
                .cloned()
                .collect();
            each(page)?;
            Ok(Vec::new())
        }
        "activity" => per_window(session, kind, range, each, &|window, page| {
            let (from, to) = window.texts();
            let path = format!(
                "/v3/users/activities?from={from}&to={to}&steps=true&activity_zones=true&inactivity_stamps=false"
            );
            page.items = array(session.get_json(&path, "daily activity")?);
            Ok(())
        }),
        "cardio_load" => per_window(session, kind, range, each, &|window, page| {
            let (from, to) = window.texts();
            page.items =
                array(session.get_json(&format!("/v3/users/cardio-load/date?from={from}&to={to}"), "cardio load")?);
            Ok(())
        }),
        "physical_info" => {
            let value = session.get_json("/v3/users/physical-info", "the physical settings")?;
            let mut page = Page::new(provider, kind.name, range);
            if value.is_object() {
                page.items.push(value);
            }
            each(page)?;
            Ok(Vec::new())
        }
        _ => Ok(Vec::new()),
    }
}

fn array(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

// ---- WHOOP -----------------------------------------------------------------

/// Follow a WHOOP list through its `next_token`.
fn whoop_list(session: &Session<'_>, path: &str, window: Window, what: &str) -> Result<Vec<Value>> {
    let start = format!("{}T00:00:00.000Z", date_text(window.from));
    let end = format!("{}T00:00:00.000Z", date_text(window.to.checked_add_days(Days::new(1)).unwrap_or(window.to)));
    let mut items = Vec::new();
    let mut token: Option<String> = None;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..MAX_PAGES {
        let mut query = vec![("start", start.as_str()), ("end", end.as_str()), ("limit", "25")];
        if let Some(token) = &token {
            query.push(("nextToken", token.as_str()));
        }
        let value = session.get_json(&format!("{path}?{}", http::query(&query)), what)?;
        items.extend(value.get("records").and_then(Value::as_array).cloned().unwrap_or_default());
        match value.get("next_token").and_then(Value::as_str).filter(|token| !token.is_empty()) {
            Some(next) if seen.insert(next.to_string()) => token = Some(next.to_string()),
            Some(_) => return Err(ConnectError::Unreadable { provider: session.connection.label, what: what.into() }),
            None => return Ok(items),
        }
    }
    Err(ConnectError::Unreadable { provider: session.connection.label, what: what.into() })
}

fn whoop(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    each: &mut dyn FnMut(Page) -> Result<()>,
) -> Result<Failed> {
    let path = match kind.name {
        "cycles" => "/v2/cycle",
        "recovery" => "/v2/recovery",
        "sleep" => "/v2/activity/sleep",
        "workouts" => "/v2/activity/workout",
        "body" => {
            let value = session.get_json("/v2/user/measurement/body", "the body measurements")?;
            let mut page = Page::new(session.connection.id, kind.name, range);
            if value.is_object() {
                page.items.push(value);
            }
            each(page)?;
            return Ok(Vec::new());
        }
        _ => return Ok(Vec::new()),
    };
    per_window(session, kind, range, each, &|window, page| {
        page.items = whoop_list(session, path, window, kind.description)?;
        Ok(())
    })
}

// ---- Withings --------------------------------------------------------------

/// Withings measure types `ath` reads (`getmeas`).
pub const WITHINGS_MEASURE_TYPES: &str = "1,4,5,6,8,9,10,11,54,71,73,76,77,88,91,123";

fn epoch(date: NaiveDate) -> i64 {
    date.and_time(NaiveTime::MIN).and_utc().timestamp()
}

/// Follow a Withings list through `more` and `offset`, gathering `field`.
fn withings_list(
    session: &Session<'_>,
    path: &str,
    form: Vec<(&'static str, String)>,
    field: &str,
    what: &str,
) -> Result<Vec<Value>> {
    let mut items = Vec::new();
    let mut offset: Option<i64> = None;
    for _ in 0..MAX_PAGES {
        let mut request = form.clone();
        if let Some(offset) = offset {
            request.push(("offset", offset.to_string()));
        }
        let value = session.post_form(path, &request, what)?;
        let body = value.get("body").cloned().unwrap_or(Value::Null);
        items.extend(body.get(field).and_then(Value::as_array).cloned().unwrap_or_default());
        let more =
            matches!(body.get("more"), Some(Value::Bool(true))) || body.get("more").and_then(Value::as_i64) == Some(1);
        if !more {
            return Ok(items);
        }
        let next = body.get("offset").and_then(Value::as_i64);
        if next.is_none() || next == offset {
            return Err(ConnectError::Unreadable { provider: session.connection.label, what: what.into() });
        }
        offset = next;
    }
    Err(ConnectError::Unreadable { provider: session.connection.label, what: what.into() })
}

fn withings(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    each: &mut dyn FnMut(Page) -> Result<()>,
) -> Result<Failed> {
    let ymd = |window: Window| {
        // Days are widened by one each way, as a day's activity is published
        // under the athlete's own calendar day.
        let from = window.from.checked_sub_days(Days::new(1)).unwrap_or(window.from);
        let to = window.to.checked_add_days(Days::new(1)).unwrap_or(window.to);
        (date_text(from), date_text(to))
    };
    match kind.name {
        "measures" => per_window(session, kind, range, each, &|window, page| {
            let end = window.to.checked_add_days(Days::new(1)).unwrap_or(window.to);
            page.items = withings_list(
                session,
                "/measure",
                vec![
                    ("action", "getmeas".into()),
                    ("meastypes", WITHINGS_MEASURE_TYPES.into()),
                    ("category", "1".into()),
                    ("startdate", epoch(window.from).to_string()),
                    ("enddate", epoch(end).to_string()),
                ],
                "measuregrps",
                "body measures",
            )?;
            Ok(())
        }),
        "activity" => per_window(session, kind, range, each, &|window, page| {
            let (from, to) = ymd(window);
            page.items = withings_list(
                session,
                "/v2/measure",
                vec![
                    ("action", "getactivity".into()),
                    ("startdateymd", from),
                    ("enddateymd", to),
                    (
                        "data_fields",
                        "steps,distance,elevation,calories,totalcalories,active,hr_average,hr_min,hr_max".into(),
                    ),
                ],
                "activities",
                "daily activity",
            )?;
            Ok(())
        }),
        "sleep" => per_window(session, kind, range, each, &|window, page| {
            let (from, to) = ymd(window);
            page.items = withings_list(
                session,
                "/v2/sleep",
                vec![
                    ("action", "getsummary".into()),
                    ("startdateymd", from),
                    ("enddateymd", to),
                    (
                        "data_fields",
                        "total_timeinbed,total_sleep_time,asleepduration,deepsleepduration,lightsleepduration,remsleepduration,wakeupduration,wakeupcount,sleep_efficiency,sleep_score,hr_average,hr_min,rr_average,sleep_latency".into(),
                    ),
                ],
                "series",
                "sleep summaries",
            )?;
            Ok(())
        }),
        "sleep_hrv" => per_day(session, kind, range, each, &|date| {
            let day = NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .map_err(|_| ConnectError::Unreadable { provider: session.connection.label, what: "a date".into() })?;
            let start = epoch(day);
            let value = session.post_form(
                "/v2/sleep",
                &[
                    ("action", "get".into()),
                    ("startdate", start.to_string()),
                    ("enddate", (start + 86_400).to_string()),
                    ("data_fields", "rmssd,sdnn_1".into()),
                ],
                "overnight HRV",
            )?;
            Ok(value.pointer("/body/series").map(|series| json!({ "date": date, "series": series })))
        }),
        "workouts" => per_window(session, kind, range, each, &|window, page| {
            let (from, to) = ymd(window);
            page.items = withings_list(
                session,
                "/v2/measure",
                vec![
                    ("action", "getworkouts".into()),
                    ("startdateymd", from),
                    ("enddateymd", to),
                    ("data_fields", "calories,steps,distance,elevation,hr_average,hr_min,hr_max".into()),
                ],
                "series",
                "workouts",
            )?;
            Ok(())
        }),
        _ => Ok(Vec::new()),
    }
}

// ---- Google Health ---------------------------------------------------------

fn civil_date(date: NaiveDate) -> Value {
    use chrono::Datelike;
    json!({ "date": { "year": date.year(), "month": date.month(), "day": date.day() } })
}

/// Follow a Google list through `nextPageToken`. A repeated token is an error.
fn google_list(session: &Session<'_>, data_type: &str, filter: &str, page_size: u32, what: &str) -> Result<Vec<Value>> {
    let mut items = Vec::new();
    let mut token: Option<String> = None;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..MAX_PAGES {
        let size = page_size.to_string();
        let mut query = vec![("pageSize", size.as_str()), ("filter", filter)];
        if let Some(token) = &token {
            query.push(("pageToken", token.as_str()));
        }
        let path = format!("/v4/users/me/dataTypes/{data_type}/dataPoints?{}", http::query(&query));
        let value = session.get_json(&path, what)?;
        if !value.is_null() && !value.is_object() {
            return Err(ConnectError::Unreadable { provider: session.connection.label, what: what.into() });
        }
        items.extend(value.get("dataPoints").and_then(Value::as_array).cloned().unwrap_or_default());
        match value.get("nextPageToken").and_then(Value::as_str).filter(|token| !token.is_empty()) {
            Some(next) if seen.insert(next.to_string()) => token = Some(next.to_string()),
            Some(_) => return Err(ConnectError::Unreadable { provider: session.connection.label, what: what.into() }),
            None => return Ok(items),
        }
    }
    Err(ConnectError::Unreadable { provider: session.connection.label, what: what.into() })
}

/// The AIP-160 filter that bounds a list to a window.
fn google_filter(data_type: &str, shape: &str, window: Window) -> String {
    let field = data_type.replace('-', "_");
    let next = window.to.checked_add_days(Days::new(1)).unwrap_or(window.to);
    match shape {
        "date" => {
            let low = window.from.checked_sub_days(Days::new(1)).unwrap_or(window.from);
            format!("{field}.date >= \"{}\" AND {field}.date < \"{}\"", date_text(low), date_text(next))
        }
        "sample" => format!(
            "{field}.sample_time.physical_time >= \"{}T00:00:00Z\" AND {field}.sample_time.physical_time < \"{}T00:00:00Z\"",
            date_text(window.from),
            date_text(next)
        ),
        "sleep" => format!(
            "sleep.interval.end_time >= \"{}T00:00:00Z\" AND sleep.interval.end_time < \"{}T00:00:00Z\"",
            date_text(window.from),
            date_text(next)
        ),
        _ => {
            let low = window.from.checked_sub_days(Days::new(1)).unwrap_or(window.from);
            let high = next.checked_add_days(Days::new(1)).unwrap_or(next);
            format!(
                "{field}.interval.civil_start_time >= \"{}\" AND {field}.interval.civil_start_time < \"{}\"",
                date_text(low),
                date_text(high)
            )
        }
    }
}

fn google(
    session: &Session<'_>,
    kind: &'static DataKind,
    range: Window,
    each: &mut dyn FnMut(Page) -> Result<()>,
) -> Result<Failed> {
    let lists: &[(&str, &str, u32)] = match kind.name {
        "daily_heart" => &[("daily-resting-heart-rate", "date", 1000), ("daily-heart-rate-variability", "date", 1000)],
        "hrv" => &[("heart-rate-variability", "sample", 1000)],
        "vitals" => &[
            ("daily-respiratory-rate", "date", 1000),
            ("daily-oxygen-saturation", "date", 1000),
            ("daily-sleep-temperature-derivations", "date", 1000),
            ("vo2-max", "sample", 1000),
        ],
        "body" => &[("weight", "sample", 1000), ("body-fat", "sample", 1000)],
        "sleep" => &[("sleep", "sleep", 25)],
        "exercise" => &[("exercise", "interval", 25)],
        "daily_activity" => {
            // Daily roll-ups by civil day. Google's windowed roll-ups shift
            // with the request, so they are not used.
            return per_window(session, kind, range, each, &|window, page| {
                let next = window.to.checked_add_days(Days::new(1)).unwrap_or(window.to);
                for data_type in ["steps", "distance"] {
                    let body = json!({
                        "range": { "start": civil_date(window.from), "end": civil_date(next) },
                        "windowSizeDays": 1,
                    });
                    let value = session.post_json(
                        &format!("/v4/users/me/dataTypes/{data_type}/dataPoints:dailyRollUp"),
                        &body,
                        "daily totals",
                    )?;
                    for point in value.get("rollupDataPoints").and_then(Value::as_array).into_iter().flatten() {
                        page.items.push(with_field(point.clone(), "dataType", json!(data_type)));
                    }
                }
                Ok(())
            });
        }
        _ => return Ok(Vec::new()),
    };
    per_window(session, kind, range, each, &|window, page| {
        for (data_type, shape, size) in lists {
            let filter = google_filter(data_type, shape, window);
            for point in google_list(session, data_type, &filter, *size, kind.description)? {
                page.items.push(with_field(point, "dataType", json!(data_type)));
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_filters_bound_each_time_shape() {
        let day = |text| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
        let window = Window::new(day("2026-08-01"), day("2026-08-02"));
        assert_eq!(
            google_filter("daily-resting-heart-rate", "date", window),
            "daily_resting_heart_rate.date >= \"2026-07-31\" AND daily_resting_heart_rate.date < \"2026-08-03\""
        );
        assert_eq!(
            google_filter("weight", "sample", window),
            "weight.sample_time.physical_time >= \"2026-08-01T00:00:00Z\" AND weight.sample_time.physical_time < \"2026-08-03T00:00:00Z\""
        );
        assert!(google_filter("exercise", "interval", window)
            .starts_with("exercise.interval.civil_start_time >= \"2026-07-31\""));
    }
}
