//! A `scores` check's score as the reports show it (D1208): the JSON and CTRF reports and the
//! snapshot carry it whole, `JUnit` as a case's properties, and the console as one line under
//! its test. The reason and the detail are the masked ones the executor reported (D1172).

use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};
use vc_model::{CheckResult, Score, Verdict};

use crate::collect::Collector;
use crate::view::{RunSnapshot, TestView};

/// What a scorer made of a call's answer, and the entry it was judged by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreView {
    /// The scorer's name: `match`, `similarity`.
    pub scorer: String,
    /// The score from 0 to 1; `None` when the verdict is `error`.
    pub value: Option<Number>,
    /// `pass`, `fail`, `unknown` or `error`.
    pub verdict: String,
    /// The threshold as written; `None` when the entry sets none.
    pub threshold: Option<Number>,
    /// Its weight among the call's scores; `0` only measures.
    pub weight: Number,
    /// Whether the score could fail its call.
    pub gates: bool,
    /// Why, in a line.
    pub reason: String,
    /// The scorer's detail.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub raw: Value,
}

impl ScoreView {
    /// The view of `score`.
    pub fn of(score: &Score) -> Self {
        Self {
            scorer: score.scorer.clone(),
            value: score.value.clone(),
            verdict: score.verdict.key().to_owned(),
            threshold: score.threshold.clone(),
            weight: score.weight.clone(),
            gates: score.gates,
            reason: score.reason.clone(),
            raw: score.raw.clone(),
        }
    }

    /// `citesPolicy 1.00 ✓`, `closeToReference 0.82 (measured)`, `usesOrderTool 0.00 ✕`,
    /// `grounded unknown ?` (D1247), with ` cached` after a verdict read from the verdict cache
    /// (D1289).
    fn shown(&self, label: &str) -> String {
        let value = Score::shown(self.value.as_ref(), self.verdict());
        let mark = match (self.verdict(), self.gates) {
            (Verdict::Unknown, _) => "?",
            (_, false) => "(measured)",
            (Verdict::Pass, true) => "✓",
            (_, true) => "✕",
        };
        let cached = if Score::cached(&self.raw) { " cached" } else { "" };
        format!("{label} {value} {mark}{cached}")
    }

    /// Whether the score is `unknown`, which the console shows in the warning colour.
    fn is_unknown(&self) -> bool {
        self.verdict() == Verdict::Unknown
    }

    /// The verdict word read back; any other reads as `error`.
    fn verdict(&self) -> Verdict {
        VERDICTS.into_iter().find(|verdict| verdict.key() == self.verdict).unwrap_or(Verdict::Error)
    }

    /// The `JUnit` properties of the score written under `label`: `score.<label>` is its value
    /// in its shortest form (`0`, `0.82`; empty when it has none), then its verdict, scorer and
    /// reason; a model score's (D1248) adds its model, rubric hash and whether it was cached, and
    /// a plugin score's (D1412) whether it was cached and its plugin.
    pub fn properties(&self, label: &str) -> Vec<(String, String)> {
        let value = self.value.as_ref().and_then(Number::as_f64).map(|value| value.to_string()).unwrap_or_default();
        let mut pairs = vec![
            (format!("score.{label}"), value),
            (format!("score.{label}.verdict"), self.verdict.clone()),
            (format!("score.{label}.scorer"), self.scorer.clone()),
            (format!("score.{label}.reason"), self.reason.clone()),
        ];
        let block = self.raw.as_object().and_then(|raw| raw.values().next()).and_then(Value::as_object);
        let Some(block) = block.filter(|block| block.contains_key("cached")) else { return pairs };
        for key in ["model", "rubricHash"] {
            let text = block.get(key).and_then(Value::as_str);
            pairs.extend(text.map(|text| (format!("score.{label}.{key}"), text.to_owned())));
        }
        pairs.push((format!("score.{label}.cached"), Score::cached(&self.raw).to_string()));
        let plugin = self.raw.pointer("/plugin/id").and_then(Value::as_str);
        pairs.extend(plugin.map(|id| (format!("score.{label}.plugin"), id.to_owned())));
        pairs
    }
}

/// Every verdict, to read a word back.
const VERDICTS: [Verdict; 4] = [Verdict::Pass, Verdict::Fail, Verdict::Unknown, Verdict::Error];

/// The label a `scores` check is written under: `citesPolicy` for `scores.citesPolicy`.
pub fn label(key: &str) -> &str {
    key.strip_prefix("scores.").unwrap_or(key)
}

/// The last score under each label, the labels in the order they first came: a retried test
/// scores its call again, and its last attempt is the one that counts.
pub fn latest(scores: impl Iterator<Item = (String, ScoreView)>) -> Vec<(String, ScoreView)> {
    let mut kept: Vec<(String, ScoreView)> = Vec::new();
    for (label, score) in scores {
        match kept.iter_mut().find(|(seen, _)| *seen == label) {
            Some(slot) => slot.1 = score,
            None => kept.push((label, score)),
        }
    }
    kept
}

/// The scores among `checks`, each under its label, the last attempt's kept.
pub fn of_checks<'a>(checks: impl Iterator<Item = &'a CheckResult>) -> Vec<(String, ScoreView)> {
    let scores = checks.filter_map(|check| {
        let score = check.score.as_ref()?;
        Some((label(&vc_model::check_label(check)).to_owned(), ScoreView::of(score)))
    });
    latest(scores)
}

/// Every score of the collector's tests and lifecycle actions, as the run totals count them.
pub fn collected(collector: &Collector) -> Vec<ScoreView> {
    let steps = collector.tests.iter().flat_map(|record| &record.steps).chain(&collector.lifecycle);
    let checks = steps.flat_map(|step| &step.checks);
    checks.filter_map(|check| check.score.as_ref().map(ScoreView::of)).collect()
}

/// Every score of a snapshot's tests and lifecycle actions, as the run totals count them.
pub fn in_snapshot(snapshot: &RunSnapshot) -> impl Iterator<Item = &ScoreView> {
    let lifecycle = snapshot.lifecycle.iter().flat_map(|step| &step.checks);
    let checks = snapshot.tests.iter().flat_map(TestView::checks).chain(lifecycle);
    checks.filter_map(|check| check.score.as_ref())
}

/// `scores  citesPolicy 1.00 ✓ · closeToReference 0.82 (measured)`, each part through `paint`,
/// told whether it is an unknown score's; `None` when there are none.
pub fn line(scores: &[(String, ScoreView)], paint: impl Fn(&str, bool) -> String) -> Option<String> {
    let shown: Vec<String> =
        scores.iter().map(|(label, score)| paint(&score.shown(label), score.is_unknown())).collect();
    (!shown.is_empty()).then(|| format!("{}{}", paint("scores  ", false), shown.join(&paint(" · ", false))))
}

#[cfg(test)]
#[path = "score_view_tests.rs"]
mod tests;
