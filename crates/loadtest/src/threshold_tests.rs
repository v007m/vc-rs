use std::collections::BTreeMap;
use std::time::Duration as StdDuration;

use indexmap::IndexMap;
use serde_json::json;
use vc_executor::{AiStats, Judge, MatcherRegistry};
use vc_model::{Duration, FileId, LoadScenario, Matcher, MatcherArg, MixEntry, StringTable, TemplateValue, TestId};

use super::{Breach, aborts, breaches};
use crate::test_support::{Literals, call, number, thresholds, under_ms};
use crate::{Interval, LoadError, RATE_SECONDS, Recorder, Sample, Totals, Unit, WINDOW_SECONDS, Window};

struct Fixture {
    fast: TestId,
    slow: TestId,
    scenario: LoadScenario,
}

fn fixture(scenario: IndexMap<String, Matcher>, slow: IndexMap<String, Matcher>) -> Fixture {
    let mut strings = StringTable::new();
    let fast = TestId::new(strings.intern("a.f#fast").unwrap());
    let slow_id = TestId::new(strings.intern("a.f#slow").unwrap());
    let mix = vec![
        MixEntry { test: fast, weight: 3, thresholds: IndexMap::new() },
        MixEntry { test: slow_id, weight: 1, thresholds: slow },
    ];
    let zero = Duration::new(StdDuration::ZERO);
    let id = FileId::new(strings.intern("a.peak").unwrap());
    let scenario = LoadScenario {
        id,
        name: None,
        mix,
        stages: Vec::new(),
        think_time: (zero, zero),
        full_checks: false,
        thresholds: scenario,
        abort_on: vec!["errorRate".to_owned()],
    };
    Fixture { fast, slow: slow_id, scenario }
}

/// Over 2 seconds: `fast` 30 iterations at 10 ms, `slow` 10 at 400 ms of which 2 failed.
fn totals(fixture: &Fixture) -> Totals {
    let mut recorder = Recorder::new();
    for i in 0..40_u64 {
        let (test, millis, failed) = if i % 4 == 3 { (fixture.slow, 400, i < 8) } else { (fixture.fast, 10, false) };
        recorder
            .record(&Sample {
                test,
                second: i % 2,
                latency: StdDuration::from_millis(millis),
                failed,
                requests: 1,
                late: false,
                ai: Vec::new(),
                scores: BTreeMap::new(),
            })
            .unwrap();
    }
    closed_over_two_seconds(recorder)
}

/// What `recorder` holds of the first two seconds, as the totals of a 2 s run.
fn closed_over_two_seconds(mut recorder: Recorder) -> Totals {
    let mut totals = Totals::new().unwrap();
    for row in recorder.close(2) {
        totals.add(&row).unwrap();
    }
    totals.cover(2);
    totals
}

fn judged(fixture: &Fixture, totals: &Totals) -> Result<Vec<Breach>, LoadError> {
    let registry = MatcherRegistry::standard();
    breaches(&fixture.scenario, totals, &Judge::new(&registry, &Literals))
}

/// A breach as (test, metric, actual rounded to a thousandth).
type Row<'a> = (Option<TestId>, &'a str, i64);

/// Each breach as a [`Row`].
fn summary(found: &[Breach]) -> Vec<Row<'_>> {
    #[expect(clippy::cast_possible_truncation, reason = "test values are small")]
    let round = |actual: f64| (actual * 1000.0).round() as i64;
    found.iter().map(|breach| (breach.test, breach.metric.as_str(), round(breach.actual))).collect()
}

#[test]
fn scenario_thresholds_cover_the_whole_mix_and_entry_thresholds_their_test() {
    let scenario = thresholds(&[
        ("p50", under_ms(50)),
        ("p90", under_ms(50)),
        ("errorRate", number("lt", 0.01)),
        ("rps", number("gte", 20.0)),
        ("max", under_ms(1000)),
    ]);
    let fixture = fixture(scenario, thresholds(&[("p95", under_ms(300)), ("rps", number("gte", 6.0))]));
    let found = judged(&fixture, &totals(&fixture)).unwrap();
    assert_eq!(
        summary(&found),
        [
            (None, "p90", 400_127),
            (None, "errorRate", 50),
            (Some(fixture.slow), "p95", 400_127),
            (Some(fixture.slow), "rps", 5_000)
        ]
    );
    let units: Vec<_> = found.iter().map(|breach| (breach.unit, breach.limit.clone())).collect();
    assert_eq!(
        units,
        [
            (Unit::MS, json!({"$lt": "50ms"})),
            (Unit::SHARE, json!({"$lt": 0.01})),
            (Unit::MS, json!({"$lt": "300ms"})),
            (Unit::PER_SECOND, json!({"$gte": 6.0}))
        ]
    );
    assert!(aborts(&fixture.scenario, &found));
    assert!(!aborts(&fixture.scenario, &found[..1]));
}

