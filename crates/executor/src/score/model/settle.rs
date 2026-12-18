//! A model score's check settled with what its scorer gave (D1233), as `expect.custom`'s is
//! once its function returns: E5's rules, and `unknown`, which never fails a call (D1247).

use serde_json::{Value, json};
use vc_model::{CheckResult, ScoreSpec};

use super::super::{Scored, settled};

/// Settles `result`, the check [`crate::check::evaluate`] left pending for `spec`, with what its
/// scorer gave against `threshold`, the threshold in force.
pub fn settle(result: &mut CheckResult, spec: &ScoreSpec, (scored, threshold): (Scored, f64)) {
    let (score, threshold) = settled(spec, scored, threshold);
    let (verdict, code) = crate::check::score_verdict(&score);
    result.passed = verdict == Ok(true);
    result.code = crate::check::reported_code(result.passed, code);
    result.error = verdict.err();
    result.expected = threshold.map_or(Value::Null, |threshold| json!({"$gte": threshold}));
    result.actual = Some(score.value.clone().map_or(Value::Null, Value::Number));
    result.diff = None;
    result.score = Some(score);
}

#[cfg(test)]
#[path = "settle_tests.rs"]
mod tests;
