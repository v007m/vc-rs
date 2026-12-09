use super::Yaml;

fn text(value: &str) -> Yaml {
    Yaml::Text(value.to_owned())
}

#[test]
fn maps_lists_and_scalars_keep_their_order_and_text() {
    let yaml = Yaml::parse("b: 2\na: [x, {y: true}]\nc: |\n  one\n  two\n").unwrap();
    let list = Yaml::List(vec![text("x"), Yaml::Map(vec![("y".to_owned(), text("true"))])]);
    let expected =
        Yaml::Map(vec![("b".to_owned(), text("2")), ("a".to_owned(), list), ("c".to_owned(), text("one\ntwo\n"))]);
    assert_eq!(yaml, expected);
    assert_eq!(yaml.get("b").and_then(Yaml::text), Some("2"));
    assert_eq!(yaml.get("a").and_then(Yaml::text), None, "a list has no text");
    assert_eq!(yaml.get("missing"), None);
    assert!(text("x").entries().is_empty(), "a scalar has no entries");
}

#[test]
fn json_reads_as_flow_yaml() {
    let yaml = Yaml::parse(r#"{"lesson": "matchers", "step": 2}"#).unwrap();
    assert_eq!(yaml.get("lesson").and_then(Yaml::text), Some("matchers"));
    assert_eq!(yaml.get("step").and_then(Yaml::text), Some("2"));
}

#[test]
fn bad_yaml_aliases_complex_keys_and_nothing_are_refused() {
    assert!(Yaml::parse("a: [b\n").unwrap_err().contains("line"), "a syntax error names its line");
    assert!(Yaml::parse("a: &x 1\nb: *x\n").unwrap_err().contains("alias"));
    assert!(Yaml::parse("? [a]\n: b\n").unwrap_err().contains("key"));
    assert!(Yaml::parse("").is_err(), "an empty file has no document");
}
