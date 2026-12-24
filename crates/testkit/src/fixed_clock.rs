use std::time::{Duration, UNIX_EPOCH};

use vc_interfaces::{Clock, utc_date};
use vc_model::Date;

/// A clock stopped on one day. Its time stays at 0 ms, so reports built in tests are stable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct FixedClock(pub Date);

impl Clock for FixedClock {
    fn today(&self) -> Date {
        self.0
    }

    fn now_ms(&self) -> u64 {
        0
    }
}

/// A clock stopped at one moment: its day and its time in milliseconds since the Unix epoch, so
/// what a run stores and shows of its start is the same on every take (the docs' frames, #113).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct FixedTime(pub Date, pub u64);

impl FixedTime {
    /// The clock stopped at `ms` milliseconds since the Unix epoch, on that moment's day in UTC.
    #[must_use]
    pub fn at(ms: u64) -> Self {
        Self(utc_date(UNIX_EPOCH + Duration::from_millis(ms)), ms)
    }
}

impl Clock for FixedTime {
    fn today(&self) -> Date {
        self.0
    }

    fn now_ms(&self) -> u64 {
        self.1
    }
}

#[cfg(test)]
mod tests {
    use vc_interfaces::Clock;
    use vc_model::Date;

    use super::{FixedClock, FixedTime};
    use crate::clock_suite;

    #[test]
    fn passes_the_clock_suite_and_stays_on_its_day() {
        let day = Date::parse("2026-11-03").unwrap();
        let clock = FixedClock(day);
        clock_suite(&clock);
        assert_eq!(clock.today(), day);
        assert_eq!(clock.now_ms(), 0);
    }

    #[test]
    fn a_fixed_time_passes_the_clock_suite_and_stays_on_its_moment() {
        let day = Date::parse("2026-11-02").unwrap();
        let clock = FixedTime(day, 1_793_611_800_000);
        clock_suite(&clock);
        assert_eq!((clock.today(), clock.now_ms()), (day, 1_793_611_800_000));
        assert_eq!(FixedTime::at(1_793_611_800_000), clock, "2026-11-02 09:30 UTC is on its day");
    }
}
