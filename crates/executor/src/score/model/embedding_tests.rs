use serde_json::{Map, Value, json};

use super::{Embedding, cosine};
use crate::AiAnswer;
use crate::score::Scored;
use crate::score::model::{ModelInput, ModelScorer};

fn vectors(vectors: &[&[f64]]) -> Vec<AiAnswer> {
    vec![AiAnswer { vectors: vectors.iter().map(|vector| vector.to_vec()).collect(), ..AiAnswer::default() }]
}

fn read(answers: &[AiAnswer]) -> Scored {
    let config = Map::new();
    Embedding.read(&ModelInput::new(&json!("x"), &config, None), answers)
}

#[test]
fn it_asks_for_the_answer_and_expected_in_one_call() {
    let config: Map<String, Value> =
        json!({"expected": "Refunds take 5 to 7 days."}).as_object().cloned().unwrap_or_default();
    let asks = Embedding.ask(&ModelInput::new(&json!("Refunds take a week."), &config, None)).expect("asks");
    assert_eq!(asks.prompts, [json!({"texts": ["Refunds take a week.", "Refunds take 5 to 7 days."]})]);
    assert_eq!((asks.samples, asks.calls()), (1, 1));
    let none = Map::new();
    assert_eq!(Embedding.ask(&ModelInput::new(&json!("x"), &none, None)), Err("`expected` is missing".to_owned()));
    let listed: Map<String, Value> = json!({"expected": ["a"]}).as_object().cloned().unwrap_or_default();
    assert_eq!(Embedding.ask(&ModelInput::new(&json!("x"), &listed, None)), Err("`expected` is not text".to_owned()));
    assert!((Embedding.default_threshold(&ModelInput::new(&json!("x"), &none, None)) - 0.8).abs() < f64::EPSILON);
}

#[test]
fn equal_vectors_score_1_and_orthogonal_ones_0() {
    let Scored::Value { score, reason, raw } = read(&vectors(&[&[0.6, 0.8], &[0.6, 0.8]])) else { panic!("a score") };
    assert!((score - 1.0).abs() < 1e-12);
    assert_eq!(reason, "cosine 1.00");
    assert_eq!(raw["embedding"]["dimensions"], json!(2));
    assert!(raw["embedding"].get("vectors").is_none(), "vectors are never kept");
    let Scored::Value { score, .. } = read(&vectors(&[&[1.0, 0.0], &[0.0, 3.0]])) else { panic!("a score") };
    assert!(score.abs() < 1e-12);
}

#[test]
fn a_negative_cosine_is_clamped_to_0_and_kept_in_raw() {
    let Scored::Value { score, raw, .. } = read(&vectors(&[&[1.0, 1.0], &[-1.0, -1.0]])) else { panic!("a score") };
    assert!(score.abs() < f64::EPSILON);
    assert!((raw["embedding"]["cosine"].as_f64().unwrap_or_default() + 1.0).abs() < 1e-12);
}

#[test]
fn a_cosine_is_the_angle_whatever_the_lengths() {
    let measured = cosine(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]).expect("a cosine");
    assert!((measured - 1.0).abs() < 1e-12);
    let half = cosine(&[1.0, 0.0], &[1.0, 3.0_f64.sqrt()]).expect("a cosine");
    assert!((half - 0.5).abs() < 1e-12);
}

#[test]
fn mismatched_lengths_zero_vectors_and_the_wrong_count_are_errors() {
    assert_eq!(
        read(&vectors(&[&[1.0], &[1.0, 0.0]])),
        Scored::Error("the vectors differ in length: 1 and 2".to_owned())
    );
    let zeros = Scored::Error("a vector is empty, all zeros or not finite".to_owned());
    assert_eq!(read(&vectors(&[&[0.0, 0.0], &[1.0, 0.0]])), zeros);
    assert_eq!(read(&vectors(&[&[], &[]])), zeros);
    let one = Scored::Error("the embeddings api gave 1 vectors; it takes the two texts".to_owned());
    assert_eq!(read(&vectors(&[&[1.0]])), one);
    assert_eq!(read(&[]), Scored::Error("expected one answer, got 0".to_owned()));
}