/// Over 2 seconds, `fast` 4 iterations each making one `ai` call: first tokens of 100 to 400 ms,
/// 30 output tokens and 0.25 USD each, but the last call's answer could not be read.
fn ai_totals(fixture: &Fixture) -> Totals {
    let mut recorder = Recorder::new();
    for i in 0..4_u64 {
        let read = AiStats {
            first_token: Some(StdDuration::from_millis(100 * (i + 1))),
            per_token: Some(StdDuration::from_millis(5)),
            output_tokens: Some(30),
            cost_pico: Some(250_000_000_000),
        };
        let ai = vec![if i < 3 { read } else { AiStats::default() }];
        let sample = Sample {
            test: fixture.fast,
            second: i % 2,
            latency: StdDuration::ZERO,
            failed: false,
            requests: 1,
            late: false,
            ai,
            scores: BTreeMap::new(),
        };
        recorder.record(&sample).unwrap();
    }
    closed_over_two_seconds(recorder)
}

#[test]
fn token_and_cost_metrics_skip_calls_with_no_value() {
    let scenario = thresholds(&[
        ("firstTokenP50", under_ms(150)),
        ("firstTokenP99", under_ms(1000)),
        ("perTokenP95", under_ms(4)),
        ("outputTokens", number("gte", 50.0)),
        ("cost", number("lt", 0.5)),
    ]);
    let fixture = fixture(scenario, thresholds(&[("cost", number("lt", 1.0))]));
    let found = judged(&fixture, &ai_totals(&fixture)).unwrap();
    assert_eq!(
        summary(&found),
        [
            (None, "firstTokenP50", 200_063),
            (None, "perTokenP95", 5_003),
            (None, "outputTokens", 45_000),
            (None, "cost", 750)
        ],
        "the unread call is no 0 ms first token, and its tokens and cost are no zeros either"
    );
    assert_eq!(found.last().map(|breach| breach.unit), Some(Unit::USD));
    assert_eq!(Unit::USD.breach(0.75, &json!({"$lt": 0.5})), "0.75 USD ($lt 0.5 USD)");
}

#[test]
fn a_test_that_did_not_run_is_judged_on_no_iterations() {
    let fixture = fixture(IndexMap::new(), thresholds(&[("rps", number("gte", 1.0)), ("p99", under_ms(1))]));
    let found = judged(&fixture, &Totals::new().unwrap()).unwrap();
    assert_eq!(summary(&found), [(Some(fixture.slow), "rps", 0)]);
}

#[test]
fn an_unknown_metric_or_unusable_matcher_is_an_error() {
    let unknown = fixture(thresholds(&[("p42", under_ms(1))]), IndexMap::new());
    let refused = judged(&unknown, &Totals::new().unwrap());
    assert!(matches!(refused, Err(LoadError::Threshold { metric, .. }) if metric == "p42"));
    let unusable = fixture(thresholds(&[("rps", call("lt", MatcherArg::Value(TemplateValue::Null)))]), IndexMap::new());
    assert!(matches!(judged(&unusable, &Totals::new().unwrap()), Err(LoadError::Threshold { .. })));
}

#[test]
fn totals_list_each_test_with_its_own_iterations() {
    let fixture = fixture(IndexMap::new(), IndexMap::new());
    let totals = totals(&fixture);
    let tests: Vec<(TestId, u64, u64)> =
        totals.tests().map(|(test, tally)| (test, tally.count(), tally.errors())).collect();
    assert_eq!(tests, [(fixture.fast, 30, 0), (fixture.slow, 10, 2)]);
}

