use serde_json::Number;
use vc_model::{
    CellSummary, Config, EntrySummary, Event, Failure, RedactRule, Reducer, SampleCounts, Stat, StringTable,
    SummaryPart, SummaryResult, SummaryScope, SummaryStatus, TestId,
};

use crate::{MASKED, Redactor};

/// Hides `s3cr3t-key` and, by rule, anything shaped like `123-45-6789`.
fn configured() -> Redactor {
    let config = Config { redact_rules: vec![RedactRule::Regex(r"\d{3}-\d{2}-\d{4}".to_owned())], ..Config::default() };
    let redactor = Redactor::for_config(&config);
    redactor.hide_values(["s3cr3t-key"]);
    redactor
}

fn part(name: &str) -> SummaryPart {
    let stat = Stat {
        reducer: Reducer::Mean,
        value: Number::from_f64(0.5),
        lo: None,
        hi: None,
        se: None,
        n_eff: None,
        k: None,
        df: None,
        pairs: None,
        r: None,
    };
    SummaryPart { name: name.to_owned(), stat }
}

/// A summary whose cell label, group, category and failure each quote a secret.
fn leaky() -> SummaryResult {
    let entry = EntrySummary {
        label: "grounded".to_owned(),
        counts: SampleCounts::default(),
        stats: Vec::new(),
        groups: vec![part("tenant=s3cr3t-key"), part("public")],
        shares: vec![part("ssn 123-45-6789")],
    };
    let label = "key=s3cr3t-key".to_owned();
    let cell = CellSummary { cell: Some(0), label, entries: vec![entry], metrics: Vec::new(), gates: Vec::new() };
    let failure = Failure::new("summary.scores.grounded.passRate (key=s3cr3t-key): expected {\"$gte\":0.9}, got 0.5");
    let test = TestId::new(StringTable::new().intern("a.b#c").unwrap());
    SummaryResult {
        test,
        status: SummaryStatus::Failed,
        cells: vec![cell],
        failure: Some(failure),
        planned: 2,
        ran: 2,
        scope: SummaryScope::default(),
    }
}

async fn masked(summary: SummaryResult) -> SummaryResult {
    let event = configured().event(Event::SummaryFinished { summary: Box::new(summary) }).await;
    let Event::SummaryFinished { summary } = event else { unreachable!("the event keeps its kind") };
    *summary
}

#[tokio::test]
async fn a_summary_event_masks_cell_labels_groups_categories_and_its_failure() {
    let summary = masked(leaky()).await;
    let cell = &summary.cells[0];
    assert_eq!(cell.label, format!("key={MASKED}"));
    let names = |parts: &[SummaryPart]| parts.iter().map(|part| part.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&cell.entries[0].groups), [format!("tenant={MASKED}"), "public".to_owned()]);
    let share = &names(&cell.entries[0].shares)[0];
    assert!(!share.contains("123-45-6789"), "the rules run on the event: {share}");
    let message = &summary.failure.as_ref().unwrap().message;
    assert!(!message.contains("s3cr3t-key") && message.contains("expected {\"$gte\":0.9}"), "{message}");
}

#[tokio::test]
async fn a_summary_without_secrets_is_unchanged() {
    let mut summary = leaky();
    summary.cells[0].label = "model=a".to_owned();
    summary.cells[0].entries[0].groups.clear();
    summary.cells[0].entries[0].shares = vec![part("yes")];
    summary.failure = None;
    assert_eq!(masked(summary.clone()).await, summary);
}
