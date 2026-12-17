use serde_json::{Number, Value, json};
use vc_engine::Score;

use super::{CRITIQUE_CHARS, cut, score_text};

fn judged(value: Option<f64>, gates: bool, raw: Value) -> Score {
    Score {
        scorer: "judge".to_owned(),
        value: value.and_then(Number::from_f64),
        verdict: serde_json::from_value(json!("Pass")).unwrap(),
        reason: String::new(),
        raw,
        threshold: None,
        weight: Number::from(1),
        gates,
    }
}

#[test]
fn a_score_reads_unknown_measured_or_cached_as_the_console_shows_it() {
    assert_eq!(score_text(&judged(Some(0.5), true, Value::Null)), "0.50");
    assert_eq!(score_text(&judged(Some(1.0), false, json!({"judge": {"cached": true}}))), "1.00 measured cached");
    let mut unknown = judged(None, true, Value::Null);
    unknown.verdict = serde_json::from_value(json!("Unknown")).unwrap();
    assert_eq!(score_text(&unknown), "unknown");
}

#[test]
fn a_critique_is_cut_at_its_limit() {
    let long = "a".repeat(CRITIQUE_CHARS + 5);
    let shown = cut(&long);
    assert_eq!(shown.chars().count(), CRITIQUE_CHARS + 1);
    assert!(shown.ends_with('…'));
    assert_eq!(cut("short"), "short");
}
