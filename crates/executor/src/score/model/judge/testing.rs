//! What the judge tests share: a rubric.

use std::collections::BTreeMap;

use vc_model::{Rubric, RubricExample, RubricId, RubricInput, RubricOutput};

/// The `supportTone` rubric of the E6 design, with `output` and `needs` as given.
pub fn rubric(output: RubricOutput, needs: &[RubricInput]) -> Rubric {
    let example = RubricExample {
        inputs: BTreeMap::from([(RubricInput::Answer, "Sorry for the wait.".to_owned())]),
        verdict: "pass".to_owned(),
        critique: Some("Polite.".to_owned()),
    };
    Rubric {
        id: RubricId::new("supportTone"),
        name: Some("Support tone".to_owned()),
        needs: needs.to_vec(),
        output,
        system: "You grade replies from a customer-support assistant for tone.\n".to_owned(),
        criteria: "Pass when the reply is polite.\nFail when it is curt.\n".to_owned(),
        steps: vec!["Read the reply once.".to_owned(), "Note any curt phrase.".to_owned()],
        examples: vec![example],
        preset: false,
    }
}
