use std::time::Duration;

use super::{ExchangeStore, Limits};
use crate::exchange_model::{Body, KeptExchange};

/// An exchange holding about `bytes` bytes, in its response body.
fn exchange(bytes: usize) -> KeptExchange {
    let body = |lines: Vec<String>| Body { lines, size: bytes, cut: false };
    KeptExchange {
        request: String::new(),
        request_headers: Vec::new(),
        request_body: body(Vec::new()),
        status: 200,
        response_headers: Vec::new(),
        response_body: body(vec!["x".repeat(bytes)]),
        phases: [("dns", None), ("connect", None), ("tls", None), ("first byte", None), ("download", None)],
        total: Duration::ZERO,
        reused: true,
        messages: Vec::new(),
        asked: Vec::new(),
        curl: String::new(),
    }
}

#[test]
fn the_newest_passing_instances_are_kept_and_every_failing_one() {
    let mut store = ExchangeStore { limits: Limits { passing: 2, bytes: 1_000 }, ..ExchangeStore::default() };
    store.keep(0, vec![exchange(1)], true);
    for key in 1..=3 {
        store.keep(key, vec![exchange(1)], false);
    }
    let kept: Vec<bool> = (0..=3).map(|key| store.get(key, 0).is_some()).collect();
    assert_eq!(kept, [true, false, true, true], "the oldest passing one went; the failing one stays");
}

#[test]
fn over_the_byte_cap_the_oldest_go_failing_or_not() {
    let mut store = ExchangeStore { limits: Limits { passing: 10, bytes: 25 }, ..ExchangeStore::default() };
    store.keep(0, vec![exchange(10)], true);
    store.keep(1, vec![exchange(10)], false);
    store.keep(2, vec![exchange(10)], false);
    let kept: Vec<bool> = (0..=2).map(|key| store.get(key, 0).is_some()).collect();
    assert_eq!(kept, [false, true, true]);
    assert!(store.get(1, 1).is_none(), "an instance has the exchanges it sent only");
}

#[test]
fn the_default_limits_are_the_newest_200_and_32_mib() {
    assert_eq!(Limits::default(), Limits { passing: 200, bytes: 32 * 1024 * 1024 });
}
