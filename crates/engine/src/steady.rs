//! Capture mode's steady timings (#187, D1655): each measured duration an event carries becomes
//! a stand-in that depends only on what it times, so the same run shows the same times on every
//! take. A call's exchange takes 12 to 71 ms, keyed by FNV-1a of its method and URL; its phases
//! are fixed shares of that, and a phase that did not happen stays out. A timing check reads its
//! phase's share of its call's stand-in, and a failed one's message says so too. A test
//! instance that ran takes three times that range, keyed by its test, instance and attempts; one
//! that never ran keeps zero.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;
use vc_model::{ActionId, CheckKind, CheckResult, Event, Exchange, OwnerKey, Segment, TestResult, Timing, fnv1a};

/// The shortest stand-in for one exchange, in milliseconds.
const SHORTEST_MS: u64 = 12;
/// How many stand-ins there are above the shortest: 12 to 71 ms.
const SPREAD_MS: u64 = 60;
/// A test instance's stand-in is this many times an exchange's.
const PER_TEST: u64 = 3;

/// Each phase's share of an exchange's stand-in, in permille, by the name a timing check reads
/// it under.
const PHASES: [(&str, u32); 6] =
    [("dns", 100), ("connect", 150), ("tls", 200), ("firstByte", 850), ("download", 100), ("total", 1000)];

/// A check's readout as measured and as steadied: `131.20ms`, `34.00ms`.
type Readout = (String, String);

/// What a run's steadied events have shown so far, which its later events must agree with.
#[derive(Default)]
pub struct Steady {
    /// The stand-in of each frame's last exchange of each call.
    totals: HashMap<(ActionId, OwnerKey), Duration>,
    /// For each call, its failed timing checks' readouts, as measured and as steadied.
    readouts: HashMap<ActionId, Vec<Readout>>,
}

impl Steady {
    /// `event` with its measured timings replaced by stand-ins; any other event as it is.
    pub fn event(&mut self, event: Event) -> Event {
        match event {
            Event::Exchanged { action, owner, mut exchange, asked } => {
                steady_exchange(&mut exchange);
                self.totals.insert((action, owner), exchange.timing.total);
                Event::Exchanged { action, owner, exchange, asked }
            }
            Event::CheckEvaluated { action, owner, mut check } => {
                let total = self.totals.get(&(action, owner)).copied();
                let readouts = total.and_then(|total| steady_check(&mut check, total)).filter(|_| !check.passed);
                self.readouts.entry(action).or_default().extend(readouts);
                Event::CheckEvaluated { action, owner, check }
            }
            Event::TestFinished { mut result } => {
                result.duration = test_duration(&result);
                self.steady_failure(&mut result);
                Event::TestFinished { result }
            }
            other => other,
        }
    }

    /// `result`'s failure, saying what its call's failed timing checks read once steadied.
    fn steady_failure(&self, result: &mut TestResult) {
        let Some(failure) = result.failure.as_mut() else { return };
        let Some(readouts) = failure.action.and_then(|action| self.readouts.get(&action)) else { return };
        for (measured, steady) in readouts {
            failure.message = failure.message.replace(&format!("got {measured}"), &format!("got {steady}"));
        }
    }
}

/// Replaces `exchange`'s timings with stand-ins keyed by its method and URL.
pub fn steady_exchange(exchange: &mut Exchange) {
    let key = format!("{} {}", exchange.request.method, exchange.request.uri);
    exchange.timing = timing(&exchange.timing, Duration::from_millis(stand_in(&key)));
}

/// Replaces a timing check's actual with its phase's share of `total`, its call's stand-in, and
/// gives its readout before and after; `None`, changing nothing, for any other check, a phase
/// that did not happen (it reads 0) and one with no stand-in, such as an `ai` api's token times.
pub fn steady_check(check: &mut CheckResult, total: Duration) -> Option<Readout> {
    if check.kind != CheckKind::Timing {
        return None;
    }
    let [Segment::Key(phase)] = check.target.as_ref()?.segments.as_slice() else { return None };
    let (_, permille) = PHASES.iter().find(|(name, _)| name == phase)?;
    let measured = check.actual.as_ref().filter(|actual| actual.as_f64().is_some_and(|ms| ms > 0.0))?;
    let steady = Value::from((total * *permille / 1000).as_secs_f64() * 1000.0);
    let readouts = (CheckKind::Timing.readout(measured)?, CheckKind::Timing.readout(&steady)?);
    check.actual = Some(steady);
    Some(readouts)
}

/// A stand-in of 12 to 71 ms for what `key` names.
fn stand_in(key: &str) -> u64 {
    SHORTEST_MS + fnv1a(key) % SPREAD_MS
}

/// The timings of an exchange that took `total`, each phase `measured` had as its share of it.
fn timing(measured: &Timing, total: Duration) -> Timing {
    let share = |phase: &str| {
        let permille = PHASES.iter().find(|(name, _)| *name == phase).map_or(0, |(_, permille)| *permille);
        total * permille / 1000
    };
    Timing {
        dns: measured.dns.map(|_| share("dns")),
        connect: measured.connect.map(|_| share("connect")),
        tls: measured.tls.map(|_| share("tls")),
        first_byte: share("firstByte"),
        download: share("download"),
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
