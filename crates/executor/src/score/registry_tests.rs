use std::sync::Arc;

use serde_json::{Map, Value, json};
use vc_model::ScorerName;

use super::Scorers;
use crate::score::{ScoreInput, Scored, Scorer};

#[derive(Debug)]
struct Always;

impl Scorer for Always {
    fn default_threshold(&self, _config: &Map<String, Value>) -> f64 {
        0.5
    }

    fn score(&self, _input: &ScoreInput<'_>) -> Scored {
        Scored::binary(true, "always".to_owned(), Value::Null)
    }
}

#[test]
fn the_standard_scorers_are_registered_by_their_written_names() {
    let scorers = Scorers::standard();
    let built = [
        ScorerName::Match,
        ScorerName::Numeric,
        ScorerName::Choice,
        ScorerName::Similarity,
        ScorerName::ToolCalls,
        ScorerName::Trajectory,
        ScorerName::Constraints,
        ScorerName::Refusal,
        ScorerName::Leak,
    ];
    for name in built {
        assert!(scorers.get(name.key()).is_some(), "{}", name.key());
    }
    assert!(scorers.get("nope").is_none());
}

#[test]
fn a_scorer_added_under_a_name_replaces_the_one_there() {
    let scorers = Scorers::standard().with("match", Arc::new(Always));
    let config = Map::new();
    let scored = scorers.get("match").map(|scorer| scorer.score(&ScoreInput::new(&json!("x"), &config)));
    assert_eq!(scored, Some(Scored::binary(true, "always".to_owned(), Value::Null)));
}
