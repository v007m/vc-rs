use std::sync::Arc;

use serde_json::{Value, json};
use vc_model::{Program, Segment};
use vc_template::FakeCx;
use vc_testkit::ScriptedRandom;

use super::{Maker, put};
use crate::mock_faults::Draws;
use crate::mock_fixture::{api, program};

const USERS: &str = r#"baseUrl: ${var.baseUrl}
vars: {userId: 1}
apis:
  - id: equals
    path: /a
    expect:
      body:
        equals: {ok: true, id: "${var.userId}", label: "user-${var.userId}", tags: [a, b], none: null}
  - id: matched
    path: /b
    expect:
      body:
        match:
          id: {$gt: 10}
          age: {$between: [18, 30]}
          small: {$lt: 5}
          name: {$startsWith: "Dr "}
          file: {$endsWith: .csv}
          email: {$format: email}
          kind: {$type: boolean}
          role: {$in: [admin, user]}
          scores: {$every: {$type: integer}}
          code: {$length: 6}
          notes: {$empty: true}
          filled: {$empty: false}
          both: {$allOf: [{$type: integer}, {$gte: 100}, {$lte: 100}]}
          either: {$anyOf: [{$eq: first}, {$eq: second}]}
          other: {$ne: 3}
          data.user.id: 7
          list[1].name: second
  - id: schema
    path: /c
    expect:
      body:
        schema: {type: object, required: [id, email], properties: {id: {type: integer, minimum: 3, maximum: 3}, email: {type: string}}}
  - id: fileSchema
    path: /d
    expect:
      body:
        schema: {$file: ../../schemas/user.json#/$defs/User}
  - id: both
    path: /e
    expect:
      body:
        equals: {id: 1, name: x}
        match:
          name: y
  - id: none
    path: /f
"#;

const SCHEMA: (&str, &[u8]) = (
    "schemas/user.json",
    br#"{"$defs": {"User": {"type": "object", "required": ["id"], "properties": {"id": {"const": "u-1"}}}}}"#,
);

fn made(program: &Program, id: &str) -> Option<Value> {
    let draws = Draws(Arc::new(ScriptedRandom::seeded(7)));
    let cx = FakeCx::new(&draws, 0);
    Maker { program, cx: &cx }.body_of(&api(program, id).expect)
}

fn field<'v>(body: &'v Value, name: &str) -> &'v Value {
    body.get(name).unwrap_or_else(|| panic!("no `{name}` in {body}"))
}

#[test]
fn equals_is_kept_as_written_and_its_references_are_filled() {
    let program = program(USERS, &[SCHEMA]);
    let body = made(&program, "users#equals").unwrap();
    assert_eq!(field(&body, "ok"), &json!(true));
    assert_eq!(field(&body, "tags"), &json!(["a", "b"]));
    assert_eq!(field(&body, "none"), &Value::Null);
    assert!(field(&body, "id").is_string());
    assert!(field(&body, "label").as_str().unwrap().starts_with("user-"));
}

#[test]
fn each_match_value_passes_its_matcher() {
    let program = program(USERS, &[SCHEMA]);
    let body = made(&program, "users#matched").unwrap();
    assert!(field(&body, "id").as_i64().unwrap() > 10);
    assert!((18..=30).contains(&field(&body, "age").as_i64().unwrap()));
    assert!(field(&body, "small").as_i64().unwrap() < 5);
    assert!(field(&body, "name").as_str().unwrap().starts_with("Dr "));
    let file = std::path::Path::new(field(&body, "file").as_str().unwrap());
    assert!(file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("csv")));
    assert!(field(&body, "email").as_str().unwrap().contains('@'));
    assert!(field(&body, "kind").is_boolean());
    assert_eq!(field(&body, "role"), "admin");
}

#[test]
fn each_list_text_and_combined_match_value_passes_its_matcher() {
    let program = program(USERS, &[SCHEMA]);
    let body = made(&program, "users#matched").unwrap();
    assert!(field(&body, "scores").as_array().unwrap().iter().all(Value::is_i64));
    assert_eq!(field(&body, "code").as_str().unwrap().chars().count(), 6);
    assert_eq!(field(&body, "notes"), "");
    assert_ne!(field(&body, "filled"), "");
    assert_eq!(field(&body, "both"), 100);
    assert_eq!(field(&body, "either"), "first");
    assert!(body.get("other").is_some());
}

#[test]
fn a_dotted_or_indexed_match_path_builds_the_objects_and_lists_on_its_way() {
    let program = program(USERS, &[SCHEMA]);
    let body = made(&program, "users#matched").unwrap();
    assert_eq!(body.pointer("/data/user/id"), Some(&json!(7)));
    assert_eq!(body.pointer("/list/1/name"), Some(&json!("second")));
    assert_eq!(body.pointer("/list/0"), Some(&Value::Null));
}

#[test]
fn a_schema_gives_a_value_that_fits_it_inline_or_in_a_file() {
    let program = program(USERS, &[SCHEMA]);
    let body = made(&program, "users#schema").unwrap();
    assert_eq!(field(&body, "id"), 3);
    assert!(field(&body, "email").as_str().unwrap().contains('@'));
    assert_eq!(made(&program, "users#fileSchema").unwrap(), json!({"id": "u-1"}));
}

#[test]
fn match_paths_are_set_over_the_equals_body() {
    let program = program(USERS, &[SCHEMA]);
    assert_eq!(made(&program, "users#both"), Some(json!({"id": 1, "name": "y"})));
}

#[test]
fn an_api_that_describes_no_body_gives_none() {
    let program = program(USERS, &[SCHEMA]);
    assert_eq!(made(&program, "users#none"), None);
}

#[test]
fn put_replaces_a_scalar_on_the_way_and_fills_every_item_of_a_wildcard() {
    let key = |name: &str| Segment::Key(name.to_owned());
    assert_eq!(put(json!({"a": 1}), &[key("a"), key("b")], json!(2)), json!({"a": {"b": 2}}));
    let all = put(json!({"items": [{}, {}]}), &[key("items"), Segment::All, key("ok")], json!(true));
    assert_eq!(all, json!({"items": [{"ok": true}, {"ok": true}]}));
    assert_eq!(put(Value::Null, &[], json!(5)), json!(5));
}
