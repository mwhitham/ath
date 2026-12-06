//! Where a pull starts (spec 3.2.0 section 6.2).
//!
//! The first pull reads 90 days, capped by the provider's own limit: Polar
//! serves 30 days of exercises and 28 days of sleep. Each later pull starts
//! at the newest stored record of that source and kind of data, less a
//! look-back of 3 days, which catches late nights and re-scored sleep. No
//! position is saved between runs; the match keys make a second read of the
//! same record safe (D97, D181, D182).

use chrono::{Days, NaiveDate};

use crate::providers::{DataKind, FIRST_PULL_DAYS, LOOK_BACK_DAYS};
use crate::window::Window;

/// The days one kind of data is read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub window: Window,
    /// True when the athlete asked for days the provider no longer serves,
    /// so the start was moved forward.
    pub capped: bool,
}

/// The range to read for one kind of data.
///
/// - `from` and `to` are the days the athlete asked for, if any.
/// - `newest` is the day of the newest stored record of this kind.
pub fn range(
    kind: &DataKind,
    today: NaiveDate,
    newest: Option<NaiveDate>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
) -> Option<Range> {
    let back = |days: u32| today.checked_sub_days(Days::new(u64::from(days.max(1)) - 1)).unwrap_or(today);
    let oldest_served = kind.history_days.map(back);
    let start = match (from, newest) {
        (Some(from), _) => from,
        (None, Some(newest)) => newest.checked_sub_days(Days::new(u64::from(LOOK_BACK_DAYS))).unwrap_or(newest),
        (None, None) => back(FIRST_PULL_DAYS),
    };
    let (start, capped) = match oldest_served {
        Some(oldest) if start < oldest => (oldest, from.is_some()),
        _ => (start, false),
    };
    let end = to.unwrap_or(today).min(today);
    (start <= end).then(|| Range { window: Window::new(start, end), capped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{GARMIN, POLAR};

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn the_first_pull_reads_90_days_capped_by_the_provider() {
        let today = day("2026-12-01");
        let garmin = range(GARMIN.kind("daily").unwrap(), today, None, None, None).unwrap();
        assert_eq!(garmin.window.texts(), ("2026-09-03".into(), "2026-12-01".into()));
        assert_eq!(garmin.window.days(), 90);
        let polar = range(POLAR.kind("exercises").unwrap(), today, None, None, None).unwrap();
        assert_eq!(polar.window.days(), 30);
        let sleep = range(POLAR.kind("sleep").unwrap(), today, None, None, None).unwrap();
        assert_eq!(sleep.window.days(), 28);
    }

    #[test]
    fn a_later_pull_looks_back_three_days() {
        let today = day("2026-12-01");
        let later = range(GARMIN.kind("sleep").unwrap(), today, Some(day("2026-11-20")), None, None).unwrap();
        assert_eq!(later.window.texts(), ("2026-11-17".into(), "2026-12-01".into()));
    }

    #[test]
    fn asked_days_win_but_stay_within_what_the_provider_serves() {
        let today = day("2026-12-01");
        let asked = range(GARMIN.kind("daily").unwrap(), today, Some(day("2026-11-30")), Some(day("2026-01-01")), None)
            .unwrap();
        assert_eq!(asked.window.from, day("2026-01-01"));
        let capped = range(POLAR.kind("sleep").unwrap(), today, None, Some(day("2026-01-01")), None).unwrap();
        assert!(capped.capped);
        assert_eq!(capped.window.from, day("2026-11-04"));
        assert!(range(POLAR.kind("sleep").unwrap(), today, None, Some(day("2026-12-05")), None).is_none());
        let future_end = range(GARMIN.kind("daily").unwrap(), today, None, None, Some(day("2027-01-01"))).unwrap();
        assert_eq!(future_end.window.to, today);
    }
}
