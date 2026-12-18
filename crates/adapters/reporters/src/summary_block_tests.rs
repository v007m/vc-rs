use std::sync::Arc;

use vc_model::{Names, SummaryStatus};

use super::block;
use crate::summary_testing;
use crate::testing;

fn names() -> (Names, vc_model::TestId) {
    let (program, plan) = testing::project();
    let test = summary_testing::test_id(&program, "users.crud#listsUsers");
    (Names::new(Arc::clone(&program), &plan), test)
}

#[test]
fn shows_the_cells_side_by_side_with_their_gates_and_why_it_failed() {
    let (names, test) = names();
    let printed = block(&names, &summary_testing::failed(test), "✕");
    insta::assert_snapshot!(printed);
}

#[test]
fn shows_at_most_four_cells_per_block_and_cuts_long_values() {
    let (names, test) = names();
    let mut summary = summary_testing::failed(test);
    let first = summary.cells[0].clone();
    summary.cells = (0..5)
        .map(|index| vc_model::CellSummary {
            cell: Some(index),
            label: format!("model=model-{index}-with-a-very-long-name"),
            ..first.clone()
        })
        .collect();
    let printed = block(&names, &summary, "✕");
    let headers: Vec<&str> = printed.lines().filter(|line| line.contains("model=model-")).collect();
    assert_eq!(headers.len(), 2, "four cells, then the fifth: {printed}");
    assert_eq!(headers[0].matches("model=").count(), 4, "{printed}");
    assert!(headers[0].contains("model=model-0-with-a-very-l…"), "{printed}");
    assert!(printed.contains("40 rows · 119 samples · 1 unknown"), "a value is kept whole: {printed}");
}

#[test]
fn a_partial_summary_says_so_and_a_passed_one_ends_quietly() {
    let (names, test) = names();
    let scope = vc_model::SummaryScope { picked: true, narrowed: false, total: 240 };
    let picked = vc_model::SummaryResult {
        status: SummaryStatus::Partial,
        ran: 6,
        planned: 6,
        scope,
        ..summary_testing::failed(test)
    };
    let printed = block(&names, &picked, "-");
    let head = "- summary  users.crud#listsUsers  partial: 6 of 240 instances ran (picked with :n); gates not judged\n";
    assert!(printed.starts_with(head), "{printed}");
    let passed =
        vc_model::SummaryResult { status: SummaryStatus::Passed, failure: None, ..summary_testing::failed(test) };
    assert!(!block(&names, &passed, "✓").contains("summary failed"));
}
