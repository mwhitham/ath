//! Calendar views on a database: the profile's saved timezone, and the
//! ranges and cut-offs that need it.
//!
//! The calendar rules themselves live in the core, so phones use the same
//! ones (D312). This module re-exports them.

use rusqlite::{Connection, OptionalExtension};

pub use athleticstandard_core::calendar::*;

use crate::error::{Error, Result};
use crate::model::time;
use crate::store::Store;

/// The athlete profile's default timezone, when one is saved.
pub(crate) fn saved_time_zone(connection: &Connection) -> Result<Option<String>> {
    let value: Option<Option<String>> = connection
        .query_row(
            "SELECT athlete_profile.default_time_zone
             FROM athlete_profile
             JOIN records ON records.record_id = athlete_profile.record_id
             WHERE records.is_deleted = 0",
            [],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.flatten())
}

/// Turn calendar-day bounds into UTC instants. A calendar day uses the given
/// timezone, else the profile's. Exact instants must use the stored UTC form.
pub fn resolve_calendar_range(store: &Store, request: &CalendarRangeRequest) -> Result<InstantRange> {
    resolve_calendar_range_in(store.connection(), request)
}

/// `resolve_calendar_range` on the connection a calculation already reads.
pub(crate) fn resolve_calendar_range_in(
    connection: &Connection,
    request: &CalendarRangeRequest,
) -> Result<InstantRange> {
    resolve_calendar_range_with(request, || saved_time_zone(connection))
}

/// Resolve `--as-of`: now, an exact UTC instant, or the last millisecond of a
/// calendar day in the given or saved timezone.
pub fn resolve_as_of_time(
    store: &Store,
    value: Option<&str>,
    explicit_time_zone: Option<&str>,
    now: impl FnOnce() -> String,
) -> Result<AsOfTime> {
    let Some(value) = value else {
        return Ok(AsOfTime { as_of: now(), time_zone: None });
    };
    if !looks_like_calendar_date(value) {
        return Ok(AsOfTime { as_of: parse_utc_timestamp(value)?, time_zone: None });
    }
    let time_zone = match explicit_time_zone {
        Some(zone) => Some(zone.to_string()),
        None => saved_time_zone(store.connection())?,
    };
    let Some(time_zone) = time_zone else {
        return Err(Error::other(
            "a calendar --as-of date needs --timezone <IANA name> or a default timezone in the athlete profile",
        ));
    };
    let next = start_of_date_in_zone(&next_calendar_date(value)?, &time_zone)?;
    let as_of = time::format_utc_millis(time::parse_utc_timestamp(&next).unwrap_or_default() - 1);
    Ok(AsOfTime { as_of, time_zone: Some(time_zone) })
}
