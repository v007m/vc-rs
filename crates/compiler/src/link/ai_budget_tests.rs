use vc_diagnostics::Code;
use vc_model::{AiBudget, PoolBudget};

use crate::testing::{feed_config, spots};

const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: chat\n    path: /chat\n";

fn budget(config: &str) -> AiBudget {
    let compiled = feed_config(config, APIS);
    assert_eq!(spots(&compiled), [], "{:?}", compiled.diagnostics);
    compiled.program.unwrap().config.ai_budget
}

#[test]
fn the_budget_reads_its_calls_and_its_cost_exactly_into_picodollars() {
    let (users, paraphrase) = (PoolBudget::users(), PoolBudget::paraphrase());
    let read = budget("ai:\n  budget: {calls: 20, cost: 0.25}\n");
    assert_eq!(read, AiBudget { cost: Some(250_000_000_000), calls: 20, users, paraphrase });
    assert_eq!(
        budget("ai:\n  budget: {cost: 5}\n"),
        AiBudget { cost: Some(5_000_000_000_000), calls: 1000, users, paraphrase }
    );
    assert_eq!(budget("ai:\n  budget: {calls: 0}\n"), AiBudget { cost: None, calls: 0, users, paraphrase });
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

#[test]
fn the_simulated_users_budget_is_its_own_pool_read_as_the_judges_is() {
    let read = budget("ai:\n  budget:\n    calls: 20\n    users: {calls: 300, cost: 1.5}\n");
    assert_eq!(read.users, PoolBudget { cost: Some(1_500_000_000_000), calls: 300 });
    assert_eq!((read.calls, read.cost), (20, None), "the judges' pool is apart");
    assert_eq!(budget("ai:\n  budget: {users: {cost: 2}}\n").users.calls, 2000, "2000 calls by default");
}

#[test]
fn a_users_cost_that_is_not_a_number_is_v2302() {
    let compiled = feed_config("ai:\n  budget: {users: {cost: lots}}\n", APIS);
    let cost = compiled.diagnostics.iter().find(|found| found.message.contains("users.cost")).unwrap();
    assert_eq!((cost.code, cost.message.as_str()), (Code::V2302, "`ai.budget.users.cost` takes a number of USD"));
}

#[test]
fn the_paraphrase_budget_is_its_own_pool_of_a_thousand_calls_by_default() {
    let read = budget("ai:\n  budget:\n    calls: 20\n    paraphrase: {calls: 40, cost: 0.5}\n");
    assert_eq!(read.paraphrase, PoolBudget { cost: Some(500_000_000_000), calls: 40 });
    assert_eq!((read.calls, read.users), (20, PoolBudget::users()), "the other pools are apart");
    assert_eq!(budget("ai:\n  budget: {paraphrase: {cost: 2}}\n").paraphrase.calls, 1000);
    let compiled = feed_config("ai:\n  budget: {paraphrase: {cost: lots}}\n", APIS);
    let cost = compiled.diagnostics.iter().find(|found| found.message.contains("paraphrase.cost")).unwrap();
    assert_eq!(cost.code, Code::V2302);
}
