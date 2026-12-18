use serde_json::{Value, json};

use super::Choice;
use crate::score::testing::{error, run, value};

fn scored(of: &str, keys: &Value) -> (f64, String, Value) {
    value(run(&Choice, &json!(of), keys))
}

#[test]
fn the_first_rule_that_finds_an_option_wins() {
    let cases = [
        ("Let me think. A seems close, but the answer is (C).", "C", "answer"),
        ("ANSWER: b", "B", "answer"),
        ("Reasoning first.\n(D)\n", "D", "line"),
        ("Options weighed.\n  b.  \nDone", "B", "line"),
        ("I would rule out A and pick B", "B", "last"),
    ];
    for (of, extracted, pattern) in cases {
        let (_, _, raw) = scored(of, &json!({"value": extracted}));
        assert_eq!(raw, json!({"extracted": extracted, "pattern": pattern, "category": extracted}), "{of}");
    }
}

#[test]
fn the_answer_rule_takes_an_option_only_before_a_delimiter_so_an_article_is_no_option() {
    let (score, _, raw) = scored("The answer is a judgement call. Answer: C", &json!({"value": "C"}));
    assert!((score - 1.0).abs() < f64::EPSILON);
    assert_eq!(raw, json!({"extracted": "C", "pattern": "answer", "category": "C"}));
    let (_, _, raw) = scored("Answer: d\r\nDone", &json!({"value": "D"}));
    assert_eq!(raw["pattern"], json!("answer"), "a line's end closes it too");
}

#[test]
fn the_last_rule_reads_options_as_written_so_an_article_is_no_option() {
    let (score, _, raw) = scored("B is a good choice", &json!({"value": "B"}));
    assert!((score - 1.0).abs() < f64::EPSILON);
    assert_eq!(raw["extracted"], json!("B"));
}

#[test]
fn the_score_says_whether_the_picked_option_is_the_value() {
    let (score, reason, _) = scored("Answer: C", &json!({"value": "c"}));
    assert!((score - 1.0).abs() < f64::EPSILON);
    assert_eq!(reason, "the answer does pick option C");
    let (score, reason, _) = scored("Answer: D", &json!({"value": "C"}));
    assert!(score.abs() < f64::EPSILON);
    assert_eq!(reason, "the answer does not pick option C");
}

#[test]
fn an_answer_without_an_option_fails_with_zero() {
    let (score, reason, raw) = scored("I am not sure.", &json!({"value": "A"}));
    assert!(score.abs() < f64::EPSILON);
    assert_eq!(reason, "no option found");
    assert_eq!(raw, json!({"extracted": null, "pattern": null, "category": null}));
}

#[test]
fn options_may_be_listed() {
    let keys = json!({"value": "True", "options": ["True", "False"]});
    let (score, _, raw) = scored("The answer is false", &keys);
    assert!(score.abs() < f64::EPSILON);
    assert_eq!(raw["extracted"], json!("False"));
}

#[test]
fn what_cannot_be_scored_is_an_error() {
    let letters: Vec<String> = ('A'..='Z').chain(['Ä']).map(String::from).collect();
    let many = error(run(&Choice, &json!("A"), &json!({"value": "A", "options": letters})));
    assert_eq!(many, "`options` lists 27; at most 26");
    let stray = error(run(&Choice, &json!("A"), &json!({"value": "E"})));
    assert_eq!(stray, "`value` \"E\" is not one of the options");
}

#[test]
fn an_order_maps_the_shown_letter_back_to_the_one_written() {
    let keys = json!({"value": "A", "order": [0, 2, 3, 1]});
    let (score, reason, raw) = scored("Answer: A", &keys);
    assert!((score - 1.0).abs() < f64::EPSILON, "{reason}");
    let (score, _, raw_b) = scored("Answer: B", &keys);
    assert!(score.abs() < f64::EPSILON);
    assert_eq!(raw, json!({"extracted": "A", "pattern": "answer", "category": "A", "original": "A"}));
    assert_eq!((raw_b["category"].clone(), raw_b["original"].clone()), (json!("C"), json!("C")), "B shows original C");
    let (_, _, five) = scored("Answer: E", &json!({"value": "B", "order": [4, 3, 2, 1, 0]}));
    assert_eq!(five["original"], json!("A"), "with no options, as many letters as `order` has");
}

#[test]
fn an_order_that_is_not_a_permutation_is_an_error() {
    let not = error(run(&Choice, &json!("A"), &json!({"value": "A", "order": [0, 0, 1, 2]})));
    assert_eq!(not, "`order` [0, 0, 1, 2] is not an order of the 4 options");
    let short = error(run(&Choice, &json!("A"), &json!({"value": "A", "options": ["A", "B", "C"], "order": [1, 0]})));
    assert_eq!(short, "`order` [1, 0] is not an order of the 3 options");
    let text = error(run(&Choice, &json!("A"), &json!({"value": "A", "order": "0,1"})));
    assert_eq!(text, "`order` must be a list of whole numbers");
}
