use std::time::Duration;

use super::millis_text;

#[test]
fn a_duration_reads_in_milliseconds_below_a_second_and_tenths_of_seconds_from_one() {
    assert_eq!(millis_text(Duration::from_millis(0)), "0ms");
    assert_eq!(millis_text(Duration::from_millis(312)), "312ms");
    assert_eq!(millis_text(Duration::from_millis(999)), "999ms");
    assert_eq!(millis_text(Duration::from_millis(1_000)), "1.0s");
    assert_eq!(millis_text(Duration::from_millis(2_160)), "2.1s");
}
