use serde_json::json;
use vc_model::{AiFormatName, AiSpec, PluginFormatRef};

use super::Pending;
use crate::ai::{AiFormat, AiFormats};

#[test]
fn a_plugin_format_reads_nothing_itself_and_cannot_converse() {
    let spec = AiSpec {
        format: AiFormatName::Plugin,
        price: None,
        paths: None,
        plugin: Some(PluginFormatRef { plugin: "geminiArray".to_owned(), name: "gemini-array".to_owned() }),
    };
    let format = AiFormats::standard().format(&spec).expect("every plugin format has the placeholder");
    assert_eq!(format.name(), "plugin");
    let unread = format.whole(&json!({"text": "hi"})).unwrap_err();
    assert_eq!(unread.to_string(), "`body`: expected an answer its format plugin reads");
    assert!(Pending.stream(&[]).is_err());
    assert!(format.turns().is_none(), "a loop on it is refused");
}
