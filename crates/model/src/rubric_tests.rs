use serde_json::json;

use super::{JudgeMode, RubricId, RubricInput, RubricLabel, RubricOutput};

#[test]
fn each_input_and_mode_reads_back_from_its_word() {
    for input in RubricInput::ALL {
        assert_eq!(RubricInput::from_key(input.key()), Some(input));
    }
    for mode in JudgeMode::ALL {
        assert_eq!(JudgeMode::from_key(mode.key()), Some(mode));
    }
    assert_eq!(RubricInput::from_key("Answer"), None, "words are case-sensitive");
    assert_eq!(JudgeMode::default(), JudgeMode::Single);
}

#[test]
fn an_output_serialises_by_its_kind() {
    let labels = RubricOutput::Labels { labels: vec![RubricLabel { word: "partial".to_owned(), score: 0.5 }] };
    let written = |output: &RubricOutput| serde_json::to_value(output).unwrap();
    assert_eq!(written(&RubricOutput::PassFail), json!({"kind": "passFail"}));
    assert_eq!(written(&RubricOutput::Scale { min: 1, max: 5 }), json!({"kind": "scale", "min": 1, "max": 5}));
    assert_eq!(written(&labels), json!({"kind": "labels", "labels": [{"word": "partial", "score": 0.5}]}));
    assert_eq!(serde_json::to_value(RubricId::new("supportTone")).unwrap(), json!("supportTone"));
}
