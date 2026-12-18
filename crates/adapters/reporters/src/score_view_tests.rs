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

fn plain(part: &str, _unknown: bool) -> String {
    part.to_owned()
}

#[test]
fn a_line_marks_each_score_by_whether_it_gates_and_passed() {
    let scores = [
        ("citesPolicy".to_owned(), score(Some(1.0), Verdict::Pass, true)),
        ("usesOrderTool".to_owned(), score(Some(0.0), Verdict::Fail, true)),
        ("closeToReference".to_owned(), score(Some(0.825), Verdict::Pass, false)),
        ("brokenRef".to_owned(), score(None, Verdict::Error, true)),
    ];
    let shown = line(&scores, plain).unwrap_or_default();
    assert_eq!(
        shown,
        "scores  citesPolicy 1.00 ✓ · usesOrderTool 0.00 ✕ · closeToReference 0.82 (measured) · brokenRef error ✕"
    );
    assert_eq!(line(&[], plain), None, "no scores, no line");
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
    let names = |view: &ScoreView| -> Vec<String> {
        view.properties("close").iter().map(|(name, value)| format!("{name}={value}")).collect()
    };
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

#[test]
fn an_unknown_score_shows_a_question_mark_painted_apart_and_a_cached_one_says_so() {
    let unknown = ScoreView { value: None, ..score(None, Verdict::Unknown, true) };
    let cached = ScoreView { raw: json!({"judge": {"cached": true}}), ..score(Some(1.0), Verdict::Pass, true) };
    let scores = [("grounded".to_owned(), unknown), ("friendly".to_owned(), cached)];
    assert_eq!(line(&scores, plain).as_deref(), Some("scores  grounded unknown ? · friendly 1.00 ✓ cached"));
    let marked = line(&scores, |part, unknown| if unknown { format!("[{part}]") } else { part.to_owned() });
    assert_eq!(marked.as_deref(), Some("scores  [grounded unknown ?] · friendly 1.00 ✓ cached"));
}

#[test]
fn a_model_scores_junit_properties_add_its_model_rubric_hash_and_cache() {
    let raw = json!({"judge": {"model": "gpt-4.1-mini", "rubricHash": "b3:9f2c41d0a7e3", "cached": true, "calls": 1}});
    let judged = ScoreView { scorer: "judge".to_owned(), raw, ..score(None, Verdict::Unknown, true) };
    let names: Vec<String> =
        judged.properties("grounded").iter().map(|(name, value)| format!("{name}={value}")).collect();
    assert_eq!(
        names[1..],
        [
            "score.grounded.verdict=unknown",
            "score.grounded.scorer=judge",
            "score.grounded.reason=ROUGE-L 0.82 against the reference",
            "score.grounded.model=gpt-4.1-mini",
            "score.grounded.rubricHash=b3:9f2c41d0a7e3",
            "score.grounded.cached=true",
        ]
    );
    let embedded = ScoreView { raw: json!({"embedding": {"model": null, "cached": false}}), ..judged };
    let last = embedded.properties("close").pop().map(|(name, value)| format!("{name}={value}"));
    assert_eq!(last.as_deref(), Some("score.close.cached=false"), "no model or hash, no property");
}

#[test]
fn a_plugin_scores_junit_properties_add_whether_it_was_cached_and_its_plugin() {
    let raw = json!({"plugin": {"id": "toxicity", "version": "0.1.0", "categories": ["insult"], "cached": true}});
    let scored = ScoreView { scorer: "toxicity".to_owned(), raw, ..score(Some(0.12), Verdict::Fail, true) };
    let names: Vec<String> = scored.properties("civil").iter().map(|(name, value)| format!("{name}={value}")).collect();
    assert_eq!(names[2..3], ["score.civil.scorer=toxicity"]);
    assert_eq!(names[4..], ["score.civil.cached=true", "score.civil.plugin=toxicity"]);
}
