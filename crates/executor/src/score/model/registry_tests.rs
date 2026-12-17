use std::sync::Arc;

use serde_json::{Map, Value, json};
use vc_model::ScorerName;

use super::ModelScorers;
use crate::AiAnswer;
use crate::score::Scored;
use crate::score::model::{Asks, ModelInput, ModelScorer};

#[derive(Debug)]
struct Fixed;

impl ModelScorer for Fixed {
    fn default_threshold(&self, _input: &ModelInput<'_>) -> f64 {
        0.5
    }

    fn ask(&self, _input: &ModelInput<'_>) -> Result<Asks, String> {
        Ok(Asks::new(vec![Value::Null], 1))
    }

    fn read(&self, _input: &ModelInput<'_>, _answers: &[AiAnswer]) -> Scored {
        Scored::Unknown { reason: "fixed".to_owned(), raw: Value::Null }
    }
}

#[test]
fn judge_and_embedding_are_registered_by_their_written_names_and_only_they() {
    let scorers = ModelScorers::standard();
    for name in ScorerName::ALL {
        assert_eq!(scorers.get(name.key()).is_some(), name.is_model(), "{}", name.key());
    }
}

#[test]
fn a_model_scorer_added_under_a_name_replaces_the_one_there() {
    let scorers = ModelScorers::standard().with("judge", Arc::new(Fixed));
    let (of, config) = (json!("x"), Map::new());
    let input = ModelInput::new(&of, &config, None);
    let read = scorers.get("judge").map(|scorer| scorer.read(&input, &[]));
    assert_eq!(read, Some(Scored::Unknown { reason: "fixed".to_owned(), raw: Value::Null }));
}
