use serde_json::{Value, json};

use super::ToolCalls;
use crate::score::testing::{error, run, value};

fn call(name: &str, args: &Value) -> Value {
    json!({ "id": null, "name": name, "args": args })
}

/// BFCL's `parallel_0`-like pair: two plays of `spotify.play`, either order.
fn plays() -> Value {
    json!([
        { "name": "spotify.play", "args": { "artist": ["Taylor Swift"], "duration": [20] } },
        { "name": "spotify.play", "args": { "artist": ["Maroon 5"], "duration": [15] } },
    ])
}

#[test]
fn a_call_with_bfcl_arguments_scores_one() {
    let expected =
        json!([{ "name": "calculate_triangle_area", "args": { "base": [10], "height": [5], "unit": ["units", ""] } }]);
    let sent = json!([call("calculate_triangle_area", &json!({ "base": 10, "height": 5 }))]);
    let (score, reason, raw) = value(run(&ToolCalls, &sent, &json!({ "expected": expected })));
    assert_eq!((score, reason.as_str()), (1.0, "each of the 1 expected call(s) was made"));
    assert_eq!(
        raw,
        json!({ "calls": [{ "expected": "calculate_triangle_area", "matched": 0, "why": null }], "extra": 0 })
    );
}

#[test]
fn any_order_pairs_parallel_calls_and_strict_keeps_their_places() {
    let sent = json!([
        call("spotify.play", &json!({ "artist": "maroon 5", "duration": 15 })),
        call("spotify.play", &json!({ "artist": "Taylor Swift", "duration": 20 })),
    ]);
    assert_eq!(value(run(&ToolCalls, &sent, &json!({ "expected": plays() }))).0, 1.0, "BFCL parallel");
    let (score, reason, raw) = value(run(&ToolCalls, &sent, &json!({ "expected": plays(), "order": "strict" })));
    assert_eq!(score, 0.0);
    assert_eq!(reason, "expected call 2 (`spotify.play`) was not made: its calls came out of order");
    assert_eq!(raw["calls"][0]["matched"], 1);
}

#[test]
fn an_extra_call_fails_unless_allowed() {
    let sent = json!([call("search", &json!({})), call("lookup", &json!({ "q": "x" }))]);
    let keys = json!({ "expected": ["search"] });
    let (score, reason, raw) = value(run(&ToolCalls, &sent, &keys));
    assert_eq!((score, reason.as_str(), &raw["extra"]), (0.0, "1 call(s) beyond `expected` were made", &json!(1)));
    let allowed = json!({ "expected": ["search"], "allowExtra": true });
    assert_eq!(value(run(&ToolCalls, &sent, &allowed)).0, 1.0);
    let strict = json!({ "expected": ["lookup"], "order": "strict", "allowExtra": "true" });
    assert_eq!(value(run(&ToolCalls, &sent, &strict)).0, 1.0, "a subsequence with extras allowed");
}

#[test]
fn an_empty_expected_means_no_call_as_bfcl_relevance() {
    let none = json!({ "expected": [] });
    assert_eq!(
        value(run(&ToolCalls, &json!([]), &none)),
        (1.0, "no tool was called, as expected".to_owned(), json!({ "calls": [], "extra": 0 }))
    );
    assert_eq!(value(run(&ToolCalls, &json!(["search"]), &none)).0, 0.0);
    assert_eq!(value(run(&ToolCalls, &json!(["search"]), &json!({ "expected": [], "allowExtra": true }))).0, 1.0);
}

#[test]
fn a_wrong_argument_fails_naming_it_but_never_its_value() {
    let expected = json!([{ "name": "login", "args": { "token": ["abc"] } }]);
    let sent = json!([call("login", &json!({ "token": "hunter2-secret" }))]);
    let (score, reason, raw) = value(run(&ToolCalls, &sent, &json!({ "expected": expected })));
    assert_eq!(
        (score, reason.as_str()),
        (0.0, "expected call 1 (`login`) was not made: `token` is none of its accepted values")
    );
    assert_eq!(raw["calls"][0]["why"], "`token` is none of its accepted values");
    assert!(!format!("{reason}{raw}").contains("hunter2"));
}

#[test]
fn a_wrong_shape_or_order_is_an_error() {
    assert_eq!(
        error(run(&ToolCalls, &json!("search"), &json!({ "expected": [] }))),
        "`of` is not a list of tool calls"
    );
    assert_eq!(
        error(run(&ToolCalls, &json!([]), &json!({ "expected": [], "order": "any-order" }))),
        "`order` is `any-order`; it takes any, strict"
    );
    assert_eq!(
        error(run(&ToolCalls, &json!([]), &json!({ "expected": [], "allowExtra": 1 }))),
        "`allowExtra` is not true or false"
    );
}
