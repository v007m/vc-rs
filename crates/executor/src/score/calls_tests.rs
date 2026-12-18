use serde_json::{Map, Value, json};

use super::{Call, expected, in_order, paired, sent, unmet};

fn wanted(calls: &Value) -> Vec<Call> {
    let mut config = Map::new();
    let _: Option<Value> = config.insert("expected".to_owned(), calls.clone());
    expected(&config).unwrap_or_else(|error| panic!("{error}"))
}

fn made(of: &Value) -> Vec<Call> {
    sent(of, false).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn calls_read_from_maps_or_names_and_arguments_in_json_text_are_parsed() {
    let calls = made(&json!([{ "id": "a", "name": "search", "args": "{\"q\":\"x\"}" }, "lookup"]));
    let names: Vec<&str> = calls.iter().map(|call| call.name.as_str()).collect();
    assert_eq!(names, ["search", "lookup"]);
    let want = wanted(&json!([{ "name": "search", "args": { "q": "X" } }]));
    assert_eq!(unmet(&want[0], &calls[0]), None, "the text was parsed");
    assert_eq!(
        unmet(&want[0], &made(&json!([{ "name": "search", "args": "q=x" }]))[0]).as_deref(),
        Some("its arguments are not a JSON map")
    );
}

#[test]
fn a_sent_call_with_no_arguments_has_none_and_an_expected_one_takes_any() {
    let any = wanted(&json!(["search"]));
    assert_eq!(unmet(&any[0], &made(&json!([{ "name": "search", "args": { "q": 1 } }]))[0]), None);
    let none = wanted(&json!([{ "name": "search", "args": { "q": ["", "x"] } }]));
    assert_eq!(unmet(&none[0], &made(&json!([{ "name": "search", "args": null }]))[0]), None, "null is {{}}");
    assert_eq!(unmet(&none[0], &made(&json!(["lookup"]))[0]).as_deref(), Some("the tool is not `search`"));
}

#[test]
fn a_wrong_shape_is_an_error() {
    assert_eq!(sent(&json!("search"), false).err().as_deref(), Some("`of` is not a list of tool calls"));
    assert_eq!(sent(&json!([{ "args": {} }]), false).err().as_deref(), Some("`of` holds a call with no tool name"));
    let mut config = Map::new();
    assert_eq!(expected(&config).err().as_deref(), Some("`expected` is missing"));
    let _: Option<Value> = config.insert("expected".to_owned(), json!([{ "name": "search", "args": [1] }]));
    assert_eq!(expected(&config).err().as_deref(), Some("`expected` call `search` has `args` that are not a map"));
    let many: Vec<Value> = (0..257).map(|_| json!("search")).collect();
    assert!(sent(&Value::from(many), false).is_err_and(|error| error.contains("more than 256")));
}

#[test]
fn flat_reads_a_list_of_turns_as_their_calls_in_order() {
    let turns = json!([["search", "lookup"], [], ["book"]]);
    let names: Vec<String> =
        sent(&turns, true).map(|calls| calls.into_iter().map(|call| call.name).collect()).unwrap_or_default();
    assert_eq!(names, ["search", "lookup", "book"]);
}

#[test]
fn pairing_finds_the_most_distinct_pairs() {
    let want = wanted(&json!([{ "name": "f" }, { "name": "f", "args": { "x": 1 } }]));
    let calls = made(&json!([{ "name": "f", "args": { "x": 1 } }, { "name": "f", "args": { "x": 2 } }]));
    assert_eq!(paired(&want, &calls), [Some(1), Some(0)], "the first gives way along an augmenting path");
    assert_eq!(paired(&want, &calls[..1]), [Some(0), None], "one sent call pairs once");
}

#[test]
fn in_order_pairs_a_subsequence_greedily() {
    let want = wanted(&json!(["a", "c"]));
    assert_eq!(in_order(&want, &made(&json!(["a", "b", "c"]))), [Some(0), Some(2)]);
    assert_eq!(in_order(&want, &made(&json!(["c", "a"]))), [Some(1), None]);
}
