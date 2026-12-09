use std::sync::Arc;
use std::time::Duration;

use vc_testkit::ScriptedRandom;

use super::{Draws, Faults};
use crate::EngineError;

fn draws(values: &[u64]) -> Draws {
    Draws(Arc::new(ScriptedRandom::new(values.to_vec())))
}

fn refused(delay: Option<&str>, rate: Option<&str>, status: Option<u16>) -> (String, String) {
    match Faults::new(delay, rate, status) {
        Err(EngineError::Setting { origin, reason, .. }) => (origin, reason),
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_flags_mean_no_delay_and_no_faults() {
    let faults = Faults::new(None, None, None).unwrap();
    assert_eq!(faults.delay(&draws(&[0])), None);
    assert!(faults.fault(&draws(&[0])).is_none());
}

#[test]
fn a_fixed_delay_is_always_that_long() {
    let faults = Faults::new(Some("200ms"), None, None).unwrap();
    assert_eq!(faults.delay(&draws(&[0, 12345])), Some(Duration::from_millis(200)));
    assert_eq!(faults.delay(&draws(&[987])), Some(Duration::from_millis(200)));
}

#[test]
fn a_range_draws_a_delay_within_its_bounds() {
    let faults = Faults::new(Some("100ms..400ms"), None, None).unwrap();
    assert_eq!(faults.delay(&draws(&[0])), Some(Duration::from_millis(100)));
    assert_eq!(faults.delay(&draws(&[300])), Some(Duration::from_millis(400)));
    assert_eq!(faults.delay(&draws(&[301 + 50])), Some(Duration::from_millis(150)));
}

#[test]
fn a_rate_answers_that_share_with_the_error_status() {
    let faults = Faults::new(None, Some("10%"), Some(503)).unwrap();
    let hit = faults.fault(&draws(&[99_999])).unwrap();
    assert_eq!(hit.status(), 503);
    assert!(faults.fault(&draws(&[100_000])).is_none());
}

#[test]
fn a_bare_rate_is_a_percent_and_the_default_status_is_500() {
    let faults = Faults::new(None, Some("100"), None).unwrap();
    assert_eq!(faults.fault(&draws(&[999_999])).unwrap().status(), 500);
    assert!(Faults::new(None, Some("0%"), None).unwrap().fault(&draws(&[0])).is_none());
}

#[test]
fn unreadable_flags_are_setting_errors_naming_the_flag() {
    assert_eq!(refused(Some("soon"), None, None).0, "--delay");
    assert_eq!(refused(Some("400ms..100ms"), None, None).1, "`400ms..100ms` ends before it starts");
    assert_eq!(refused(None, Some("150%"), None).0, "--error-rate");
    assert_eq!(refused(None, Some("often"), None).0, "--error-rate");
    assert_eq!(refused(None, None, Some(200)), ("--error-status".into(), "`200` is not a 4xx or 5xx status".into()));
}
