use serde_json::{Map, Value, json};

use super::{flag, number, quoted, text, texts, word};

fn config(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

#[test]
fn of_reads_text_and_a_number_or_bool_as_its_json_text() {
    assert_eq!(text(&json!("Paris")), Ok("Paris".to_owned()));
    assert_eq!(text(&json!(42)), Ok("42".to_owned()));
    assert_eq!(text(&json!(true)), Ok("true".to_owned()));
    assert_eq!(text(&json!([1])), Err("`of` is a list; a text scorer reads text".to_owned()));
    assert_eq!(text(&json!({"a": 1})), Err("`of` is a map; a text scorer reads text".to_owned()));
    assert_eq!(text(&Value::Null), Err("`of` is null; a text scorer reads text".to_owned()));
}

#[test]
fn texts_read_one_value_or_a_list() {
    let config = config(json!({"one": "a", "many": ["a", 2], "none": [], "map": {"a": 1}, "bad": [[1]]}));
    assert_eq!(texts(&config, "one"), Ok(vec!["a".to_owned()]));
    assert_eq!(texts(&config, "many"), Ok(vec!["a".to_owned(), "2".to_owned()]));
    assert_eq!(texts(&config, "none"), Err("`none` is an empty list".to_owned()));
    assert_eq!(texts(&config, "map"), Err("`map` is a map; it takes text or a list of text".to_owned()));
    assert_eq!(texts(&config, "bad"), Err("`bad` is a list; it takes text or a list of text".to_owned()));
    assert_eq!(texts(&config, "gone"), Err("`gone` is missing".to_owned()));
}

#[test]
fn numbers_read_a_number_or_numeric_text_with_a_default() {
    let config = config(json!({"n": 2.5, "t": " 7 ", "word": "seven", "flag": true}));
    assert_eq!(number(&config, "n", None), Ok(2.5));
    assert_eq!(number(&config, "t", None), Ok(7.0));
    assert_eq!(number(&config, "gone", Some(0.0)), Ok(0.0));
    assert_eq!(number(&config, "gone", None), Err("`gone` is missing".to_owned()));
    assert_eq!(number(&config, "word", None), Err("`word` is not a number".to_owned()));
    assert_eq!(number(&config, "flag", None), Err("`flag` is not a number".to_owned()));
}

#[test]
fn flags_and_words_read_with_their_defaults() {
    let config = config(json!({"yes": true, "text": "false", "odd": 1, "mode": "regex"}));
    assert_eq!(flag(&config, "yes", false), Ok(true));
    assert_eq!(flag(&config, "text", true), Ok(false));
    assert_eq!(flag(&config, "gone", true), Ok(true));
    assert!(flag(&config, "odd", true).is_err());
    assert_eq!(word(&config, "mode", "exact"), Ok("regex"));
    assert_eq!(word(&config, "gone", "exact"), Ok("exact"));
    assert_eq!(word(&config, "odd", "exact"), Err("`odd` is a number; it takes a word".to_owned()));
}

#[test]
fn reasons_quote_one_value_or_the_list() {
    assert_eq!(quoted(&["Paris".to_owned()]), "\"Paris\"");
    assert_eq!(quoted(&["a".to_owned(), "b".to_owned()]), "one of [\"a\",\"b\"]");
}
