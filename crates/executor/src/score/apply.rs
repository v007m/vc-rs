//! One `expect.scores` entry judged: its values rendered, its scorer run, and what it gives
//! turned into a [`Score`] against the threshold in force (D1193, D1194).

use serde_json::{Map, Number, Value};
use vc_model::{Score, ScoreSpec, Verdict};

use super::{ScoreInput, Scored};
use crate::check::Judge;

/// A score in range, the threshold in force, and the scorer's reason and detail.
struct Ran {
    score: Number,
    threshold: f64,
    reason: String,
    raw: Value,
}

/// What `spec`'s scorer makes of the call, and the threshold in force: the entry's, else the
/// scorer's default. A value that does not render, a scorer this build lacks, or a scorer that
/// cannot score gives the verdict `error`, with the entry's threshold only.
#[must_use]
pub fn scored(judge: &Judge<'_>, spec: &ScoreSpec) -> (Score, Option<Number>) {
    let base = |verdict, reason| Score {
        scorer: spec.scorer.key().to_owned(),
        value: None,
        verdict,
        reason,
        raw: Value::Null,
        threshold: spec.threshold.clone(),
        weight: spec.weight.clone(),
        gates: spec.gates(),
    };
    match ran(judge, spec) {
        Ok(Ran { score, threshold, reason, raw }) => {
            let verdict =
                if score.as_f64().is_some_and(|score| score >= threshold) { Verdict::Pass } else { Verdict::Fail };
            let threshold = spec.threshold.clone().or_else(|| shortest(threshold));
            (Score { value: Some(score), raw, ..base(verdict, reason) }, threshold)
        }
        Err(reason) => (base(Verdict::Error, reason), spec.threshold.clone()),
    }
}

fn ran(judge: &Judge<'_>, spec: &ScoreSpec) -> Result<Ran, String> {
    let of = judge.render(&spec.of)?;
    let config = spec
        .config
        .iter()
        .map(|(key, value)| Ok((key.clone(), judge.render(value)?)))
        .collect::<Result<Map<_, _>, String>>()?;
    let name = spec.scorer.key();
    let scorer = judge.scorers().get(name).ok_or_else(|| format!("no scorer is registered as `{name}`"))?;
    let written = spec.threshold.as_ref().and_then(Number::as_f64);
    let threshold = written.unwrap_or_else(|| scorer.default_threshold(&config));
    match scorer.score(&ScoreInput::new(&of, &config)) {
        Scored::Value { score, reason, raw } => Ok(Ran { score: in_range(score)?, threshold, reason, raw }),
        Scored::Error(reason) => Err(reason),
    }
}

/// A scorer's default threshold as a reader writes it: `1`, not `1.0`, and `0.75` (D1227).
fn shortest(threshold: f64) -> Option<Number> {
    threshold.to_string().parse().ok().or_else(|| Number::from_f64(threshold))
}

/// `score` clamped to 0..1; one that is not a number is a scorer's bug, reported, never a panic.
fn in_range(score: f64) -> Result<Number, String> {
    let clamped = if score.is_finite() { Some(score.clamp(0.0, 1.0)) } else { None };
    clamped.and_then(Number::from_f64).ok_or_else(|| "the scorer gave no number".to_owned())
}
