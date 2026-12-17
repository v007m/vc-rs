use serde_json::{Map, Value, json};

use super::unmet;

fn map(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

fn check(expected: &Value, sent: &Value) -> Option<String> {
    unmet(&map(expected), &map(sent))
}

#[test]
fn a_call_meets_its_accepted_values_and_may_leave_out_an_optional_one() {
    let expected = json!({ "base": [10], "height": [5], "unit": ["units", ""] });
    assert_eq!(check(&expected, &json!({ "base": 10, "height": 5 })), None, "BFCL's simple_0, `unit` left out");
    assert_eq!(check(&expected, &json!({ "base": 10, "height": 5, "unit": "units" })), None);
    assert_eq!(check(&expected, &json!({ "base": 10 })), Some("`height` is missing".to_owned()));
}

#[test]
fn a_scalar_stands_for_a_one_item_list() {
    assert_eq!(check(&json!({ "city": "Paris" }), &json!({ "city": "paris" })), None);
    assert_eq!(check(&json!({ "n": 3 }), &json!({ "n": 4 })), Some("`n` is none of its accepted values".to_owned()));
}

#[test]
fn an_argument_expected_does_not_name_fails() {
    let unmet = check(&json!({ "city": "Paris" }), &json!({ "city": "Paris", "units": "metric" }));
    assert_eq!(unmet, Some("`units` is not an expected argument".to_owned()));
}

#[test]
fn strings_are_standardised_as_bfcl_does() {
    let expected = json!({ "location": ["New York, NY"], "q": ["it's"] });
    assert_eq!(check(&expected, &json!({ "location": "new york ny", "q": "IT\"S" })), None);
    assert_eq!(check(&json!({ "path": ["a/b_c.d-e*f^g"] }), &json!({ "path": "ABCDEFG" })), None);
    assert!(check(&json!({ "city": ["Paris"] }), &json!({ "city": "Pariss" })).is_some());
}

#[test]
fn an_int_is_accepted_for_a_float_but_not_a_float_for_an_int() {
    assert_eq!(check(&json!({ "x": [10.0] }), &json!({ "x": 10 })), None);
    assert_eq!(check(&json!({ "x": [10.5] }), &json!({ "x": 10.5 })), None);
    assert!(check(&json!({ "x": [10] }), &json!({ "x": 10.0 })).is_some(), "BFCL's type check");
    assert!(check(&json!({ "x": [10] }), &json!({ "x": "10" })).is_some(), "text is not a number");
    assert_eq!(check(&json!({ "on": [true] }), &json!({ "on": true })), None);
    assert!(check(&json!({ "on": [true] }), &json!({ "on": "true" })).is_some());
}

#[test]
fn lists_compare_in_order_and_maps_by_the_same_rules() {
    let expected = json!({ "nums": [[1, 2, 3]] });
    assert_eq!(check(&expected, &json!({ "nums": [1, 2, 3] })), None);
    assert!(check(&expected, &json!({ "nums": [3, 2, 1] })).is_some(), "order counts");
    assert!(check(&expected, &json!({ "nums": [1, 2] })).is_some());
    let nested = json!({ "filter": [{ "genre": ["Rock"], "year": [1990, ""] }] });
    assert_eq!(check(&nested, &json!({ "filter": { "genre": "rock" } })), None);
    assert!(check(&nested, &json!({ "filter": { "genre": "rock", "mood": "sad" } })).is_some());
}

#[test]
fn a_reason_never_quotes_the_value_sent() {
    let unmet = check(&json!({ "token": ["expected"] }), &json!({ "token": "hunter2secret" }));
    assert!(unmet.is_some_and(|why| !why.contains("hunter2")));
}
