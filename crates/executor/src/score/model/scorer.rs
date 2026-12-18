//! The model scorer seam (D1232): a scorer that asks a model, split into two pure halves.

use std::fmt::Debug;

use serde_json::{Map, Value};
use vc_model::Rubric;

use super::super::Scored;
use crate::AiAnswer;

/// A scorer that asks a model api (D1232). Both halves are pure: `ask` builds what is sent and
/// `read` judges what came back, so the driver between them holds all the I/O.
pub trait ModelScorer: Debug + Send + Sync {
    /// The threshold in force when the entry writes none, from 0 to 1.
    fn default_threshold(&self, input: &ModelInput<'_>) -> f64;

    /// The `prompt` root's value for each call, and how many times each is sent.
    ///
    /// # Errors
    ///
    /// Why the entry cannot be asked, such as an input its rubric needs that is missing.
    fn ask(&self, input: &ModelInput<'_>) -> Result<Asks, String>;

    /// What the answers make of `input`: one per call [`ModelScorer::ask`] gave, sample by
    /// sample (every prompt of the first sample, then of the second).
    fn read(&self, input: &ModelInput<'_>, answers: &[AiAnswer]) -> Scored;
}

/// What a model scorer reads: `of`, the entry's own keys rendered, and its rubric.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ModelInput<'a> {
    /// The value scored.
    pub of: &'a Value,
    /// The scorer's keys, such as `question` and `samples`; never `judge`, `api` or `rubric`.
    pub config: &'a Map<String, Value>,
    /// A `judge` score's rubric; `None` for an `embedding` score.
    pub rubric: Option<&'a Rubric>,
}

impl<'a> ModelInput<'a> {
    /// `of` with `config` and `rubric`.
    #[must_use]
    pub const fn new(of: &'a Value, config: &'a Map<String, Value>, rubric: Option<&'a Rubric>) -> Self {
        Self { of, config, rubric }
    }
}

/// The calls a score needs: each prompt is sent `samples` times.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Asks {
    /// The `prompt` root's value for each call: `{system, user, messages}` or `{texts}`.
    pub prompts: Vec<Value>,
    /// How many times each prompt is sent, from 1 to 32.
    pub samples: u32,
}

impl Asks {
    /// `prompts`, each sent `samples` times.
    #[must_use]
    pub const fn new(prompts: Vec<Value>, samples: u32) -> Self {
        Self { prompts, samples }
    }

    /// How many calls the score needs in all.
    #[must_use]
    pub fn calls(&self) -> usize {
        self.prompts.len().saturating_mul(usize::try_from(self.samples).unwrap_or(usize::MAX))
    }
}
