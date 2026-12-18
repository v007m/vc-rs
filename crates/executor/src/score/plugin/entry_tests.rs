use serde_json::{Map, Value, json};
use vc_model::PluginScorerOf;

use super::{Read, is_data, masked};
use crate::Redactor;

const SECRET: &str = "Kd4R-8wNq-Yb6T-2hVz-Jc5M";

fn read(of: Value, config: &Value) -> Read {
    Read { of, config: config.as_object().cloned().unwrap_or_else(Map::new) }
}

fn redactor() -> Redactor {
    let redactor = Redactor::new(&[]);
    redactor.hide_values([SECRET]);
    redactor
}

#[test]
fn a_secret_in_of_or_a_key_reaches_no_plugin() {
    let given = read(json!(format!("token {SECRET}")), &json!({"prompt": format!("say {SECRET}")}));
    let sent = masked(&redactor(), PluginScorerOf::Text, given);
    assert_eq!(sent.of, json!("token ••••"));
    assert_eq!(sent.config["prompt"], json!("say ••••"));
}

#[test]
fn media_data_is_left_as_it_is_and_a_media_url_is_masked() {
    let data = format!("data:image/png;base64,{SECRET}");
    let sent = masked(&redactor(), PluginScorerOf::Image, read(json!(data), &json!({})));
    assert_eq!(sent.of, json!(data), "masking would corrupt binary data");
    let url = format!("https://img.test/a.png?sig={SECRET}");
    let sent = masked(&redactor(), PluginScorerOf::Audio, read(json!(url), &json!({})));
    assert_eq!(sent.of, json!("https://img.test/a.png?sig=••••"));
    let sent = masked(&redactor(), PluginScorerOf::Value, read(json!({"k": SECRET}), &json!({})));
    assert_eq!(sent.of, json!({"k": "••••"}), "a value is no media");
}

#[test]
fn only_an_image_or_audio_that_is_no_url_is_data() {
    assert!(is_data(PluginScorerOf::Image, &json!("iVBORw0KGgo=")));
    assert!(is_data(PluginScorerOf::Audio, &json!({"not": "text"})));
    assert!(!is_data(PluginScorerOf::Image, &json!("http://img.test/a.png")));
    assert!(!is_data(PluginScorerOf::Text, &json!("iVBORw0KGgo=")));
}
