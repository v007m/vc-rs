use serde_json::json;
use vc_contracts::engine::v1 as wire;
use vc_engine::{ErrorKind, LoadAi, LoadBreach, LoadEnding, LoadReport, LoadScore, LoadTestReport};

use super::load_report;

#[test]
fn a_breached_run_keeps_its_breaches_and_error_kinds_on_the_wire() {
    let mut breach = LoadBreach::default();
    (breach.metric, breach.actual, breach.unit) = ("p95".into(), 45.5, "ms".into());
    (breach.limit, breach.shown) = (json!({"$lt": 30.0}), "45.5 ms ($lt 30 ms)".into());
    let mut kind = ErrorKind::default();
    (kind.api, kind.status, kind.code, kind.count) = (Some("users#list".into()), Some(503), Some("V5101".into()), 4);
    let mut report = LoadReport::default();
    (report.exit, report.ending, report.breaches, report.error_kinds) =
        (3, LoadEnding::Aborted, vec![breach], vec![kind]);
    let wire = load_report(report);
    assert_eq!((wire.exit, wire.ending()), (3, wire::LoadEnding::Aborted));
    let [breach] = wire.breaches.as_slice() else { panic!("{wire:?}") };
    assert_eq!((breach.limit_json.as_str(), breach.shown.as_str()), (r#"{"$lt":30.0}"#, "45.5 ms ($lt 30 ms)"));
    let [kind] = wire.error_kinds.as_slice() else { panic!("{wire:?}") };
    assert_eq!((kind.status, kind.code.as_deref(), kind.count), (Some(503), Some("V5101"), 4));
}

#[test]
fn a_mix_test_s_model_calls_and_score_labels_go_on_the_wire_with_absent_numbers_left_out() {
    let mut ai = LoadAi::default();
    (ai.calls, ai.first_token_ms, ai.first_token_calls) = (4, Some([60.0, 70.0, 80.0]), 4);
    (ai.output_tokens, ai.output_token_calls, ai.cost_pico, ai.priced_calls) = (24, 4, 1_500_000_000, 4);
    let mut measured = LoadScore::default();
    (measured.label, measured.samples, measured.mean) = ("brief".into(), 4, Some(0.75));
    (measured.percentiles, measured.pass_rate) = (Some([0.7, 0.9, 0.9]), Some(0.5));
    let mut judged = LoadScore::default();
    (judged.label, judged.samples, judged.unknown) = ("graded".into(), 4, 4);
    let mut test = LoadTestReport::default();
    (test.test, test.ai, test.scores) = ("chat.answers#counts".into(), Some(ai.clone()), vec![measured, judged]);
    let mut report = LoadReport::default();
    (report.ai, report.tests) = (Some(ai), vec![test]);
    let wire = load_report(report);
    let run = wire.ai.unwrap_or_default();
    assert_eq!((run.calls, run.first_token_p95_ms, run.per_token_p95_ms), (4, Some(70.0), None));
    assert_eq!((run.output_tokens, run.cost, run.priced_calls), (Some(24), Some(0.0015), 4));
    let [test] = wire.tests.as_slice() else { panic!("{wire:?}") };
    assert_eq!(test.ai.as_ref().map(|ai| ai.calls), Some(4));
    let [brief, graded] = test.scores.as_slice() else { panic!("{test:?}") };
    assert_eq!((brief.mean, brief.p50, brief.p99, brief.pass_rate), (Some(0.75), Some(0.7), Some(0.9), Some(0.5)));
    assert_eq!((graded.mean, graded.p95, graded.pass_rate, graded.unknown), (None, None, None, 4));
}

#[test]
fn a_run_with_no_model_calls_has_no_ai_on_the_wire() {
    let wire = load_report(LoadReport::default());
    assert_eq!(wire.ai, None);
}
