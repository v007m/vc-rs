use serde_json::{Value, json};

use super::Trajectory;
use crate::score::testing::{error, near, run, value};

fn score(sent: &Value, expected: &Value, mode: &str) -> f64 {
    value(run(&Trajectory, sent, &json!({ "expected": expected, "mode": mode }))).0
}

/// Each mode's verdict on one pair of sequences, in `MODES` order.
fn verdicts(sent: &Value, expected: &Value) -> Vec<f64> {
    let modes = ["strict", "inOrder", "unordered", "subset", "superset", "precision", "recall"];
    modes.iter().map(|mode| score(sent, expected, mode)).collect()
}

#[test]
fn the_same_sequence_passes_every_mode() {
    let calls = json!(["search", "lookup"]);
    assert_eq!(verdicts(&calls, &calls), [1.0; 7]);
}

#[test]
fn agentevals_modes_on_an_extra_call() {
    let expected = json!([{ "name": "get_weather", "args": { "city": "SF" } }]);
    let sent = json!([{ "name": "get_weather", "args": { "city": "sf" } }, { "name": "get_directions", "args": {} }]);
    let graded = verdicts(&sent, &expected);
    assert_eq!(graded[..6], [0.0, 1.0, 0.0, 0.0, 1.0, 0.5], "strict, inOrder, unordered, subset, superset, precision");
    assert!(near(graded[6], 1.0), "recall");
}

#[test]
fn order_counts_for_strict_and_in_order_only() {
    let (sent, expected) = (json!(["b", "a"]), json!(["a", "b"]));
    assert_eq!(verdicts(&sent, &expected), [0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
}

#[test]
fn a_missing_call_grades_recall() {
    let (sent, expected) = (json!(["a"]), json!(["a", "b", "c"]));
    assert_eq!(verdicts(&sent, &expected)[..6], [0.0, 0.0, 0.0, 1.0, 0.0, 1.0]);
    assert!(near(score(&sent, &expected, "recall"), 0.3333));
}

#[test]
fn arguments_compare_as_tool_calls_do() {
    let expected = json!([{ "name": "book", "args": { "seats": [2] } }]);
    assert_eq!(score(&json!([{ "name": "book", "args": "{\"seats\": 2}" }]), &expected, "strict"), 1.0);
    assert_eq!(score(&json!([{ "name": "book", "args": { "seats": 3 } }]), &expected, "strict"), 0.0);
}

#[test]
fn empty_sides_grade_one_only_when_both_are_empty() {
    assert_eq!(verdicts(&json!([]), &json!([])), [1.0; 7]);
    assert_eq!(score(&json!([]), &json!(["a"]), "precision"), 0.0);
    assert_eq!(score(&json!(["a"]), &json!([]), "recall"), 0.0);
}

#[test]
fn turns_gathered_as_lists_count_as_their_calls() {
    assert_eq!(
        score(&json!([["search"], [], ["lookup", "book"]]), &json!(["search", "lookup", "book"]), "strict"),
        1.0
    );
}

#[test]
fn the_detail_gives_names_and_the_reason_counts() {
    let (score, reason, raw) =
        value(run(&Trajectory, &json!(["a", "x"]), &json!({ "expected": ["a", "b"], "mode": "recall" })));
    assert!(near(score, 0.5));
    assert_eq!(reason, "1 of 2 call(s) matched 2 expected, in mode `recall`: 0.50");
    assert_eq!(raw, json!({ "matched": 1, "actual": ["a", "x"], "expected": ["a", "b"] }));
}

#[test]
fn a_wrong_mode_or_shape_is_an_error() {
    let wrong = error(run(&Trajectory, &json!([]), &json!({ "expected": [], "mode": "exact" })));
    assert_eq!(wrong, "`mode` is `exact`; it takes strict, inOrder, unordered, subset, superset, precision, recall");
    assert_eq!(error(run(&Trajectory, &json!({}), &json!({ "expected": [] }))), "`of` is not a list of tool calls");
    assert_eq!(error(run(&Trajectory, &json!([]), &json!({}))), "`expected` is missing");
}
