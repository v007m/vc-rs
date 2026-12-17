use serde_json::{Number, Value, json};
use vc_model::{Score, Verdict};

use super::{ScoreView, label, latest, line};

fn score(value: Option<f64>, verdict: Verdict, gates: bool) -> ScoreView {
    ScoreView::of(&Score {
        scorer: "similarity".to_owned(),
        value: value.and_then(Number::from_f64),
        verdict,
        reason: "ROUGE-L 0.82 against the reference".to_owned(),
        raw: json!({"metric": "rougeL"}),
        threshold: gates.then(|| Number::from_f64(0.75)).flatten(),
        weight: Number::from(u8::from(gates)),
        gates,
    })
}

#[test]
fn a_score_reads_as_json_with_its_words_and_its_detail() {
    let view = score(Some(0.82), Verdict::Pass, true);
    let text = serde_json::to_value(&view).unwrap_or_default();
    let expected = json!({
        "scorer": "similarity", "value": 0.82, "verdict": "pass", "threshold": 0.75, "weight": 1,
        "gates": true, "reason": "ROUGE-L 0.82 against the reference", "raw": {"metric": "rougeL"},
    });
    assert_eq!(text, expected);
    assert_eq!(serde_json::from_value::<ScoreView>(text).ok(), Some(view.clone()));
    let bare = ScoreView { raw: Value::Null, ..view };
    assert!(serde_json::to_value(&bare).is_ok_and(|text| text.get("raw").is_none()), "no detail, no key");
}

#[test]
fn a_line_marks_each_score_by_whether_it_gates_and_passed() {
    let scores = [
        ("citesPolicy".to_owned(), score(Some(1.0), Verdict::Pass, true)),
        ("usesOrderTool".to_owned(), score(Some(0.0), Verdict::Fail, true)),
        ("closeToReference".to_owned(), score(Some(0.825), Verdict::Pass, false)),
        ("brokenRef".to_owned(), score(None, Verdict::Error, true)),
    ];
    let shown = line(&scores).unwrap_or_default();
    assert_eq!(
        shown,
        "scores  citesPolicy 1.00 ✓ · usesOrderTool 0.00 ✕ · closeToReference 0.82 (measured) · brokenRef error ✕"
    );
    assert_eq!(line(&[]), None, "no scores, no line");
}

#[test]
fn a_retried_call_keeps_each_labels_last_score_in_first_seen_order() {
    let first = ("a".to_owned(), score(Some(0.2), Verdict::Fail, true));
    let other = ("b".to_owned(), score(Some(0.9), Verdict::Pass, true));
    let again = ("a".to_owned(), score(Some(0.8), Verdict::Pass, true));
    let kept = latest([first, other.clone(), again.clone()].into_iter());
    assert_eq!(kept, [again, other]);
    assert_eq!((label("scores.citesPolicy"), label("cel.ok")), ("citesPolicy", "cel.ok"));
}

#[test]
fn junit_properties_carry_the_value_shortest_then_the_words() {
    let names = |view: &ScoreView| view.properties("close").map(|(name, value)| format!("{name}={value}"));
    let passed = names(&score(Some(0.0), Verdict::Fail, true));
    let expected = [
        "score.close=0",
        "score.close.verdict=fail",
        "score.close.scorer=similarity",
        "score.close.reason=ROUGE-L 0.82 against the reference",
    ];
    assert_eq!(passed, expected);
    assert_eq!(names(&score(None, Verdict::Error, true))[0], "score.close=", "an error has no value");
}
