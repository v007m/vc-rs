use std::time::Duration;

use vc_executor::AiStats;

use super::{AiTally, Counted};

const fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn stats(first_token: Option<Duration>, output_tokens: Option<u64>, cost_pico: Option<u64>) -> AiStats {
    AiStats { first_token, per_token: first_token.map(|time| time / 10), output_tokens, cost_pico }
}

#[test]
fn a_null_is_left_out_and_never_counts_as_zero() {
    let mut tally = AiTally::new().unwrap();
    tally.record(&stats(Some(ms(100)), Some(40), Some(3_000)));
    tally.record(&AiStats::default());
    tally.record(&stats(Some(ms(300)), None, Some(5_000)));
    assert_eq!(tally.calls(), 3, "an answer that could not be read is still a call");
    assert_eq!(tally.first_token().count(), 2);
    let fastest = tally.first_token().quantile_ms(0.0);
    assert!((99.0..=101.0).contains(&fastest), "the null first token is no 0 ms sample: {fastest}");
    assert_eq!(tally.per_token().count(), 2);
    assert_eq!(tally.output_tokens(), Counted { sum: 40, calls: 1 });
    assert_eq!(tally.cost_pico(), Counted { sum: 8_000, calls: 2 });
}

#[test]
fn merging_adds_every_call_of_the_other() {
    let (mut one, mut other) = (AiTally::new().unwrap(), AiTally::new().unwrap());
    one.record(&stats(Some(ms(10)), Some(5), Some(1)));
    other.record(&stats(Some(ms(20)), Some(7), None));
    other.record(&AiStats::default());
    one.merge(&other).unwrap();
    assert_eq!(one.calls(), 3);
    assert_eq!(one.first_token().count(), 2);
    assert_eq!(one.output_tokens(), Counted { sum: 12, calls: 2 });
    assert_eq!(one.cost_pico(), Counted { sum: 1, calls: 1 });
}

#[test]
fn sums_saturate_rather_than_wrap() {
    let mut tally = AiTally::new().unwrap();
    tally.record(&stats(None, Some(u64::MAX), Some(u64::MAX)));
    tally.record(&stats(None, Some(1), Some(1)));
    assert_eq!(tally.output_tokens().sum, u64::MAX);
    assert_eq!(tally.cost_pico().sum, u64::MAX);
}
