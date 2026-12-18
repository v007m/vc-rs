use vc_model::{AiBudget, PoolBudget};

use super::{Booking, Budget};

fn spent(reason: &str, first: bool) -> Booking {
    Booking::Spent { reason: reason.to_owned(), first }
}

#[tokio::test]
async fn a_score_books_all_its_calls_at_once_and_the_first_refusal_is_the_runs_notice() {
    let budget = Budget::spawn(AiBudget { cost: None, calls: 4, ..AiBudget::default() });
    assert_eq!(budget.book(3).await, Booking::Booked);
    let refused = "the run's judge budget is spent: 3 of 4 calls";
    assert_eq!(budget.book(2).await, spent(refused, true), "two more do not fit, and none is booked");
    assert_eq!(budget.book(1).await, Booking::Booked, "one more still does");
    assert_eq!(budget.book(1).await, spent("the run's judge budget is spent: 4 of 4 calls", false));
}

#[tokio::test]
async fn once_the_calls_cost_the_limit_no_score_is_booked() {
    let budget = Budget::spawn(AiBudget { cost: Some(2_000_000_000), calls: 1000, ..AiBudget::default() });
    assert_eq!(budget.book(1).await, Booking::Booked);
    budget.spend(1_500_000_000);
    assert_eq!(budget.book(1).await, Booking::Booked, "under the cost, calls are booked");
    budget.spend(1_000_000_000);
    assert_eq!(budget.book(1).await, spent("the run's judge budget is spent: $0.0025 of $0.002", true));
}

#[tokio::test]
async fn clones_draw_on_one_budget() {
    let budget = Budget::spawn(AiBudget { cost: None, calls: 1, ..AiBudget::default() });
    let other = budget.clone();
    assert_eq!(other.book(1).await, Booking::Booked);
    assert!(matches!(budget.book(1).await, Booking::Spent { first: true, .. }));
}

#[tokio::test]
async fn the_simulated_users_budget_names_itself_and_takes_back_unused_turns() {
    let budget = Budget::users(PoolBudget { calls: 6, cost: None });
    assert_eq!(budget.book(5).await, Booking::Booked);
    let refused = "the run's simulated-user budget is spent: 5 of 6 calls";
    assert_eq!(budget.book(5).await, spent(refused, true), "the second conversation's turns do not fit");
    budget.release(3);
    assert_eq!(budget.book(4).await, Booking::Booked, "two used, three given back: four more fit");
    assert_eq!(budget.book(1).await, spent("the run's simulated-user budget is spent: 6 of 6 calls", false));
}

#[tokio::test]
async fn the_simulated_users_cost_is_their_own() {
    let budget = Budget::users(PoolBudget { calls: 10, cost: Some(1_000_000_000) });
    budget.spend(1_000_000_000);
    assert_eq!(budget.book(1).await, spent("the run's simulated-user budget is spent: $0.001 of $0.001", true));
}
