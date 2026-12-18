//! A test's summary in a whole run (D1318, D1153): its instances keep their scores, the run
//! reduces them once every instance ended, publishes the summary before it finishes, and a failed
//! gate fails the run with exit 1.

use serde_json::Number;
use vc_diagnostics::Code;
use vc_model::{
    Check, CheckKind, Event, Matcher, MatcherArg, MatcherCall, Origin, Path, PlannedSummary, Reducer, RunStatus,
    ScoreSpec, ScorerName, Segment, Summary, SummaryEntry, SummaryResult, SummaryStatus, TemplateValue, TestId,
};

use super::RunOptions;
use super::tests::{Outcome, run};
use crate::EXIT_FAILED;
use crate::fixture::{Fixture, literal, span};

/// A measured-only `match` of the literal `answer` against `Paris`, labelled `capital`.
fn scored(answer: &str) -> Check {
    let config = std::iter::once(("value".to_owned(), TemplateValue::String(literal("Paris")))).collect();
    let of = TemplateValue::String(literal(answer));
    let spec = ScoreSpec {
        scorer: ScorerName::Match,
        of,
        config,
        threshold: None,
        weight: 1.into(),
        model: None,
        plugin: None,
    };
    let target = Some(Path { segments: vec![Segment::Key("capital".to_owned())] });
    let origin = Origin::Action(vc_model::ActionId::new(0));
    Check { kind: CheckKind::Score, target, matcher: Matcher::Score(Box::new(spec)), origin, span: span() }
}

/// `passRate: {$gte: 0.9}` on `capital`.
fn gated() -> Summary {
    let arg = MatcherArg::Value(TemplateValue::Number(Number::from_f64(0.9).unwrap()));
    let gate = Matcher::All(vec![MatcherCall { name: "gte".to_owned(), arg, span: span() }]);
    let entry =
        SummaryEntry { gates: std::iter::once((Reducer::PassRate, gate)).collect(), ..SummaryEntry::measured(span()) };
    Summary { scores: std::iter::once(("capital".to_owned(), entry)).collect(), ..Summary::measured(span()) }
}

/// Runs a test of `repeats` instances whose call scores `answer`, with a gated summary.
async fn summarised(answer: &str, repeats: u32) -> (Outcome, TestId) {
    let mut fixture = Fixture::new();
    let call = fixture.call("/ask");
    fixture.action_mut(call).expect.checks.push(scored(answer));
    let test = fixture.test(vec![call], None);
    fixture.test_mut(test).summary = Some(Box::new(gated()));
    let mut plan = fixture.plan(&[], &[(test, repeats)]);
    plan.summaries.insert(test, PlannedSummary::default());
    (run(fixture, plan, RunOptions::default(), &[]).await, test)
}

fn summaries(outcome: &Outcome) -> Vec<&SummaryResult> {
    let found = outcome.events.iter();
    found
        .filter_map(|event| if let Event::SummaryFinished { summary } = event { Some(&**summary) } else { None })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_failed_summary_gate_fails_the_run_after_its_instances_passed() {
    let (outcome, test) = summarised("Lyon", 3).await;
    assert_eq!(outcome.summary.totals.passed, 3, "each instance passed: the score is measured only");
    assert_eq!((outcome.summary.status, outcome.summary.totals.summaries_failed), (RunStatus::Failed, 1));
    assert_eq!(crate::exit_code(outcome.summary), EXIT_FAILED);
    let found = summaries(&outcome);
    assert_eq!(found.len(), 1);
    let summary = found[0];
    assert_eq!((summary.test, summary.status, summary.planned, summary.ran), (test, SummaryStatus::Failed, 3, 3));
    let failure = summary.failure.as_ref().unwrap();
    assert_eq!(failure.code.as_deref(), Some(Code::V5150.to_string().as_str()));
    assert!(
        failure.message.starts_with("summary.scores.capital.passRate: expected {\"$gte\":0.9}, got 0"),
        "{}",
        failure.message
    );
    let at = |wanted: fn(&Event) -> bool| outcome.events.iter().rposition(wanted);
    let last_test = at(|event| matches!(event, Event::TestFinished { .. }));
    let reduced = at(|event| matches!(event, Event::SummaryFinished { .. }));
    assert!(last_test < reduced && reduced < at(|event| matches!(event, Event::RunFinished { .. })));
}

#[tokio::test(start_paused = true)]
async fn a_passing_summary_leaves_the_run_passed() {
    let (outcome, _) = summarised("Paris", 2).await;
    assert_eq!((outcome.summary.status, outcome.summary.totals.summaries_failed), (RunStatus::Passed, 0));
    let found = summaries(&outcome);
    assert_eq!((found.len(), found[0].status, found[0].failure.clone()), (1, SummaryStatus::Passed, None));
    let entry = &found[0].cells[0].entries[0];
    assert_eq!((entry.label.as_str(), entry.counts.samples), ("capital", 2));
}
