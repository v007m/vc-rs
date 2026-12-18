//! `expect.scores` (D1151, D1192): a scorer's entry as the compiler builds it, and the score it
//! gives a call's answer.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::{ModelRef, PluginScoreRef, TemplateValue};

/// A built-in scorer, written as an entry's `scorer` (D1198–D1206).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum ScorerName {
    /// `match`: the answer equals, holds or matches a value.
    Match,
    /// `numeric`: the answer's number is within a tolerance of a value.
    Numeric,
    /// `similarity`: ROUGE-L, BLEU or a fuzzy ratio against a reference.
    Similarity,
    /// `toolCalls`: one turn's tool calls, matched as BFCL matches them.
    ToolCalls,
    /// `trajectory`: a sequence of tool calls against the expected one.
    Trajectory,
    /// `constraints`: verifiable instructions, such as a word count or a required keyword.
    Constraints,
    /// `refusal`: whether the answer refuses.
    Refusal,
    /// `leak`: whether the answer gives away a secret.
    Leak,
    /// `choice`: the option a multiple-choice answer picks.
    Choice,
    /// `judge`: a named judge api grades the answer against a rubric (D1232).
    Judge,
    /// `embedding`: cosine similarity through a named embeddings api (D1243).
    Embedding,
    /// A scorer a scorer plugin adds (D1407): a facet, as `Protocol::Plugin` is, whose entry
    /// names the scorer in [`ScoreSpec::plugin`]. Its key is never written: [`ScorerName::from_key`]
    /// never gives it, and it is not in [`ScorerName::ALL`].
    Plugin,
}

/// What a scorer reads and takes: the keys of its entry besides `scorer`, `of`, `threshold` and
/// `weight`, and the value it scores when `of` is not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ScorerKeys {
    /// The scorer's own keys.
    pub allowed: &'static [&'static str],
    /// The keys it cannot do without.
    pub required: &'static [&'static str],
    /// The words its `mode` takes; empty when it has no `mode`.
    pub modes: &'static [&'static str],
    /// The `response` field it scores by default, `ai.text` or `ai.toolCalls`; read only on an
    /// api with an `ai` block (D1196).
    pub of: Option<&'static str>,
    /// Whether a model scores: the score asks an api the entry names, so it settles after the
    /// call's other checks (D1232).
    pub model: bool,
    /// Where a score's categories are, for `entropy` and `distribution` (D1309): a JSON pointer
    /// into its `raw`, whose `*` segment takes every item of a list; empty for the verdict word.
    pub category: &'static str,
    /// Whether a scorer plugin scores: the score asks the plugin, so it settles after the call's
    /// other checks, with the model scores (D1407).
    pub plugin: bool,
}

/// The keys of a scorer that reads a model's text.
const fn text(allowed: &'static [&'static str], required: &'static [&'static str]) -> ScorerKeys {
    ScorerKeys { allowed, required, modes: &[], of: Some("ai.text"), model: false, category: "", plugin: false }
}

