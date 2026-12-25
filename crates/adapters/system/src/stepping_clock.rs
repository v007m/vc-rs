use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use vc_interfaces::Clock;
use vc_model::Date;

/// Capture mode's clock (#187): a given start that moves on one fixed step per read.
///
/// The same steps read the same times on every take. Reading the date does not move it.
#[derive(Debug)]
pub struct SteppingClock {
    start_ms: u64,
    step_ms: u64,
    reads: AtomicU64,
}

impl SteppingClock {
    /// A clock at `start_ms` milliseconds since the Unix epoch, moving on `step_ms` after each
    /// read of its time.
    #[must_use]
    pub const fn new(start_ms: u64, step_ms: u64) -> Self {
        Self { start_ms, step_ms, reads: AtomicU64::new(0) }
    }

    /// The time after `reads` reads.
    const fn after(&self, reads: u64) -> u64 {
        self.start_ms.saturating_add(self.step_ms.saturating_mul(reads))
    }
}

impl Clock for SteppingClock {
    fn today(&self) -> Date {
        let now = self.after(self.reads.load(Ordering::Relaxed));
        vc_interfaces::utc_date(UNIX_EPOCH + Duration::from_millis(now))
    }

    fn now_ms(&self) -> u64 {
        self.after(self.reads.fetch_add(1, Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use vc_interfaces::Clock;
    use vc_model::Date;
    use vc_testkit::clock_suite;

    use super::SteppingClock;

    /// 2026-11-02 09:30 UTC.
    const START: u64 = 1_793_611_800_000;

    #[test]
    fn passes_the_clock_suite() {
        clock_suite(&SteppingClock::new(START, 1));
    }

    #[test]
    fn each_read_of_the_time_moves_it_one_step_and_the_date_does_not() {
        let clock = SteppingClock::new(START, 5);
        assert_eq!(clock.today(), Date::new(2026, 11, 2).unwrap());
        assert_eq!(clock.today(), Date::new(2026, 11, 2).unwrap());
        assert_eq!([clock.now_ms(), clock.now_ms(), clock.now_ms()], [START, START + 5, START + 10]);
    }

    #[test]
    fn two_clocks_from_one_start_read_the_same_times() {
        let (first, second) = (SteppingClock::new(START, 1), SteppingClock::new(START, 1));
        let read = |clock: &SteppingClock| (0..4).map(|_| clock.now_ms()).collect::<Vec<_>>();
        assert_eq!(read(&first), read(&second));
    }

    #[test]
    fn the_date_follows_the_time_across_midnight() {
        let clock = SteppingClock::new(START, 15 * 3_600_000);
        assert_eq!(clock.now_ms(), START);
        assert_eq!(clock.today(), Date::new(2026, 11, 3).unwrap(), "09:30 and one step of 15 h is the next day");
    }
}
