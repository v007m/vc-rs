//! `overall` (D1311, delivering D1193): per instance, the weighted mean of its entries' values,
//! passing when every gating entry passed, and left out when a gating entry erred or is unknown
//! and none failed (D1503).

use serde_json::Number;
use vc_model::Verdict;

use super::job::{LabelSample, Sampled};

/// `sampled`'s `overall` sample over `labels`: Σ w·s / Σ w over the valid samples with a weight
/// above 0. With none, it is an error if any sample erred, else unknown; with no sample at all
/// it is missing.
pub fn overall(sampled: &Sampled, labels: &[String]) -> Option<LabelSample> {
    let found: Vec<&LabelSample> = labels.iter().filter_map(|label| sampled.samples.labels.get(label)).collect();
    if found.is_empty() {
        return None;
    }
    let (mut weighted, mut weights) = (0.0, 0.0);
    for (value, weight) in found.iter().filter_map(|sample| weighed(sample)) {
        weighted = value.mul_add(weight, weighted);
        weights += weight;
    }
    if weights <= 0.0 {
        let erred = found.iter().any(|sample| {
            sample.verdict == Verdict::Error || sample.value.is_none() && sample.verdict != Verdict::Unknown
        });
        return Some(LabelSample::new(if erred { Verdict::Error } else { Verdict::Unknown }, None));
    }
    let verdict = gated(&found);
    let decided = matches!(verdict, Verdict::Pass | Verdict::Fail);
    Some(LabelSample::new(verdict, decided.then(|| Number::from_f64(weighted / weights)).flatten()))
}

/// The instance's verdict from its gating samples, as one label's occurrences make one: fail if
/// any failed, else error if any erred, else unknown if any is unknown, else pass. An error or
/// unknown is left out of the statistics, as any such sample is (D1247).
fn gated(found: &[&LabelSample]) -> Verdict {
    let any = |verdict: Verdict| found.iter().any(|sample| sample.gates && sample.verdict == verdict);
    [Verdict::Fail, Verdict::Error, Verdict::Unknown].into_iter().find(|verdict| any(*verdict)).unwrap_or(Verdict::Pass)
}

/// A valid sample's value and its weight, when the weight is above 0.
fn weighed(sample: &LabelSample) -> Option<(f64, f64)> {
    let valid = matches!(sample.verdict, Verdict::Pass | Verdict::Fail);
    let (value, weight) = (sample.value.as_ref()?.as_f64()?, sample.weight.as_f64()?);
    (valid && weight > 0.0).then_some((value, weight))
}