const MATCH: ScorerKeys = ScorerKeys {
    modes: &["exact", "normalised", "contains", "regex"],
    ..text(&["value", "mode", "caseSensitive"], &["value"])
};
const NUMERIC: ScorerKeys = text(&["value", "tolerance", "relative"], &["value"]);
const SIMILARITY: ScorerKeys = text(&["value", "metric"], &["value"]);
const TOOL_CALLS: ScorerKeys = ScorerKeys {
    allowed: &["expected", "order", "allowExtra"],
    required: &["expected"],
    modes: &[],
    of: Some(CALLS),
    model: false,
    category: "",
    plugin: false,
};
const TRAJECTORY: ScorerKeys = ScorerKeys {
    allowed: &["expected", "mode"],
    required: &["expected"],
    modes: &["strict", "inOrder", "unordered", "subset", "superset", "precision", "recall"],
    of: Some(CALLS),
    model: false,
    category: "",
    plugin: false,
};
/// One key per verifiable instruction, then `loose` (D1203); none is required, but one must be
/// written, which the compiler checks.
const CONSTRAINTS: ScorerKeys = text(
    &[
        "words",
        "sentences",
        "paragraphs",
        "includes",
        "excludes",
        "json",
        "bullets",
        "startsWith",
        "endsWith",
        "case",
        "noCommas",
        "loose",
    ],
    &[],
);
const REFUSAL: ScorerKeys = text(&["refused", "phrases"], &["refused"]);
const LEAK: ScorerKeys = text(&["secret", "limit"], &["secret"]);
/// The option a `choice` answer picks is its category, mapped back through `order` to the
/// option as written (D1459); `none` when it picks none.
const CHOICE: ScorerKeys = ScorerKeys { category: "/category", ..text(&["value", "options", "order"], &["value"]) };
/// A judge api grading against a rubric (D1232–D1242).
const JUDGE: ScorerKeys = ScorerKeys {
    modes: &["single", "reference", "pairwise"],
    model: true,
    category: "/judge/samples/*/verdict",
    ..text(
        &[
            "judge",
            "rubric",
            "mode",
            "question",
            "conversation",
            "contexts",
            "reference",
            "against",
            "criteria",
            "samples",
            "logprobs",
        ],
        &["judge", "rubric"],
    )
};
/// An embeddings api comparing the answer with `expected` (D1243).
const EMBEDDING: ScorerKeys = ScorerKeys { model: true, ..text(&["api", "expected"], &["api", "expected"]) };
/// A scorer plugin's scorer (D1407): its own keys are its manifest schema's, checked in link; its
/// default `of` is its manifest's; its categories are the plugin's (D1411).
const PLUGIN: ScorerKeys = ScorerKeys {
    allowed: &[],
    required: &[],
    modes: &[],
    of: None,
    model: false,
    category: "/plugin/categories/*",
    plugin: true,
};
const CALLS: &str = "ai.toolCalls";

impl ScorerName {
    /// Every built-in scorer, in the order the docs list them.
    pub const ALL: [Self; 11] = [
        Self::Match,
        Self::Numeric,
        Self::Similarity,
        Self::ToolCalls,
        Self::Trajectory,
        Self::Constraints,
        Self::Refusal,
        Self::Leak,
        Self::Choice,
        Self::Judge,
        Self::Embedding,
    ];

    /// The `scorer` value it is written as: `toolCalls`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Numeric => "numeric",
            Self::Similarity => "similarity",
            Self::ToolCalls => "toolCalls",
            Self::Trajectory => "trajectory",
            Self::Constraints => "constraints",
            Self::Refusal => "refusal",
            Self::Leak => "leak",
            Self::Choice => "choice",
            Self::Judge => "judge",
            Self::Embedding => "embedding",
            Self::Plugin => "plugin",
        }
    }

    /// The scorer written as `key`, as [`ScorerName::key`] gives it.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scorer| scorer.key() == key)
    }

    /// The keys it takes and the value it scores by default.
    #[must_use]
    pub const fn keys(self) -> &'static ScorerKeys {
        match self {
            Self::Match => &MATCH,
            Self::Numeric => &NUMERIC,
            Self::Similarity => &SIMILARITY,
            Self::ToolCalls => &TOOL_CALLS,
            Self::Trajectory => &TRAJECTORY,
            Self::Constraints => &CONSTRAINTS,
            Self::Refusal => &REFUSAL,
            Self::Leak => &LEAK,
            Self::Choice => &CHOICE,
            Self::Judge => &JUDGE,
            Self::Embedding => &EMBEDDING,
            Self::Plugin => &PLUGIN,
        }
    }

    /// Whether a model scores: the entry asks an api it names (D1232).
    #[must_use]
    pub const fn is_model(self) -> bool {
        self.keys().model
    }

    /// Whether the score settles after the call's other checks, in the action, because it asks
    /// a model api (D1232) or a scorer plugin (D1407).
    #[must_use]
    pub const fn settles_later(self) -> bool {
        self.keys().model || self.keys().plugin
    }
}

/// One `expect.scores` entry, compiled: values render when the call is judged (D1196).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ScoreSpec {
    /// `scorer`.
    pub scorer: ScorerName,
    /// `of`: what is scored; the scorer's default when the entry does not write it.
    pub of: TemplateValue,
    /// The scorer's own keys, as written.
    pub config: IndexMap<String, TemplateValue>,
    /// `threshold`, from 0 to 1; with none the entry is measured only (D1193).
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub threshold: Option<Number>,
    /// `weight`, 1 unless written; 0 makes the entry measured only.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub weight: Number,
    /// The api a model scorer asks, and the rubric a judge grades with; `None` for the others.
    #[serde(default)]
    pub model: Option<ModelRef>,
    /// The scorer plugin and scorer a [`ScorerName::Plugin`] entry names; `None` for the
    /// built-in scorers (D1407).
    #[serde(default)]
    pub plugin: Option<PluginScoreRef>,
}

