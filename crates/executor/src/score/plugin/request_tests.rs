use std::time::Duration;

use serde_json::{Map, Value, json};
use vc_interfaces::PluginScorer;
use vc_model::PluginScorerOf;

use super::{PARAMS_CAP, params};

fn scorer(of: PluginScorerOf) -> PluginScorer {
    PluginScorer {
        name: "toxicity".into(),
        of,
        threshold: None,
        timeout: Duration::from_secs(5),
        cache: true,
        schema: json!({"type": "object"}),
    }
}

fn config() -> Map<String, Value> {
    Map::from_iter([("attributes".to_owned(), json!(["insult"]))])
}

#[test]
fn a_text_scorer_is_sent_the_scorer_its_text_its_keys_and_its_deadline_and_nothing_else() {
    let sent = params(&scorer(PluginScorerOf::Text), (&json!("Katherine Johnson"), &config()));
    let expected = json!({"scorer": "toxicity", "of": "Katherine Johnson", "config": {"attributes": ["insult"]}, "timeoutMs": 5000});
    assert_eq!(sent, Ok(expected));
    let number = params(&scorer(PluginScorerOf::Text), (&json!(42), &Map::new())).unwrap();
    assert_eq!((number["of"].clone(), number["config"].clone()), (json!("42"), json!({})), "a number is its JSON text");
}

#[test]
fn each_kind_takes_its_own_of() {
    let calls = json!([{"name": "lookup", "args": {}}]);
    assert_eq!(params(&scorer(PluginScorerOf::ToolCalls), (&calls, &Map::new())).unwrap()["of"], calls);
    let value = json!({"answer": [1, 2]});
    assert_eq!(params(&scorer(PluginScorerOf::Value), (&value, &Map::new())).unwrap()["of"], value);
    let image = params(&scorer(PluginScorerOf::Image), (&json!("https://x/a.png"), &Map::new())).unwrap();
    assert_eq!(image["of"], json!({"kind": "image", "url": "https://x/a.png"}));
    let audio = params(&scorer(PluginScorerOf::Audio), (&json!("http://x/a.wav"), &Map::new())).unwrap();
    assert_eq!(audio["of"]["kind"], "audio");
}

#[test]
fn an_of_its_kind_does_not_take_is_refused() {
    let refused = |of: PluginScorerOf, value: Value| params(&scorer(of), (&value, &Map::new())).unwrap_err();
    assert_eq!(refused(PluginScorerOf::Text, json!({"a": 1})), "`of` is a map; a text scorer reads text");
    assert_eq!(refused(PluginScorerOf::ToolCalls, json!("x")), "`of` is text; a tool-calls scorer reads a list");
    assert!(refused(PluginScorerOf::Image, json!(1)).starts_with("`of` is not an image"));
}

#[test]
fn params_over_the_message_cap_are_not_sent() {
    let big = json!("a".repeat(PARAMS_CAP));
    let error = params(&scorer(PluginScorerOf::Value), (&big, &Map::new())).unwrap_err();
    assert!(error.contains("over the plugin message cap"), "{error}");
}
