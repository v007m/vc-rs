use indexmap::IndexMap;
use serde_json::Number;

use super::{Score, ScoreSpec, ScorerName, Verdict};
use crate::{PluginScoreRef, PluginScorerOf, TemplateValue};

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
        | ScorerName::Choice
        | ScorerName::Judge
        | ScorerName::Embedding => ScorerName::ALL.iter().filter(|other| **other == scorer).count(),
        ScorerName::Plugin => 0,
    };
    for scorer in ScorerName::ALL {
        assert_eq!((listed(scorer), ScorerName::from_key(scorer.key())), (1, Some(scorer)), "{scorer:?}");
    }
    assert_eq!(ScorerName::from_key("contains"), None, "the plan's `contains` is `match` with `mode: contains`");
    assert_eq!(ScorerName::from_key("ToolCalls"), None, "keys are case-sensitive");
    assert_eq!(ScorerName::from_key(ScorerName::Plugin.key()), None, "the plugin facet is never written (D1407)");
    assert!(!ScorerName::ALL.contains(&ScorerName::Plugin));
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

#[test]
fn only_judge_and_embedding_ask_a_model_and_each_names_its_api() {
    let models: Vec<_> = ScorerName::ALL.into_iter().filter(|scorer| scorer.is_model()).collect();
    assert_eq!(models, [ScorerName::Judge, ScorerName::Embedding]);
    assert_eq!(ScorerName::Judge.keys().required, ["judge", "rubric"]);
    assert_eq!(ScorerName::Judge.keys().modes, ["single", "reference", "pairwise"]);
    assert_eq!(ScorerName::Embedding.keys().required, ["api", "expected"]);
}

