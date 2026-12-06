//! Pacing and back-off (spec 3.2.0 section 6.2).
//!
//! Each provider is paced to its request budget. When a provider says to slow
//! down (HTTP 429, or Withings status 601) the run waits the provider's
//! `Retry-After` when it gives one, and otherwise 15, 30, then 60 seconds.
//! After the third wait the provider stops for this run, and other providers
//! carry on. A `Retry-After` longer than [`LONGEST_RETRY_AFTER`] stops the
//! provider at once, so a run never sleeps for an hour.
//!
//! Waiting goes through [`Waiter`], so tests count waits without sleeping.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// The waits after a provider asks to slow down, in order.
pub const BACK_OFF: [Duration; 3] = [Duration::from_secs(15), Duration::from_secs(30), Duration::from_secs(60)];

/// The longest `Retry-After` a run waits for.
pub const LONGEST_RETRY_AFTER: Duration = Duration::from_secs(300);

/// A clock that can wait.
pub trait Waiter {
    /// Time since the waiter was made.
    fn elapsed(&self) -> Duration;
    /// Wait this long.
    fn wait(&self, duration: Duration);
}

/// The real clock.
pub struct RealWaiter {
    start: Instant,
}

impl Default for RealWaiter {
    fn default() -> Self {
        RealWaiter { start: Instant::now() }
    }
}

impl Waiter for RealWaiter {
    fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    fn wait(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// A clock for tests: waiting moves time forward at once and is recorded.
#[derive(Default)]
pub struct RecordingWaiter {
    now: Cell<Duration>,
    waits: RefCell<Vec<Duration>>,
}

impl RecordingWaiter {
    pub fn new() -> Self {
        RecordingWaiter::default()
    }

    /// Every wait so far, in order.
    pub fn waits(&self) -> Vec<Duration> {
        self.waits.borrow().clone()
    }
}

impl Waiter for RecordingWaiter {
    fn elapsed(&self) -> Duration {
        self.now.get()
    }

    fn wait(&self, duration: Duration) {
        self.now.set(self.now.get() + duration);
        self.waits.borrow_mut().push(duration);
    }
}

/// Keeps requests at least one interval apart.
pub struct Pacer {
    interval: Duration,
    last: Option<Duration>,
}

impl Pacer {
    pub fn new(interval: Duration) -> Pacer {
        Pacer { interval, last: None }
    }

    /// Wait until the next request keeps within the budget, then note it.
    pub fn before_request(&mut self, waiter: &dyn Waiter) {
        if let Some(last) = self.last {
            let since = waiter.elapsed().saturating_sub(last);
            if since < self.interval {
                waiter.wait(self.interval - since);
            }
        }
        self.last = Some(waiter.elapsed());
    }
}

/// The wait a `Retry-After` header asks for, in whole seconds. A date, or
/// anything else, gives None, and the back-off step is used instead.
pub fn retry_after(value: Option<&str>) -> Option<Duration> {
    value?.trim().parse::<u64>().ok().map(Duration::from_secs)
}

/// What to do after a provider asks to slow down for the `attempt`-th time,
/// counting from 0: wait this long, or stop when `None`.
pub fn back_off(attempt: usize, retry_after: Option<Duration>) -> Option<Duration> {
    if attempt >= BACK_OFF.len() {
        return None;
    }
    match retry_after {
        Some(asked) if asked > LONGEST_RETRY_AFTER => None,
        Some(asked) => Some(asked),
        None => Some(BACK_OFF[attempt]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_keep_to_the_budget() {
        let waiter = RecordingWaiter::new();
        let mut pacer = Pacer::new(Duration::from_secs(2));
        pacer.before_request(&waiter);
        pacer.before_request(&waiter);
        waiter.wait(Duration::from_secs(5));
        pacer.before_request(&waiter);
        assert_eq!(waiter.waits(), [Duration::from_secs(2), Duration::from_secs(5)]);
    }

    #[test]
    fn back_off_is_15_30_60_then_stop() {
        assert_eq!(back_off(0, None), Some(Duration::from_secs(15)));
        assert_eq!(back_off(1, None), Some(Duration::from_secs(30)));
        assert_eq!(back_off(2, None), Some(Duration::from_secs(60)));
        assert_eq!(back_off(3, None), None);
        assert_eq!(back_off(0, retry_after(Some(" 7 "))), Some(Duration::from_secs(7)));
        assert_eq!(back_off(0, retry_after(Some("3600"))), None);
        assert_eq!(retry_after(Some("Wed, 21 Oct 2026 07:28:00 GMT")), None);
    }
}
