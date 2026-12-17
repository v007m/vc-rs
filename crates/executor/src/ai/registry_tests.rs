use std::sync::Arc;

use serde_json::{Map, Value};
use vc_model::{AiFormatName, AiSpec};

use super::super::{AiAnswer, AiFormat, AiMismatch, AiStreamed};
use super::AiFormats;

fn spec(format: AiFormatName) -> AiSpec {
    AiSpec { format, price: None, paths: None }
}

#[derive(Debug)]
struct Fixed;

impl AiFormat for Fixed {
    fn name(&self) -> &'static str {
        "fixed"
    }

    fn whole(&self, _: &Value) -> Result<AiAnswer, AiMismatch> {
        Ok(AiAnswer { text: "fixed".to_owned(), ..AiAnswer::default() })
    }

    fn stream(&self, _: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        Err(AiMismatch::new("messages", "a whole body"))
    }
}

#[test]
fn the_standard_formats_are_found_by_their_name() {
    let formats = AiFormats::standard();
    // `openai-embeddings` gets its reader with the embedding scorer (E6 PR 5).
    for name in AiFormatName::ALL.into_iter().filter(|name| *name != AiFormatName::OpenaiEmbeddings) {
        assert_eq!(formats.format(&spec(name)).map(|format| format.name()), Some(name.key()));
    }
    assert!(AiFormats::default().format(&spec(AiFormatName::Gemini)).is_none());
}

#[test]
fn with_adds_a_format_or_replaces_one() {
    let formats = AiFormats::standard().with("gemini", |_| Arc::new(Fixed)).with("anthropic", |_| Arc::new(Fixed));
    for name in [AiFormatName::Gemini, AiFormatName::Anthropic] {
        let answer = formats.format(&spec(name)).unwrap().whole(&Value::Null).unwrap();
        assert_eq!(answer.text, "fixed");
    }
}
