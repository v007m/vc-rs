//! The scorer seam: one built-in or plugin scorer, pure, on a rendered `of` and config.

use std::fmt::Debug;

use serde_json::{Map, Value};

/// A scorer (D1197): it reads a rendered value and its entry's rendered keys, does no I/O and
/// keeps no state, so the same input always gives the same score.
pub trait Scorer: Debug + Send + Sync {
    /// The threshold in force when the entry writes none, from 0 to 1; it may depend on the
    /// entry's keys, as `similarity`'s does on its `metric`. A pass-or-fail scorer keeps 1.
    fn default_threshold(&self, _config: &Map<String, Value>) -> f64 {
        1.0
    }

    /// What the scorer makes of `input`.
    fn score(&self, input: &ScoreInput<'_>) -> Scored;
}

/// What a scorer reads: `of` and the entry's own keys, rendered.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ScoreInput<'a> {
    /// The value scored.
    pub of: &'a Value,
    /// The scorer's keys, such as `value` and `mode`.
    pub config: &'a Map<String, Value>,
}

impl<'a> ScoreInput<'a> {
    /// `of` with `config`.
    #[must_use]
    pub const fn new(of: &'a Value, config: &'a Map<String, Value>) -> Self {
        Self { of, config }
    }
}

/// A scorer's answer: a score with why, or why it could not score.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Scored {
    /// A score from 0 to 1, a line saying why (quoting what was expected, never the answer) and
    /// the scorer's detail.
    Value {
        /// The score.
        score: f64,
        /// Why, in a line.
        reason: String,
        /// The scorer's detail.
        raw: Value,
    },
    /// A model judge could not tell (D1232, D1247): it answered `unknown`, or no sample was
    /// decided; the verdict is `unknown`. The built-in scorers never give it (D1207).
    Unknown {
        /// Why, in a line.
        reason: String,
        /// The scorer's detail.
        raw: Value,
    },
    /// The scorer could not score, such as on a value of the wrong kind; the verdict is `error`.
    Error(String),
}

impl Scored {
    /// 1 or 0 as `holds` says, with `reason` and `raw`.
    #[must_use]
    pub const fn binary(holds: bool, reason: String, raw: Value) -> Self {
        Self::Value { score: if holds { 1.0 } else { 0.0 }, reason, raw }
    }
}
