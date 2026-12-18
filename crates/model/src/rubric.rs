//! Rubrics (D1236–D1240): what a `judge` score grades against, from `rubrics/<name>.yaml` or a
//! preset, and the api and rubric a model score names.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ApiId;

/// A rubric's ID: the camelCase of its file name (`rubrics/support-tone.yaml` is `supportTone`),
/// or a preset's name (D1236). Plain text, so a preset needs no program to name it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RubricId(String);

impl RubricId {
    /// The rubric named `id`.
    #[must_use]
    pub fn new(id: &str) -> Self {
        Self(id.to_owned())
    }

    /// The ID as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One rubric, parsed (D1236).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Rubric {
    /// Its ID.
    pub id: RubricId,
    /// `name`.
    pub name: Option<String>,
    /// `needs`: the inputs it reads; `answer` is always among them.
    pub needs: Vec<RubricInput>,
    /// `output`: the verdicts the judge may give.
    pub output: RubricOutput,
    /// `system`: who the judge is.
    pub system: String,
    /// `criteria`: what passes and what fails.
    pub criteria: String,
    /// `steps`: evaluation steps the judge follows, G-Eval style.
    pub steps: Vec<String>,
    /// `examples`: graded few-shot examples.
    pub examples: Vec<RubricExample>,
    /// Whether it ships in the binary rather than in the project's `rubrics/`.
    pub preset: bool,
}

/// An input a rubric reads, written in its `needs` and its examples' keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum RubricInput {
    /// The score entry's `question`.
    Question,
    /// The turns of a conversation, the entry's `conversation` (D1475).
    Conversation,
    /// The answer scored, the entry's `of`.
    Answer,
    /// The documents the answer drew on, the entry's `contexts`.
    Contexts,
    /// The right answer, the entry's `reference`.
    Reference,
}

impl RubricInput {
    /// Every input, in the order a prompt lists them.
    pub const ALL: [Self; 5] = [Self::Question, Self::Conversation, Self::Answer, Self::Contexts, Self::Reference];

    /// The word it is written as: `contexts`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Question => "question",
            Self::Conversation => "conversation",
            Self::Answer => "answer",
            Self::Contexts => "contexts",
            Self::Reference => "reference",
        }
    }

    /// The input written as `key`.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|input| input.key() == key)
    }
}

/// The verdicts a rubric's judge gives, and the score of each (D1239).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum RubricOutput {
    /// `pass` scores 1, `fail` 0.
    PassFail,
    /// Words, each with its own score from 0 to 1.
    Labels {
        /// The words, in the order written.
        labels: Vec<RubricLabel>,
    },
    /// A whole number from `min` to `max`, scored `(n - min) / (max - min)`.
    Scale {
        /// The lowest.
        min: i64,
        /// The highest.
        max: i64,
    },
}

/// One of a `labels` output's words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct RubricLabel {
    /// The word, lower case.
    pub word: String,
    /// Its score, from 0 to 1.
    pub score: f64,
}

/// A graded few-shot example.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct RubricExample {
    /// The inputs, by the word each is written as.
    pub inputs: BTreeMap<RubricInput, String>,
    /// The verdict word the judge should give.
    pub verdict: String,
    /// Why.
    pub critique: Option<String>,
}

/// What a model score asks (D1235): the api it names, and for a `judge` its rubric.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ModelRef {
    /// `judge` or `api`: the api sent the prompt.
    pub api: ApiId,
    /// `rubric`; `None` for an `embedding` score.
    pub rubric: Option<RubricId>,
}

/// A `judge` score's `mode` (D1240).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum JudgeMode {
    /// `single`: the answer alone, against the rubric.
    #[default]
    Single,
    /// `reference`: the answer against the entry's `reference`.
    Reference,
    /// `pairwise`: the answer against the entry's `against`, in both orders.
    Pairwise,
}

impl JudgeMode {
    /// Every mode, in the order the docs list them.
    pub const ALL: [Self; 3] = [Self::Single, Self::Reference, Self::Pairwise];

    /// The word it is written as.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Reference => "reference",
            Self::Pairwise => "pairwise",
        }
    }

    /// The mode written as `key`.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.key() == key)
    }
}

#[cfg(test)]
#[path = "rubric_tests.rs"]
mod tests;
