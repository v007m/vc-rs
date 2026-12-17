use serde_json::{Value, json};

use super::Matching;
use crate::score::testing::{error, run, value};

fn scored(of: &str, keys: &Value) -> (f64, String, Value) {
    value(run(&Matching, &json!(of), keys))
}

#[test]
fn each_mode_passes_and_fails_as_its_rule_says() {
    let cases = [
        ("Paris", json!({"value": "Paris"}), 1.0),
        ("Paris.", json!({"value": "Paris"}), 0.0),
        ("paris", json!({"value": "Paris", "caseSensitive": false}), 1.0),
        ("paris", json!({"value": "Paris", "mode": "exact"}), 0.0),
        ("The answer: PARIS!", json!({"value": "answer paris", "mode": "normalised"}), 1.0),
        ("Paris", json!({"value": "Lyon", "mode": "normalised"}), 0.0),
        ("It is Paris, I think", json!({"value": "Paris", "mode": "contains"}), 1.0),
        ("It is paris", json!({"value": "Paris", "mode": "contains"}), 0.0),
        ("It is paris", json!({"value": "Paris", "mode": "contains", "caseSensitive": false}), 1.0),
        ("order 1234 shipped", json!({"value": "order \\d{4}", "mode": "regex"}), 1.0),
        ("ORDER 1234", json!({"value": "^order", "mode": "regex"}), 0.0),
        ("ORDER 1234", json!({"value": "^order", "mode": "regex", "caseSensitive": false}), 1.0),
    ];
    for (of, keys, expected) in cases {
        let (score, _, _) = scored(of, &keys);
        assert!((score - expected).abs() < f64::EPSILON, "{of} with {keys}: {score}");
    }
}

#[test]
fn any_value_of_a_list_may_match_and_raw_says_which() {
    let (score, reason, raw) = scored("Lyon", &json!({"value": ["Paris", "Lyon"]}));
    assert!((score - 1.0).abs() < f64::EPSILON);
    assert_eq!(raw, json!({"mode": "exact", "matched": 1}));
    assert_eq!(reason, "the answer does match one of [\"Paris\",\"Lyon\"] (`mode: exact`)");
}

#[test]
fn a_miss_quotes_the_expected_value_never_the_answer() {
    let (score, reason, raw) = scored("my secret answer", &json!({"value": "Paris"}));
    assert!(score.abs() < f64::EPSILON);
    assert_eq!(reason, "the answer does not match \"Paris\" (`mode: exact`)");
    assert_eq!(raw, json!({"mode": "exact", "matched": null}));
}

#[test]
fn a_number_answer_or_value_reads_as_its_json_text() {
    let (score, _, _) = value(run(&Matching, &json!(42), &json!({"value": "42"})));
    assert!((score - 1.0).abs() < f64::EPSILON);
    let (score, _, _) = scored("42", &json!({"value": 42}));
    assert!((score - 1.0).abs() < f64::EPSILON);
}

#[test]
fn what_cannot_be_scored_is_an_error() {
    let bad_regex = error(run(&Matching, &json!("x"), &json!({"value": "(", "mode": "regex"})));
    assert!(bad_regex.starts_with("`value` is not a valid regex"), "{bad_regex}");
    let list = error(run(&Matching, &json!(["x"]), &json!({"value": "x"})));
    assert_eq!(list, "`of` is a list; a text scorer reads text");
    let mode = error(run(&Matching, &json!("x"), &json!({"value": "x", "mode": "fuzzy"})));
    assert_eq!(mode, "`mode` is `fuzzy`; it takes exact, normalised, contains, regex");
    assert_eq!(error(run(&Matching, &json!("x"), &json!({}))), "`value` is missing");
}
