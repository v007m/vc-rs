//! The calls to `ai` apis over some span (D1177): their first tokens and the gaps between their
//! output tokens as histograms, their output tokens and their cost. A call with no value for a
//! number is left out of it, never counted as 0, and each number keeps how many calls had one.

use vc_executor::AiStats;

use crate::{Latencies, LoadError};

/// Calls to `ai` apis.
#[derive(Clone, Debug)]
pub struct AiTally {
    calls: u64,
    first_token: Latencies,
    per_token: Latencies,
    output_tokens: Counted,
    cost_pico: Counted,
}

/// A sum over the calls that had a value, and how many did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Counted {
    /// The values' sum.
    pub sum: u64,
    /// How many calls had one.
    pub calls: u64,
}

impl Counted {
    const fn add(&mut self, value: Option<u64>) {
        if let Some(value) = value {
            self.sum = self.sum.saturating_add(value);
            self.calls = self.calls.saturating_add(1);
        }
    }

    const fn merge(&mut self, other: Self) {
        self.sum = self.sum.saturating_add(other.sum);
        self.calls = self.calls.saturating_add(other.calls);
    }
}

impl AiTally {
    /// No calls yet.
    ///
    /// # Errors
    ///
    /// [`LoadError::Histogram`] if a histogram cannot be made.
    pub fn new() -> Result<Self, LoadError> {
        let (first_token, per_token) = (Latencies::new()?, Latencies::new()?);
        Ok(Self { calls: 0, first_token, per_token, output_tokens: Counted::default(), cost_pico: Counted::default() })
    }

    /// Records one call's numbers.
    pub fn record(&mut self, call: &AiStats) {
        self.calls = self.calls.saturating_add(1);
        call.first_token.into_iter().for_each(|time| self.first_token.record(time));
        call.per_token.into_iter().for_each(|time| self.per_token.record(time));
        self.output_tokens.add(call.output_tokens);
        self.cost_pico.add(call.cost_pico);
    }

    /// Adds every call of `other`.
    ///
    /// # Errors
    ///
    /// [`LoadError::Histogram`] if the histograms cannot be merged.
    pub fn merge(&mut self, other: &Self) -> Result<(), LoadError> {
        self.calls = self.calls.saturating_add(other.calls);
        self.output_tokens.merge(other.output_tokens);
        self.cost_pico.merge(other.cost_pico);
        self.first_token.merge(&other.first_token)?;
        self.per_token.merge(&other.per_token)
    }

    /// How many calls to `ai` apis were made, read or not.
    #[must_use]
    pub const fn calls(&self) -> u64 {
        self.calls
    }

    /// Their first tokens, `timing.firstToken`; its count is how many calls had one.
    #[must_use]
    pub const fn first_token(&self) -> &Latencies {
        &self.first_token
    }

    /// The mean gap between each call's output tokens, `timing.perToken`.
    #[must_use]
    pub const fn per_token(&self) -> &Latencies {
        &self.per_token
    }

    /// Their output tokens, `ai.usage.outputTokens`.
    #[must_use]
    pub const fn output_tokens(&self) -> Counted {
        self.output_tokens
    }

    /// What they cost, in picodollars, `ai.cost`.
    #[must_use]
    pub const fn cost_pico(&self) -> Counted {
        self.cost_pico
    }
}

#[cfg(test)]
#[path = "ai_tally_tests.rs"]
mod tests;
