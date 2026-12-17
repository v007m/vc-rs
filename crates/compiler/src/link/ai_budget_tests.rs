use vc_diagnostics::Code;
use vc_model::AiBudget;

use crate::testing::{feed_config, spots};

const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: chat\n    path: /chat\n";

fn budget(config: &str) -> AiBudget {
    let compiled = feed_config(config, APIS);
    assert_eq!(spots(&compiled), [], "{:?}", compiled.diagnostics);
    compiled.program.unwrap().config.ai_budget
}

#[test]
fn the_budget_reads_its_calls_and_its_cost_exactly_into_picodollars() {
    assert_eq!(budget("ai:\n  budget: {calls: 20, cost: 0.25}\n"), AiBudget { cost: Some(250_000_000_000), calls: 20 });
    assert_eq!(budget("ai:\n  budget: {cost: 5}\n"), AiBudget { cost: Some(5_000_000_000_000), calls: 1000 });
    assert_eq!(budget("ai:\n  budget: {calls: 0}\n"), AiBudget { cost: None, calls: 0 });
    assert_eq!(budget("history: {keepRuns: 5}\n"), AiBudget::default());
}

#[test]
fn a_cost_that_is_not_a_number_of_at_least_0_is_v2302_and_calls_must_be_whole() {
    let compiled = feed_config("ai:\n  budget: {calls: -1, cost: lots}\n", APIS);
    let found: Vec<_> = compiled.diagnostics.iter().map(|found| found.code).collect();
    assert!(found.contains(&Code::V2302), "{found:?}");
    let cost = compiled.diagnostics.iter().find(|found| found.message.contains("ai.budget.cost")).unwrap();
    assert_eq!(cost.message, "`ai.budget.cost` takes a number of USD");
    assert!(compiled.diagnostics.iter().any(|found| found.primary.span.start.column == 19), "calls under 0");
}
