//! `vc mock`'s latency and faults (D999): a fixed or drawn delay before each answer, and a
//! share of requests answered with an error status. Draws come from the session's seed.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http::Response;
use vc_interfaces::Random;
use vc_model::{Pos, SourceFileId, SourceSpan};
use vc_template::Chance;

use crate::EngineError;
use crate::mock_reply;

/// The fault status when none is given.
pub const FAULT_STATUS: u16 = 500;

/// The engine's draws as the template crate's [`Chance`].
pub struct Draws(pub Arc<dyn Random>);

impl Chance for Draws {
    fn next_u64(&self) -> u64 {
        self.0.next_u64()
    }
}

/// The delay and fault settings, read from the flags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faults {
    /// The shortest and longest delay; equal for a fixed one.
    delay: Option<(Duration, Duration)>,
    /// The share of requests that get a fault, 0 to 1.
    rate: f64,
    status: u16,
}

impl Faults {
    /// The settings `--delay`, `--error-rate` and `--error-status` give.
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] for a delay or rate that cannot be read, or a status that is not
    /// 4xx or 5xx.
    pub fn new(delay: Option<&str>, rate: Option<&str>, status: Option<u16>) -> Result<Self, EngineError> {
        let status = status.unwrap_or(FAULT_STATUS);
        if !(400..=599).contains(&status) {
            return Err(setting("--error-status", format!("`{status}` is not a 4xx or 5xx status"), "500 or 503"));
        }
        let delay = delay.map(delays).transpose()?;
        let rate = rate.map(share).transpose()?.unwrap_or(0.0);
        Ok(Self { delay, rate, status })
    }

    /// How long to wait before answering, drawn evenly from the range.
    pub fn delay(&self, chance: &dyn Chance) -> Option<Duration> {
        let (low, high) = self.delay?;
        let spread = u64::try_from(high.saturating_sub(low).as_millis()).unwrap_or(u64::MAX);
        let drawn = chance.below(usize::try_from(spread.saturating_add(1)).unwrap_or(usize::MAX));
        Some(low.saturating_add(Duration::from_millis(u64::try_from(drawn).unwrap_or(0))))
    }

    /// The fault to answer with, when the draw falls within the rate.
    pub fn fault(&self, chance: &dyn Chance) -> Option<Response<Bytes>> {
        if self.rate <= 0.0 {
            return None;
        }
        let drawn = u32::try_from(chance.below(1_000_000)).unwrap_or(0);
        (f64::from(drawn) / 1_000_000.0 < self.rate).then(|| mock_reply::fault(self.status))
    }
}

fn nowhere() -> SourceSpan {
    SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::START)
}

/// `200ms`, or `100ms..400ms`.
fn delays(text: &str) -> Result<(Duration, Duration), EngineError> {
    let one = |part: &str| {
        let help = "a duration such as `200ms`, or a range such as `100ms..400ms`";
        vc_template::parse_duration(part.trim(), nowhere())
            .map(vc_model::Duration::get)
            .map_err(|_| setting("--delay", format!("`{text}` is not a delay"), help))
    };
    let (low, high) = match text.split_once("..") {
        Some((low, high)) => (one(low)?, one(high)?),
        None => (one(text)?, one(text)?),
    };
    if low > high {
        return Err(setting("--delay", format!("`{text}` ends before it starts"), "write the shorter delay first"));
    }
    Ok((low, high))
}

/// `10%`, or a bare `10`, as the share `0.1`.
fn share(text: &str) -> Result<f64, EngineError> {
    let written = if text.ends_with('%') { text.to_owned() } else { format!("{text}%") };
    let parsed = vc_template::parse_rate(written.trim(), nowhere()).ok().and_then(|share| share.as_f64());
    parsed.ok_or_else(|| setting("--error-rate", format!("`{text}` is not a rate"), "a percentage from 0% to 100%"))
}

fn setting(origin: &str, reason: String, help: &str) -> EngineError {
    EngineError::Setting { origin: origin.to_owned(), reason, help: Some(help.to_owned()) }
}

#[cfg(test)]
#[path = "mock_faults_tests.rs"]
mod tests;
