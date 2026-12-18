//! What the scorer tests share: an entry's keys, a score read back, and the check a score
//! that settles later is left as.

use serde_json::{Map, Value};
use vc_model::{CheckKind, CheckResult, Origin};

use super::{ScoreInput, Scored, Scorer};
use crate::fixture;

/// The check `evaluate` leaves pending, with `error`, for a score that settles later.
pub fn pending(error: &str) -> CheckResult {
    CheckResult {
        kind: CheckKind::Score,
        target: None,
        origin: Origin::Action(vc_model::ActionId::new(0)),
        span: fixture::span(),
        passed: false,
        expected: Value::Null,
        actual: None,
        diff: None,
        error: Some(error.to_owned()),
        code: Some("V5146".to_owned()),
        score: None,
    }
}

/// `scorer`'s answer for `of` with `keys`, a map of the entry's own keys as they render.
pub fn run(scorer: &dyn Scorer, of: &Value, keys: &Value) -> Scored {
    let config: Map<String, Value> = keys.as_object().cloned().expect("the keys are a map");
    scorer.score(&ScoreInput::new(of, &config))
}

/// The score, the reason and the detail of a scored value; it panics on an error.
pub fn value(scored: Scored) -> (f64, String, Value) {
    match scored {
        Scored::Value { score, reason, raw } => (score, reason, raw),
        Scored::Error(error) => panic!("expected a score, got the error {error}"),
        Scored::Unknown { reason, .. } => panic!("expected a score, got unknown: {reason}"),
    }
}

/// The error a scorer gave; it panics on a score.
pub fn error(scored: Scored) -> String {
    match scored {
        Scored::Error(error) => error,
        Scored::Value { reason, .. } | Scored::Unknown { reason, .. } => {
            panic!("expected an error, got a score: {reason}")
        }
    }
}

/// Whether `actual` is `expected` to 4 decimal places, as the reference tools print.
pub fn near(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 5e-5
}