#[test]
fn the_window_keeps_the_last_ten_seconds() {
    let fixture = fixture(IndexMap::new(), IndexMap::new());
    let mut recorder = Recorder::new();
    let mut window = Window::new();
    for second in 0..15 {
        recorder
            .record(&Sample {
                test: fixture.fast,
                second,
                latency: StdDuration::from_millis(second + 1),
                failed: false,
                requests: 1,
                late: false,
                ai: Vec::new(),
                scores: BTreeMap::new(),
            })
            .unwrap();
        let rows: Vec<Interval> = recorder.close(second + 1);
        window.advance(second + 1, rows);
        let totals = window.totals().unwrap();
        assert_eq!(totals.seconds(), (second + 1).min(WINDOW_SECONDS));
        assert_eq!(totals.all().count(), (second + 1).min(WINDOW_SECONDS));
    }
    let totals = window.totals().unwrap();
    assert!((totals.all().latencies().quantile_ms(0.0) - 6.0).abs() < 0.01, "seconds 5 to 14 remain");
    assert_eq!(totals.test(fixture.fast).map(crate::Tally::count), Some(10));
    assert!(totals.test(fixture.slow).is_none());
}

/// A passing iteration of `test` in `second`: one request, 1 ms.
fn one_ms(test: TestId, second: u64) -> Sample {
    Sample {
        test,
        second,
        latency: StdDuration::from_millis(1),
        failed: false,
        requests: 1,
        late: false,
        ai: Vec::new(),
        scores: BTreeMap::new(),
    }
}

#[test]
fn the_live_rate_follows_the_last_three_seconds() {
    let fixture = fixture(IndexMap::new(), IndexMap::new());
    let mut recorder = Recorder::new();
    let mut window = Window::new();
    let mut rates = Vec::new();
    for second in 0..6 {
        for _ in 0..=second {
            recorder.record(&one_ms(fixture.fast, second)).unwrap();
        }
        window.advance(second + 1, recorder.close(second + 1));
        rates.push(window.rps());
    }
    assert_eq!(rates, [1, 2, 2, 3, 4, 5], "1, 3 and 6 over 1, 2 and 3 seconds; then 9, 12, 15 over 3");
    assert_eq!(RATE_SECONDS, 3);
}

#[test]
fn the_window_takes_in_no_row_for_a_second_still_open() {
    let fixture = fixture(IndexMap::new(), IndexMap::new());
    let mut recorder = Recorder::new();
    for second in 0..3 {
        recorder.record(&one_ms(fixture.fast, second)).unwrap();
    }
    let mut window = Window::new();
    window.advance(2, recorder.close(3));
    let totals = window.totals().unwrap();
    assert_eq!((totals.seconds(), totals.all().count()), (2, 2), "second 2 is still open at end 2");
    assert_eq!(window.rps(), 1, "2 iterations over 2 seconds");
}

/// 10 iterations of `fast` over 2 seconds, each sending two requests.
fn two_requests_each(fixture: &Fixture) -> Totals {
    let mut recorder = Recorder::new();
    for i in 0..10_u64 {
        let sample = Sample {
            test: fixture.fast,
            second: i % 2,
            latency: StdDuration::from_millis(5),
            failed: false,
            requests: 2,
            late: false,
            ai: Vec::new(),
            scores: BTreeMap::new(),
        };
        recorder.record(&sample).unwrap();
    }
    closed_over_two_seconds(recorder)
}

#[test]
fn rps_counts_requests_and_iterations_counts_iterations() {
    // 10 iterations and 20 requests over 2 seconds: 5 iterations/s, 10 requests/s.
    let on = |metric, floor| {
        let fixture = fixture(thresholds(&[(metric, number("gte", floor))]), IndexMap::new());
        judged(&fixture, &two_requests_each(&fixture)).unwrap()
    };
    assert!(on("rps", 10.0).is_empty(), "20 requests over 2 s meet 10/s");
    assert_eq!(on("rps", 10.5).len(), 1);
    assert!(on("iterations", 5.0).is_empty(), "10 iterations over 2 s meet 5/s");
    assert_eq!(on("iterations", 5.5).len(), 1);
}

#[test]
fn the_live_rate_counts_requests() {
    let fixture = fixture(IndexMap::new(), IndexMap::new());
    let mut recorder = Recorder::new();
    let mut window = Window::new();
    for second in 0..2 {
        let sample = Sample {
            test: fixture.fast,
            second,
            latency: StdDuration::from_millis(1),
            failed: false,
            requests: 4,
            late: false,
            ai: Vec::new(),
            scores: BTreeMap::new(),
        };
        recorder.record(&sample).unwrap();
    }
    window.advance(2, recorder.close(2));
    assert_eq!(window.rps(), 4, "8 requests over 2 seconds");
}
