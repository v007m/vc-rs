use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Number;
use vc_executor::LabelSample;
use vc_model::{StringTable, TestId, Verdict};

use super::{Recorder, Sample, Tally};

fn ids() -> (TestId, TestId) {
    let mut strings = StringTable::new();
    (TestId::new(strings.intern("a.f#a").unwrap()), TestId::new(strings.intern("b.f#b").unwrap()))
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// A one-request iteration of `test` ending in `second`, `millis` long, failed or not.
fn sample(test: TestId, second: u64, (millis, failed): (u64, bool)) -> Sample {
    Sample {
        test,
        second,
        latency: ms(millis),
        failed,
        requests: 1,
        late: false,
        ai: Vec::new(),
        scores: BTreeMap::new(),
    }
}

/// Each row as (second, test, count, errors).
fn rows(recorder: &mut Recorder, before: u64) -> Vec<(u64, TestId, u64, u64)> {
    recorder
        .close(before)
        .into_iter()
        .map(|row| (row.second, row.test, row.tally.count(), row.tally.errors()))
        .collect()
}

#[test]
fn a_tally_counts_iterations_errors_and_latencies() {
    let mut tally = Tally::new().unwrap();
    tally.record(ms(10), false);
    tally.record(ms(30), true);
    let mut other = Tally::new().unwrap();
    other.record(ms(20), true);
    tally.count_requests(3);
    other.count_requests(2);
    tally.merge(&other).unwrap();
    assert_eq!((tally.count(), tally.errors(), tally.requests(), tally.latencies().count()), (3, 2, 5, 3));
    assert!((tally.latencies().quantile_ms(0.5) - 20.0).abs() < 0.1);
}

#[test]
fn samples_close_as_one_row_per_test_per_second() {
    let (a, b) = ids();
    let mut recorder = Recorder::new();
    for sample in [
        sample(b, 0, (5, false)),
        sample(a, 0, (7, true)),
        sample(a, 0, (9, false)),
        sample(a, 1, (4, false)),
        sample(a, 2, (4, false)),
    ] {
        recorder.record(&sample).unwrap();
    }
    assert_eq!(rows(&mut recorder, 2), [(0, a, 2, 1), (0, b, 1, 0), (1, a, 1, 0)]);
    assert_eq!(rows(&mut recorder, 2), []);
    assert_eq!(rows(&mut recorder, 3), [(2, a, 1, 0)]);
}

#[test]
fn a_late_sample_counts_in_the_oldest_open_second() {
    let (a, _) = ids();
    let mut recorder = Recorder::new();
    recorder.record(&sample(a, 0, (1, false))).unwrap();
    assert_eq!(rows(&mut recorder, 1).len(), 1);
    recorder.record(&sample(a, 0, (1, true))).unwrap();
    assert_eq!(rows(&mut recorder, 2), [(1, a, 1, 1)]);
}

#[test]
fn a_second_keeps_its_iterations_score_labels() {
    let (a, _) = ids();
    let mut recorder = Recorder::new();
    for value in [0.5, 1.0] {
        let mut scored = sample(a, 0, (1, false));
        scored.scores.insert("brief".to_owned(), LabelSample::new(Verdict::Pass, Number::from_f64(value)));
        recorder.record(&scored).unwrap();
    }
    let rows = recorder.close(1);
    let brief = &rows[0].tally.scores()["brief"];
    assert_eq!((brief.samples(), brief.values()), (2, &[0.5, 1.0][..]));
}
