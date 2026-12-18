use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{Pieces, args, calls, data, finish, sum};

#[test]
fn finish_reasons_map_to_the_normalised_names_or_pass_through() {
    let read = |raw: Value| finish(&raw);
    assert_eq!(read(json!("end_turn")).as_deref(), Some("stop"));
    assert_eq!(read(json!("stop_sequence")).as_deref(), Some("stop"));
    assert_eq!(read(json!("max_tokens")).as_deref(), Some("length"));
    assert_eq!(read(json!("tool_use")).as_deref(), Some("tool_calls"));
    assert_eq!(read(json!("content_filter")).as_deref(), Some("content_filter"));
    assert_eq!(read(json!("refusal")).as_deref(), Some("refusal"), "no normalised name: as sent");
    assert_eq!(read(Value::Null), None);
}

#[test]
fn args_are_an_object_unless_the_text_is_not_json() {
    assert_eq!(args(&json!("{\"a\": 1}")), json!({"a": 1}));
    assert_eq!(args(&json!("  ")), json!({}));
    assert_eq!(args(&Value::Null), json!({}));
    assert_eq!(args(&json!({"b": 2})), json!({"b": 2}));
    assert_eq!(args(&json!("{\"a\": ")), json!("{\"a\": "), "a cut-off call keeps its text");
}

#[test]
fn sums_count_what_is_there() {
    assert_eq!(sum(&[Some(2), None, Some(3)]), Some(5));
    assert_eq!(sum(&[None, None]), None);
    assert_eq!(sum(&[Some(u64::MAX), Some(1)]), Some(u64::MAX));
}

#[test]
fn only_json_object_data_is_read() {
    let message = |value: Value| json!({"event": "message", "data": value}).as_object().cloned().unwrap();
    assert!(data(&message(json!({"choices": []}))).is_some());
    assert!(data(&message(json!("[DONE]"))).is_none());
    assert!(data(&message(json!([1, 2]))).is_none());
}

#[test]
fn pieces_keep_the_first_id_and_name_and_join_the_arguments() {
    let mut pieces = BTreeMap::new();
    let first: &mut Pieces = pieces.entry(0).or_default();
    first.add((&json!("call_1"), &json!("weather")), &json!("{\"city\""));
    first.add((&Value::Null, &json!("")), &json!(": \"Oslo\"}"));
    let [call] = calls(pieces, "here").unwrap().try_into().unwrap();
    assert_eq!(
        (call.id.as_deref(), call.name.as_str(), call.args),
        (Some("call_1"), "weather", json!({"city": "Oslo"}))
    );
    let nameless = BTreeMap::from([(0, Pieces::default())]);
    assert_eq!(calls(nameless, "here").unwrap_err().path, "here");
}
