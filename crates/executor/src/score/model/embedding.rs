//! `embedding` (D1243): how close the answer is to `expected` by the cosine of their embeddings,
//! both sent in one call through `${prompt.texts}`. The vectors are never kept.

use serde_json::json;

use super::super::{Scored, read};
use super::{Asks, ModelInput, ModelScorer};
use crate::AiAnswer;

/// The threshold when the entry writes none; the docs say to calibrate it per model (D1243).
const DEFAULT_THRESHOLD: f64 = 0.8;

/// The `embedding` scorer.
#[derive(Debug)]
pub struct Embedding;

impl ModelScorer for Embedding {
    fn default_threshold(&self, _input: &ModelInput<'_>) -> f64 {
        DEFAULT_THRESHOLD
    }

    fn ask(&self, input: &ModelInput<'_>) -> Result<Asks, String> {
        let answer = read::text(input.of)?;
        let expected = input.config.get("expected").ok_or("`expected` is missing")?;
        let expected = read::text(expected).map_err(|_| "`expected` is not text".to_owned())?;
        Ok(Asks::new(vec![json!({"texts": [answer, expected]})], 1))
    }

    fn read(&self, _input: &ModelInput<'_>, answers: &[AiAnswer]) -> Scored {
        scored(answers).unwrap_or_else(Scored::Error)
    }
}

fn scored(answers: &[AiAnswer]) -> Result<Scored, String> {
    let [answer] = answers else { return Err(format!("expected one answer, got {}", answers.len())) };
    let [of, expected] = answer.vectors.as_slice() else {
        return Err(format!("the embeddings api gave {} vectors; it takes the two texts", answer.vectors.len()));
    };
    let cosine = cosine(of, expected)?;
    let score = cosine.max(0.0);
    let raw = json!({"embedding": {"cosine": cosine, "dimensions": of.len()}});
    Ok(Scored::Value { score, reason: format!("cosine {score:.2}"), raw })
}

/// The cosine of the angle between `a` and `b`, from -1 to 1.
///
/// # Errors
///
/// When they differ in length, are empty, or one is all zeros.
pub fn cosine(a: &[f64], b: &[f64]) -> Result<f64, String> {
    if a.len() != b.len() {
        return Err(format!("the vectors differ in length: {} and {}", a.len(), b.len()));
    }
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let scale = norm(a) * norm(b);
    if !scale.is_normal() || !dot.is_finite() {
        return Err("a vector is empty, all zeros or not finite".to_owned());
    }
    Ok((dot / scale).clamp(-1.0, 1.0))
}

#[cfg(test)]
#[path = "embedding_tests.rs"]
mod tests;
