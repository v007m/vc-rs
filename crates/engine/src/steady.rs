//! Capture mode's steady timings (#187, D1655): each measured duration an event carries becomes
//! a stand-in that depends only on what it times, so the same run shows the same times on every
//! take. A call's exchange takes 12 to 71 ms, keyed by FNV-1a of its method and URL; its phases
//! are fixed shares of that, and a phase that did not happen stays out. A test instance that ran
//! takes three times that range, keyed by its test, instance and attempts; one that never ran
//! keeps zero.

use std::time::Duration;

use vc_model::{Event, Exchange, TestResult, Timing, fnv1a};

/// The shortest stand-in for one exchange, in milliseconds.
const SHORTEST_MS: u64 = 12;
/// How many stand-ins there are above the shortest: 12 to 71 ms.
const SPREAD_MS: u64 = 60;
/// A test instance's stand-in is this many times an exchange's.
const PER_TEST: u64 = 3;

/// `event` with its measured timings replaced by stand-ins; any other event as it is.
pub fn event(event: Event) -> Event {
    match event {
        Event::Exchanged { action, owner, mut exchange, asked } => {
            steady_exchange(&mut exchange);
            Event::Exchanged { action, owner, exchange, asked }
        }
        Event::TestFinished { mut result } => {
            result.duration = test_duration(&result);
            Event::TestFinished { result }
        }
        other => other,
    }
}

/// Replaces `exchange`'s timings with stand-ins keyed by its method and URL.
pub fn steady_exchange(exchange: &mut Exchange) {
    let key = format!("{} {}", exchange.request.method, exchange.request.uri);
    exchange.timing = timing(&exchange.timing, Duration::from_millis(stand_in(&key)));
}

/// A stand-in of 12 to 71 ms for what `key` names.
fn stand_in(key: &str) -> u64 {
    SHORTEST_MS + fnv1a(key) % SPREAD_MS
}

/// The timings of an exchange that took `total`, each phase `measured` had as a fixed share of it.
fn timing(measured: &Timing, total: Duration) -> Timing {
    let share = |permille: u32| total * permille / 1000;
    Timing {
        dns: measured.dns.map(|_| share(100)),
        connect: measured.connect.map(|_| share(150)),
        tls: measured.tls.map(|_| share(200)),
        first_byte: share(850),
        download: share(100),
        total,
    }
}

/// A test instance's stand-in duration: zero when it never ran.
fn test_duration(result: &TestResult) -> Duration {
    if result.duration.is_zero() {
        return Duration::ZERO;
    }
    let key = format!("{:?} {:?} {}", result.test, result.instance, result.attempts);
    Duration::from_millis(PER_TEST * stand_in(&key))
}

#[cfg(test)]
#[path = "steady_tests.rs"]
mod tests;
