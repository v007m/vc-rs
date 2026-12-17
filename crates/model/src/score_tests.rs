use indexmap::IndexMap;
use serde_json::Number;

use super::{ScoreSpec, ScorerName, Verdict};
use crate::TemplateValue;

#[test]
fn every_scorer_is_listed_once_and_read_back_from_its_key() {
    let listed = |scorer: ScorerName| match scorer {
        ScorerName::Match
        | ScorerName::Numeric
        | ScorerName::Similarity
        | ScorerName::ToolCalls
        | ScorerName::Trajectory
        | ScorerName::Constraints
        | ScorerName::Refusal
        | ScorerName::Leak
        | ScorerName::Choice => ScorerName::ALL.iter().filter(|other| **other == scorer).count(),
    };
    for scorer in ScorerName::ALL {
        assert_eq!((listed(scorer), ScorerName::from_key(scorer.key())), (1, Some(scorer)), "{scorer:?}");
    }
    assert_eq!(ScorerName::from_key("contains"), None, "the plan's `contains` is `match` with `mode: contains`");
    assert_eq!(ScorerName::from_key("ToolCalls"), None, "keys are case-sensitive");
}

#[test]
fn every_required_key_and_mode_belongs_to_its_scorer_and_each_reads_a_default_of() {
    for scorer in ScorerName::ALL {
        let keys = scorer.keys();
        assert!(keys.required.iter().all(|key| keys.allowed.contains(key)), "{scorer:?}");
        assert_eq!(keys.modes.is_empty(), !keys.allowed.contains(&"mode"), "{scorer:?}");
        assert!(matches!(keys.of, Some("ai.text" | "ai.toolCalls")), "{scorer:?}");
    }
    let calls = |scorer: ScorerName| scorer.keys().of == Some("ai.toolCalls");
    let reading_calls: Vec<_> = ScorerName::ALL.into_iter().filter(|scorer| calls(*scorer)).collect();
    assert_eq!(reading_calls, [ScorerName::ToolCalls, ScorerName::Trajectory]);
    assert_eq!(ScorerName::Match.keys().modes, ["exact", "normalised", "contains", "regex"]);
    assert!(ScorerName::Constraints.keys().required.is_empty(), "one instruction is required, checked in link");
}

fn spec(threshold: Option<f64>, weight: f64) -> ScoreSpec {
    let number = |n: f64| Number::from_f64(n).unwrap_or_else(|| Number::from(0));
    ScoreSpec {
        scorer: ScorerName::Match,
        of: TemplateValue::Null,
        config: IndexMap::from([("value".to_owned(), TemplateValue::Bool(true))]),
        threshold: threshold.map(number),
        weight: number(weight),
    }
}

#[test]
fn an_entry_gates_only_with_a_threshold_and_a_weight_that_is_not_zero() {
    assert!(spec(Some(0.5), 1.0).gates());
    assert!(spec(Some(0.0), 0.25).gates(), "a threshold of 0 still gates; it passes every score");
    assert!(!spec(None, 1.0).gates(), "D1151: no threshold is measured only");
    assert!(!spec(Some(1.0), 0.0).gates(), "D1151: weight 0 is measured only");
    let entry = spec(None, 1.0);
    assert_eq!(entry.values().collect::<Vec<_>>(), [&TemplateValue::Null, &TemplateValue::Bool(true)]);
}

#[test]
fn a_spec_reads_back_from_json_and_verdicts_have_their_words() {
    let entry = spec(Some(0.75), 2.0);
    let text = serde_json::to_string(&entry).unwrap_or_default();
    assert_eq!(serde_json::from_str::<ScoreSpec>(&text).ok(), Some(entry));
    let words = [Verdict::Pass, Verdict::Fail, Verdict::Unknown, Verdict::Error].map(Verdict::key);
    assert_eq!(words, ["pass", "fail", "unknown", "error"]);
}
