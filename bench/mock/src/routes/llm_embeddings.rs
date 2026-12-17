//! `POST /v1/embeddings`: `OpenAI`'s Embeddings api with deterministic vectors (E6, D1253). Each
//! input's vector is a 64-dimension hashed bag of words: every lower-cased word adds 1 at
//! FNV-1a(word) mod 64, then the vector is scaled to length 1. Equal texts give a cosine of 1;
//! texts that share no word give one near 0.

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::llm::{self, Break, LlmQuery};

/// How many numbers each vector has.
pub const DIMENSIONS: usize = 64;

pub fn routes() -> Router {
    Router::new().route("/v1/embeddings", routing::post(embeddings))
}

async fn embeddings(Query(query): Query<LlmQuery>, Json(body): Json<Value>) -> Response {
    let Some(inputs) = inputs(&body["input"]) else {
        let error =
            json!({"error": {"message": "`input` takes text or a list of text", "type": "invalid_request_error"}});
        return (StatusCode::BAD_REQUEST, Json(error)).into_response();
    };
    if query.broken == Some(Break::Shape) {
        return llm::shapeless(false);
    }
    let data: Vec<Value> = inputs
        .iter()
        .enumerate()
        .map(|(index, text)| json!({"object": "embedding", "index": index, "embedding": vector(text)}))
        .collect();
    let words: usize = inputs.iter().map(|text| text.split_whitespace().count()).sum();
    let usage = json!({"prompt_tokens": words, "total_tokens": words});
    let answer = json!({"object": "list", "data": data, "model": body["model"].as_str().unwrap_or("mock")});
    Json(llm::set(answer, "usage", (query.broken != Some(Break::Usage)).then_some(usage))).into_response()
}

/// `input`: one text, or a list of texts.
fn inputs(input: &Value) -> Option<Vec<String>> {
    match input {
        Value::String(text) => Some(vec![text.clone()]),
        Value::Array(texts) => texts.iter().map(|text| text.as_str().map(str::to_owned)).collect(),
        _ => None,
    }
}

/// `text`'s hashed bag of words, scaled to length 1; all zeros for a text with no word.
pub fn vector(text: &str) -> Vec<f64> {
    let mut vector = vec![0.0; DIMENSIONS];
    let words = text.split_whitespace().map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase());
    for word in words.filter(|word| !word.is_empty()) {
        if let Some(slot) = vector.get_mut(bucket(&word)) {
            *slot += 1.0;
        }
    }
    let length = vector.iter().map(|x| x * x).sum::<f64>().sqrt();
    if length > 0.0 {
        for x in &mut vector {
            *x /= length;
        }
    }
    vector
}

/// FNV-1a of `word`, mod [`DIMENSIONS`].
fn bucket(word: &str) -> usize {
    let hash = word
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    usize::try_from(hash % 64).unwrap_or_default()
}
