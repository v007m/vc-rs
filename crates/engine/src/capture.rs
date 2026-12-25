//! Capture mode (#187, `docs/design/capture-mode.md`): what makes the docs pictures repeat byte
//! for byte. The launcher reads `VC_CAPTURE` once and hands the builder a [`Capture`]; the
//! engine then keeps time on a stepping clock, steadies the timings on its event bus and of an ad
//! hoc call, runs one test at a time with the files in plan order, and draws from seed 42 when no
//! `--seed` is given.

use vc_executor::{ActionReport, EventBus, RunOptions};

use crate::Engine;

/// The seed a captured run draws from when no `--seed` is given.
const SEED: u64 = 42;
/// How far the stepping clock moves on each read of its time.
pub const STEP_MS: u64 = 1;

/// Capture mode, on: where its clock starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture {
    start_ms: u64,
}

impl Capture {
    /// Where the clock starts when `VC_CAPTURE` names no time: 2026-11-02 09:30 UTC.
    pub const DEFAULT_START_MS: u64 = 1_793_611_800_000;

    /// Capture mode with its clock starting at `start_ms` milliseconds since the Unix epoch.
    #[must_use]
    pub const fn at(start_ms: u64) -> Self {
        Self { start_ms }
    }

    /// What a `VC_CAPTURE` value asks for: off when unset, empty or `0`; on from
    /// [`Self::DEFAULT_START_MS`] for `1` or any value that is not a number; on from that many
    /// milliseconds since the Unix epoch for any other number.
    #[must_use]
    pub fn from_setting(value: Option<&str>) -> Option<Self> {
        let value = value.map(str::trim).filter(|value| !value.is_empty() && *value != "0")?;
        let start_ms = value.parse().ok().filter(|ms| *ms > 1).unwrap_or(Self::DEFAULT_START_MS);
        Some(Self::at(start_ms))
    }

    /// Where its clock starts, in milliseconds since the Unix epoch.
    #[must_use]
    pub const fn start_ms(self) -> u64 {
        self.start_ms
    }
}

impl Engine {
    /// A run's event bus: one that steadies every event's timings when capturing (D1655).
    pub(crate) fn event_bus(&self) -> EventBus {
        if self.capture.is_none() {
            return EventBus::spawn();
        }
        let mut steady = crate::steady::Steady::default();
        EventBus::spawn_rewriting(move |event| steady.event(event))
    }

    /// `options`, running one test at a time with the files in plan order when capturing (D1657).
    pub(crate) const fn captured(&self, options: RunOptions) -> RunOptions {
        if self.capture.is_none() {
            return options;
        }
        RunOptions { concurrency: 1, in_plan_order: true, ..options }
    }

    /// `seed`, else 42 when capturing (D1658).
    pub(crate) fn seed_or_captured(&self, seed: Option<u64>) -> Option<u64> {
        seed.or_else(|| self.capture.map(|_| SEED))
    }

    /// `report` with its exchanges' timings, and its timing checks against the last of them,
    /// steadied when capturing, as a run's are (D1656).
    pub(crate) fn steadied(&self, mut report: ActionReport) -> ActionReport {
        if self.capture.is_some() {
            report.exchanges.iter_mut().for_each(crate::steady::steady_exchange);
            if let Some(total) = report.exchanges.last().map(|exchange| exchange.timing.total) {
                report.checks.iter_mut().for_each(|check| drop(crate::steady::steady_check(check, total)));
            }
        }
        report
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
