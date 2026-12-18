use serde_json::{Number, json};
use vc_model::{
    ActionId, CheckKind, CheckResult, Config, Event, Origin, OwnerKey, Path, Pos, RedactRule, Score, Segment,
    SourceFileId, SourceSpan, Verdict,
};

use crate::Redactor;

fn configured() -> Redactor {
    let config = Config {
        redact_fields: vec!["password".to_owned()],
        redact_rules: vec![RedactRule::Regex(r"\d{3}-\d{2}-\d{4}".to_owned())],
        ..Config::default()
    };
    let redactor = Redactor::for_config(&config);
    redactor.hide_values(["s3cr3t-key"]);
    redactor
}

/// A failed score whose reason and detail hold a secret value, a hidden field and a rule match.
fn leaky() -> CheckResult {
    let score = Score {
        scorer: "match".to_owned(),
        value: Number::from_f64(0.0),
        verdict: Verdict::Fail,
        reason: "the answer does not match \"s3cr3t-key\" or 123-45-6789".to_owned(),
        raw: json!({"read": "s3cr3t-key", "password": "pw-1", "ssn": "123-45-6789"}),
        threshold: Some(Number::from(1)),
        weight: Number::from(1),
        gates: true,
    };
    CheckResult {
        kind: CheckKind::Score,
        target: Some(Path { segments: vec![Segment::Key("exact".to_owned())] }),
        origin: Origin::Action(ActionId::new(0)),
        span: SourceSpan::new(SourceFileId::new(0), Pos::new(1, 1, 0), Pos::new(1, 1, 0)),
        passed: false,
        expected: json!({"$gte": 1}),
        actual: Some(json!(0.0)),
        diff: None,
        error: None,
        code: Some("V5145".to_owned()),
        score: Some(score),
    }
}

fn score_of(check: &CheckResult) -> &Score {
    check.score.as_ref().expect("the check keeps its score")
}

#[test]
fn a_score_gets_the_built_in_masking_in_its_reason_and_raw() {
    let masked = configured().check(leaky());
    let score = score_of(&masked);
    assert!(!score.reason.contains("s3cr3t-key"), "{}", score.reason);
    assert_eq!(score.raw["read"], json!(crate::MASKED));
    assert_eq!(score.raw["password"], json!(crate::MASKED));
    assert_eq!(score.raw["ssn"], json!("123-45-6789"), "the rules run on the event only");
    assert_eq!((score.verdict, score.gates), (Verdict::Fail, true));
}

#[tokio::test]
async fn a_score_event_gets_the_built_in_masking_and_the_rules() {
    let (action, owner) = (ActionId::new(0), OwnerKey::Run);
    let event = configured().event(Event::CheckEvaluated { action, owner, check: Box::new(leaky()) }).await;
    let Event::CheckEvaluated { check, .. } = event else { panic!("{event:?}") };
    let shown = serde_json::to_string(&score_of(&check)).unwrap_or_default();
    for leak in ["s3cr3t-key", "pw-1", "123-45-6789"] {
        assert!(!shown.contains(leak), "{leak} in {shown}");
    }
    assert_eq!(score_of(&check).value, Number::from_f64(0.0));
}

#[test]
fn a_check_without_a_score_keeps_none() {
    let check = CheckResult { score: None, ..leaky() };
    assert_eq!(configured().check(check).score, None);
}
