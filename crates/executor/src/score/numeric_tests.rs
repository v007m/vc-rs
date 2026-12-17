use serde_json::{Value, json};

use super::Numeric;
use crate::score::testing::{error, run, value};

fn scored(of: &Value, keys: &Value) -> (f64, String, Value) {
    value(run(&Numeric, of, keys))
}

#[test]
fn the_last_number_in_the_text_is_read() {
    let cases = [
        ("So 3 apples plus 4 gives 7.", json!({"value": 7}), 1.0, "7"),
        ("The total is $1,234.50 in all", json!({"value": 1234.5}), 1.0, "1,234.50"),
        ("It rose 12%", json!({"value": "12"}), 1.0, "12"),
        ("It fell to -3.5 degrees", json!({"value": -3.5}), 1.0, "-3.5"),
        ("first 7, then 8", json!({"value": 7}), 0.0, "8"),
    ];
    for (of, keys, expected, read) in cases {
        let (score, _, raw) = scored(&json!(of), &keys);
        assert!((score - expected).abs() < f64::EPSILON, "{of}: {score}");
        assert_eq!(raw["read"], json!(read), "{of}");
    }
}

#[test]
fn a_json_number_is_used_as_it_is() {
    let (score, reason, raw) = scored(&json!(41.9), &json!({"value": 42, "tolerance": 0.5}));
    assert!((score - 1.0).abs() < f64::EPSILON);
    assert_eq!(reason, "the answer's number is within 0.5 of 42");
    assert_eq!(raw["read"], json!(41.9));
}

#[test]
fn the_wider_of_tolerance_and_relative_counts() {
    let keys = json!({"value": 200, "tolerance": 1, "relative": 0.05});
    assert!((scored(&json!("209"), &keys).0 - 1.0).abs() < f64::EPSILON);
    assert!(scored(&json!("211"), &keys).0.abs() < f64::EPSILON);
    let (_, reason, raw) = scored(&json!("211"), &keys);
    assert_eq!(reason, "the answer's number is not within 10 of 200");
    assert_eq!(raw, json!({"read": "211", "value": 200.0, "difference": 11.0}));
}

#[test]
fn an_answer_without_a_number_fails_with_zero() {
    let (score, reason, raw) = scored(&json!("I cannot say"), &json!({"value": 7}));
    assert!(score.abs() < f64::EPSILON);
    assert_eq!(reason, "the answer holds no number");
    assert_eq!(raw, json!({"read": null, "value": 7.0, "difference": null}));
}

#[test]
fn what_cannot_be_scored_is_an_error() {
    assert_eq!(error(run(&Numeric, &json!("7"), &json!({"value": "seven"}))), "`value` is not a number");
    let negative = error(run(&Numeric, &json!("7"), &json!({"value": 7, "tolerance": -1})));
    assert_eq!(negative, "`tolerance` and `relative` are 0 or more");
    assert_eq!(error(run(&Numeric, &json!({"n": 7}), &json!({"value": 7}))), "`of` is a map; a text scorer reads text");
}
