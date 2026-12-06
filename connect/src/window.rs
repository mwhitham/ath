//! Date windows (spec 3.2.0 section 6.2).
//!
//! A pull reads each kind of data in windows of the provider's size: Polar
//! 28 days; Garmin daily summaries 31 days, HRV 28 days, and activities 14
//! days. A window that fails with a server error is split in two and each
//! half is read again, down to one day.

use chrono::{Days, NaiveDate};

/// Calendar days from `from` to `to`, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Window {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

impl Window {
    pub fn new(from: NaiveDate, to: NaiveDate) -> Window {
        Window { from, to: to.max(from) }
    }

    /// The number of days, at least 1.
    pub fn days(&self) -> u64 {
        (self.to - self.from).num_days() as u64 + 1
    }

    /// The two halves, or None for a one-day window.
    pub fn split(&self) -> Option<(Window, Window)> {
        let days = self.days();
        if days <= 1 {
            return None;
        }
        let first_to = self.from.checked_add_days(Days::new(days / 2 - 1))?;
        let second_from = first_to.checked_add_days(Days::new(1))?;
        Some((Window::new(self.from, first_to), Window::new(second_from, self.to)))
    }

    /// Each day in the window, in order.
    pub fn dates(&self) -> Vec<NaiveDate> {
        (0..self.days()).filter_map(|offset| self.from.checked_add_days(Days::new(offset))).collect()
    }

    /// `YYYY-MM-DD` of the first and last day.
    pub fn texts(&self) -> (String, String) {
        (self.from.format("%Y-%m-%d").to_string(), self.to.format("%Y-%m-%d").to_string())
    }
}

/// Windows of at most `size` days from `from` to `to`, oldest first.
pub fn windows(from: NaiveDate, to: NaiveDate, size: u32) -> Vec<Window> {
    let size = u64::from(size.max(1));
    let mut out = Vec::new();
    let mut start = from;
    while start <= to {
        let end = start.checked_add_days(Days::new(size - 1)).unwrap_or(to).min(to);
        out.push(Window::new(start, end));
        match end.checked_add_days(Days::new(1)) {
            Some(next) => start = next,
            None => break,
        }
    }
    out
}

/// Read `window` with `read`. When it fails with a server error, split it and
/// read each half the same way, down to one day. Every window that was read
/// is passed to `keep` in order. A single day that still fails with a server
/// error is skipped and returned with its error, so the other days are read.
/// Any other error stops at once.
pub fn read_splitting<T>(
    window: Window,
    read: &mut dyn FnMut(Window) -> crate::Result<T>,
    keep: &mut dyn FnMut(Window, T) -> crate::Result<()>,
) -> crate::Result<Vec<(Window, crate::ConnectError)>> {
    let mut failed = Vec::new();
    split_into(window, read, keep, &mut failed)?;
    Ok(failed)
}

fn split_into<T>(
    window: Window,
    read: &mut dyn FnMut(Window) -> crate::Result<T>,
    keep: &mut dyn FnMut(Window, T) -> crate::Result<()>,
    failed: &mut Vec<(Window, crate::ConnectError)>,
) -> crate::Result<()> {
    match read(window) {
        Ok(value) => keep(window, value),
        Err(error) if error.is_server_error() => match window.split() {
            Some((first, second)) => {
                split_into(first, read, keep, failed)?;
                split_into(second, read, keep, failed)
            }
            None => {
                failed.push((window, error));
                Ok(())
            }
        },
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ConnectError;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_range_becomes_windows_of_the_provider_size() {
        let found = windows(day("2026-01-01"), day("2026-03-01"), 28);
        let texts: Vec<(String, String)> = found.iter().map(Window::texts).collect();
        assert_eq!(
            texts,
            [
                ("2026-01-01".to_string(), "2026-01-28".to_string()),
                ("2026-01-29".to_string(), "2026-02-25".to_string()),
                ("2026-02-26".to_string(), "2026-03-01".to_string()),
            ]
        );
        assert!(windows(day("2026-01-02"), day("2026-01-01"), 28).is_empty());
    }

    #[test]
    fn a_failing_window_splits_down_to_one_day() {
        let bad = day("2026-01-03");
        let mut read = |window: Window| {
            if window.from <= bad && bad <= window.to {
                Err(ConnectError::Status { provider: "Polar", what: "sleep".into(), status: 503 })
            } else {
                Ok(window.days())
            }
        };
        let mut kept = Vec::new();
        let mut keep = |window: Window, days: u64| {
            kept.push((window.texts().0, days));
            Ok(())
        };
        let failed = read_splitting(Window::new(day("2026-01-01"), day("2026-01-04")), &mut read, &mut keep).unwrap();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0.texts().0, "2026-01-03");
        assert!(failed[0].1.is_server_error());
        assert_eq!(kept, [("2026-01-01".to_string(), 2), ("2026-01-04".to_string(), 1)]);
        let mut kept_all = Vec::new();
        let mut keep_all = |window: Window, _: u64| {
            kept_all.push(window.texts().0);
            Ok(())
        };
        let mut read_ok = |window: Window| -> crate::Result<u64> { Ok(window.days()) };
        assert!(read_splitting(Window::new(day("2026-01-01"), day("2026-01-04")), &mut read_ok, &mut keep_all)
            .unwrap()
            .is_empty());
        assert_eq!(kept_all, ["2026-01-01"]);
    }
}
