//! Golden values: the nearest-rank example of Wikipedia's "Percentile" article
//! (15, 20, 35, 40, 50: the 5th, 30th, 40th, 50th and 100th percentiles are 15, 20, 20, 35, 50).

use std::time::Duration;

use super::{nearest_rank, nearest_ranks, total};

fn millis(values: &[u64]) -> Vec<Duration> {
    values.iter().map(|&value| Duration::from_millis(value)).collect()
}

#[test]
fn nearest_rank_matches_the_published_example_in_any_order() {
    let values = millis(&[40, 15, 50, 35, 20]);
    let at = |percent| nearest_rank(&values, percent).map(|value| value.as_millis());
    assert_eq!([at(5), at(30), at(40), at(50), at(100)], [Some(15), Some(20), Some(20), Some(35), Some(50)]);
}

#[test]
fn p95_of_twenty_calls_is_the_nineteenth() {
    let values = millis(&(1..=20).collect::<Vec<_>>());
    assert_eq!(nearest_rank(&values, 95), Some(Duration::from_millis(19)));
    assert_eq!(nearest_rank(&values, 99), Some(Duration::from_millis(20)));
    assert_eq!(nearest_rank(&values, 0), Some(Duration::from_millis(1)), "rank 0 is the first");
}

#[test]
fn no_values_have_no_percentile() {
    assert_eq!(nearest_rank(&[], 50), None);
}

#[test]
fn costs_sum_exactly_and_saturate() {
    assert_eq!(total([15_000_000, 2_000_000_000_000, 1]), 2_000_015_000_001);
    assert_eq!(total([u64::MAX, 1]), u64::MAX);
    assert_eq!(total([]), 0);
}

#[test]
fn values_take_the_same_ranks_in_one_sort() {
    let values = [40.0, 15.0, 50.0, 35.0, 20.0];
    assert_eq!(nearest_ranks(&values, [5, 30, 40, 50, 100]), Some([15.0, 20.0, 20.0, 35.0, 50.0]));
    assert_eq!(nearest_ranks(&[], [50]), None);
    assert_eq!(nearest_ranks(&[0.25, -1.0], [50, 95]), Some([-1.0, 0.25]));
}
