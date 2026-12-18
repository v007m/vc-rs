use std::collections::BTreeMap;

use serde_json::Number;
use vc_executor::LabelSample;
use vc_model::Verdict;

use super::{ScoreTallies, merge_scores, record_scores};

fn sample(verdict: Verdict, value: Option<f64>) -> LabelSample {
    LabelSample::new(verdict, value.and_then(Number::from_f64))
}

fn scored(pairs: &[(&str, LabelSample)]) -> BTreeMap<String, LabelSample> {
    pairs.iter().map(|(label, sample)| ((*label).to_owned(), sample.clone())).collect()
}

#[test]
fn each_label_counts_its_verdicts_and_keeps_its_values() {
    let mut tallies = ScoreTallies::new();
    record_scores(
        &mut tallies,
        &scored(&[("brief", sample(Verdict::Pass, Some(0.9))), ("graded", sample(Verdict::Unknown, None))]),
    );
    record_scores(&mut tallies, &scored(&[("brief", sample(Verdict::Fail, Some(0.4)))]));
    record_scores(&mut tallies, &scored(&[("brief", sample(Verdict::Error, None))]));
    let brief = &tallies["brief"];
    assert_eq!((brief.samples(), brief.verdicts(), brief.unknown()), (3, [1, 1, 1], 0));
    assert_eq!(brief.values(), [0.9, 0.4], "a sample with no value adds none");
    let graded = &tallies["graded"];
    assert_eq!((graded.samples(), graded.unknown(), graded.values().len()), (1, 1, 0), "a judge is only unknown");
}

#[test]
fn merging_adds_every_label_and_value() {
    let mut first = ScoreTallies::new();
    record_scores(&mut first, &scored(&[("brief", sample(Verdict::Pass, Some(1.0)))]));
    let mut second = ScoreTallies::new();
    record_scores(
        &mut second,
        &scored(&[("brief", sample(Verdict::Pass, Some(0.5))), ("other", sample(Verdict::Fail, Some(0.0)))]),
    );
    merge_scores(&mut first, &second);
    assert_eq!((first["brief"].samples(), first["brief"].values()), (2, &[1.0, 0.5][..]));
    assert_eq!(first["other"].verdicts(), [0, 1, 0]);
}
