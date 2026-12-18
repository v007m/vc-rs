//! `openai-embeddings`: the Embeddings api, read for its vectors (D1243). The answer has no
//! text; its vectors are `data[].embedding`, put in `index` order. It reads whole bodies only.

use serde_json::{Map, Value};
use vc_model::AiFormatName;

use super::normalise;
use super::{AiAnswer, AiFormat, AiMismatch, AiStreamed, AiUsage};

/// Reads `data`, one embedding per input.
#[derive(Debug)]
pub struct OpenaiEmbeddings;

impl AiFormat for OpenaiEmbeddings {
    fn name(&self) -> &'static str {
        AiFormatName::OpenaiEmbeddings.key()
    }

    fn whole(&self, body: &Value) -> Result<AiAnswer, AiMismatch> {
        if let Some(error) = body.get("error") {
            return Err(AiMismatch::reported("body.error", error));
        }
        let data = body["data"].as_array().ok_or_else(|| AiMismatch::new("body.data", "a list of embeddings"))?;
        let mut indexed = data.iter().enumerate().map(embedding).collect::<Result<Vec<_>, _>>()?;
        indexed.sort_by_key(|(index, _)| *index);
        let input_tokens = normalise::count(&body["usage"], "/prompt_tokens");
        Ok(AiAnswer {
            vectors: indexed.into_iter().map(|(_, vector)| vector).collect(),
            usage: AiUsage { input_tokens, ..AiUsage::default() },
            model: normalise::text(body, "model"),
            ..AiAnswer::default()
        })
    }

    fn stream(&self, _: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        Err(AiMismatch::new("messages", "a whole body: embeddings are not streamed"))
    }
}

/// The `at`th item's `index` (its place when it has none) and its vector of numbers.
fn embedding((at, item): (usize, &Value)) -> Result<(u64, Vec<f64>), AiMismatch> {
    let mismatch = || AiMismatch::new(format!("body.data[{at}].embedding"), "a list of numbers");
    let numbers = item["embedding"].as_array().ok_or_else(mismatch)?;
    let vector = numbers.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>().ok_or_else(mismatch)?;
    let index = item["index"].as_u64().or_else(|| u64::try_from(at).ok()).unwrap_or_default();
    Ok((index, vector))
}

#[cfg(test)]
#[path = "openai_embeddings_tests.rs"]
mod tests;