fn spec(threshold: Option<f64>, weight: f64) -> ScoreSpec {
    let number = |n: f64| Number::from_f64(n).unwrap_or_else(|| Number::from(0));
    ScoreSpec {
        scorer: ScorerName::Match,
        of: TemplateValue::Null,
        config: IndexMap::from([("value".to_owned(), TemplateValue::Bool(true))]),
        threshold: threshold.map(number),
        weight: number(weight),
        model: None,
        plugin: None,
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

/// A score's failure reads as the syntax reference shows it: the value in its shortest form and
/// the scorer's reason after it (D1227).
#[test]
fn a_score_check_reads_its_value_shortest_with_its_reason() {
    use crate::{ActionId, CheckKind, CheckResult, Origin, Pos, SourceFileId, SourceSpan, check_detail};
    let score = super::Score {
        scorer: "match".to_owned(),
        value: Number::from_f64(0.0),
        verdict: Verdict::Fail,
        reason: "the answer does not match \"Paris\"".to_owned(),
        raw: serde_json::Value::Null,
        threshold: None,
        weight: Number::from(1),
        gates: true,
    };
    let check = CheckResult {
        kind: CheckKind::Score,
        target: None,
        origin: Origin::Action(ActionId::new(0)),
        span: SourceSpan::new(SourceFileId::new(0), Pos::new(1, 1, 0), Pos::new(1, 1, 0)),
        passed: false,
        expected: serde_json::json!({"$gte": 1}),
        actual: Some(serde_json::json!(0.0)),
        diff: None,
        error: None,
        code: Some("V5145".to_owned()),
        score: Some(score),
    };
    assert_eq!(check_detail(&check), r#"expected {"$gte":1}, got 0 (the answer does not match "Paris")"#);
    assert_eq!(super::Score::rounded(check.score.as_ref().and_then(|score| score.value.as_ref())), "0.00");
    assert_eq!(super::Score::rounded(Number::from_f64(0.825).as_ref()), "0.82");
    assert_eq!(super::Score::rounded(None), "error");
    assert_eq!(CheckKind::Score.readout(&serde_json::json!(0.82)).as_deref(), Some("0.82"));
    let other = CheckResult { kind: CheckKind::Status, score: None, ..check };
    assert_eq!(check_detail(&other), r#"expected {"$gte":1}, got 0.0"#, "only a score drops the `.0`");
}

/// An unknown score shows as `unknown`, not as an error, and a model scorer's block says when
/// its verdict was read from the verdict cache (D1247, D1289).
#[test]
fn an_unknown_score_shows_its_word_and_a_cached_block_is_seen() {
    use serde_json::json;
    assert_eq!(super::Score::shown(None, Verdict::Unknown), "unknown");
    assert_eq!(super::Score::shown(None, Verdict::Error), "error");
    assert_eq!(super::Score::shown(Number::from_f64(0.5).as_ref(), Verdict::Fail), "0.50");
    assert!(super::Score::cached(&json!({"judge": {"cached": true, "calls": 1}})));
    assert!(super::Score::cached(&json!({"embedding": {"cached": true}})));
    assert!(!super::Score::cached(&json!({"judge": {"cached": false}})));
    assert!(!super::Score::cached(&json!({"matched": "cached"})));
    assert!(!super::Score::cached(&serde_json::Value::Null));
}

#[test]
fn a_judge_score_is_a_models_and_tells_when_it_is_unknown() {
    let judged = super::Score {
        scorer: "judge".to_owned(),
        value: None,
        verdict: Verdict::Unknown,
        reason: String::new(),
        raw: serde_json::Value::Null,
        threshold: None,
        weight: Number::from(1),
        gates: true,
    };
    assert!(judged.by_model() && judged.is_unknown());
    let matched = super::Score { scorer: "match".to_owned(), verdict: Verdict::Pass, ..judged };
    assert!(!matched.by_model() && !matched.is_unknown());
}

#[test]
fn a_plugin_score_settles_later_takes_no_built_in_key_and_reads_its_plugin_s_categories() {
    let keys = ScorerName::Plugin.keys();
    assert_eq!((keys.allowed, keys.required, keys.of), (&[][..], &[][..], None));
    assert_eq!(keys.category, "/plugin/categories/*");
    assert!(ScorerName::Plugin.settles_later() && !ScorerName::Plugin.is_model());
    let later: Vec<_> = ScorerName::ALL.into_iter().filter(|scorer| scorer.settles_later()).collect();
    assert_eq!(later, [ScorerName::Judge, ScorerName::Embedding], "every model scorer settles later, as before");
}

#[test]
fn a_plugin_entry_is_named_after_its_scorer_and_reads_back_from_json() {
    let plugin = PluginScoreRef { plugin: "guard".to_owned(), name: "toxicity".to_owned(), of: PluginScorerOf::Text };
    let entry = ScoreSpec { scorer: ScorerName::Plugin, plugin: Some(plugin), ..spec(Some(0.5), 1.0) };
    assert_eq!(entry.name(), "toxicity");
    assert_eq!(spec(None, 1.0).name(), "match");
    let text = serde_json::to_string(&entry).unwrap_or_default();
    assert_eq!(serde_json::from_str::<ScoreSpec>(&text).ok(), Some(entry));
    let built_in = serde_json::to_string(&spec(None, 1.0)).unwrap_or_default();
    let older = built_in.replace(r#","plugin":null"#, "");
    assert_ne!(older, built_in, "an older program has no `plugin`");
    assert_eq!(serde_json::from_str::<ScoreSpec>(&older).ok(), Some(spec(None, 1.0)));
}

#[test]
fn a_score_from_a_scorer_no_built_in_names_is_a_plugin_s_with_the_plugin_s_category_pointer() {
    let score = |scorer: &str| Score {
        scorer: scorer.to_owned(),
        value: None,
        verdict: Verdict::Error,
        reason: String::new(),
        raw: serde_json::Value::Null,
        threshold: None,
        weight: Number::from(1),
        gates: true,
    };
    assert!(score("toxicity").by_plugin() && !score("toxicity").by_model(), "an errored one too: its raw is null");
    assert_eq!(score("toxicity").category_pointer(), "/plugin/categories/*");
    assert!(!score("judge").by_plugin());
    assert_eq!(score("judge").category_pointer(), "/judge/samples/*/verdict");
    assert_eq!(score("choice").category_pointer(), "/extracted");
    assert_eq!(score("match").category_pointer(), "");
    assert!(Score::cached(&serde_json::json!({"plugin": {"cached": true}})));
}