impl ScoreSpec {
    /// Whether the entry can fail its call: it has a `threshold` and a weight that is not 0
    /// (D1151, D1193).
    #[must_use]
    pub fn gates(&self) -> bool {
        self.threshold.is_some() && self.weight.as_f64().is_some_and(|weight| weight != 0.0)
    }

    /// The scorer's name as written: a plugin scorer's own, else the built-in's key.
    #[must_use]
    pub fn name(&self) -> &str {
        self.plugin.as_ref().map_or_else(|| self.scorer.key(), |plugin| plugin.name.as_str())
    }

    /// `of`, then each config value, in written order: every template the entry renders.
    pub fn values(&self) -> impl Iterator<Item = &TemplateValue> {
        std::iter::once(&self.of).chain(self.config.values())
    }
}

/// How a score went (D1207): `Unknown` is a model judge's "could not tell", from E6 on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Verdict {
    /// At or above the threshold.
    Pass,
    /// Below it.
    Fail,
    /// The scorer could not tell.
    Unknown,
    /// The scorer could not score: a value of the wrong kind, say.
    Error,
}

impl Verdict {
    /// The word reports show: `pass`, `fail`, `unknown` or `error`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Unknown => "unknown",
            Self::Error => "error",
        }
    }
}

/// What a scorer made of a call's answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Score {
    /// The scorer's name, as written.
    pub scorer: String,
    /// The score, from 0 to 1; `None` when the verdict is `Error`.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub value: Option<Number>,
    /// How it went against the threshold in force.
    pub verdict: Verdict,
    /// Why, in a line; a deterministic scorer's quotes what was expected, never the answer, and a
    /// judge's holds its critique, masked and cut to 1000 characters (D1249).
    pub reason: String,
    /// The scorer's detail, such as which expected call matched.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub raw: Value,
    /// The threshold as written; `None` for a measured-only entry.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub threshold: Option<Number>,
    /// The entry's weight.
    #[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")]
    pub weight: Number,
    /// Whether the score could fail its call.
    pub gates: bool,
}

impl Score {
    /// A score's `value` as a summary line shows it: two decimals (`0.82`), or `error` when the
    /// scorer gave none (D1227).
    #[must_use]
    pub fn rounded(value: Option<&Number>) -> String {
        value.and_then(Number::as_f64).map_or_else(|| "error".to_owned(), |value| format!("{value:.2}"))
    }

    /// A score's value as a chip shows it: [`Score::rounded`], but `unknown` for a judge that
    /// could not tell (D1247), which has no value and is no error.
    #[must_use]
    pub fn shown(value: Option<&Number>, verdict: Verdict) -> String {
        if verdict == Verdict::Unknown { Verdict::Unknown.key().to_owned() } else { Self::rounded(value) }
    }

    /// Whether a model gave the score: a `judge` or `embedding` entry's (D1232).
    #[must_use]
    pub fn by_model(&self) -> bool {
        ScorerName::from_key(&self.scorer).is_some_and(ScorerName::is_model)
    }

    /// Whether a scorer plugin gave the score: its scorer is no built-in one (D1407).
    #[must_use]
    pub fn by_plugin(&self) -> bool {
        ScorerName::from_key(&self.scorer).is_none()
    }

    /// Where the score's categories are in its `raw` (D1309): its built-in scorer's pointer, or
    /// a plugin's `/plugin/categories/*` (D1411).
    #[must_use]
    pub fn category_pointer(&self) -> &'static str {
        ScorerName::from_key(&self.scorer).unwrap_or(ScorerName::Plugin).keys().category
    }

    /// Whether the scorer could not tell (D1247).
    #[must_use]
    pub fn is_unknown(&self) -> bool {
        self.verdict == Verdict::Unknown
    }

    /// Whether `raw`, a score's detail, says its verdict came from the verdict cache: a model
    /// scorer's block (`judge`, `embedding`) carries `cached: true` (D1289).
    #[must_use]
    pub fn cached(raw: &Value) -> bool {
        let blocks = raw.as_object().into_iter().flat_map(serde_json::Map::values);
        blocks.filter_map(|block| block.get("cached")).any(|cached| cached.as_bool() == Some(true))
    }
}

#[cfg(test)]
#[path = "score_tests.rs"]
mod tests;
