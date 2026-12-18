//! A judge's agreement with human labels (D1312): TPR over the human-pass rows, TNR over the
//! human-fail rows, each with a Wilson interval at the effective n, and Cohen's κ.

use vc_model::CiLevel;

use super::interval::Estimate;
use super::rows::{RowValue, Spread};

/// One labelled row: the judge's pass share in it and the human label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Labelled {
    /// The share of the row's samples the judge passed.
    pub share: f64,
    /// The human label: `pass` is true.
    pub human: bool,
    /// The row's cluster.
    pub cluster: u32,
    /// The row's samples.
    pub samples: u32,
}

/// The true-positive rate: the mean judge pass share over the human-pass rows.
pub fn tpr(rows: &[Labelled], level: CiLevel) -> Option<Estimate> {
    rate(rows, true, level)
}

/// The true-negative rate: the mean judge fail share over the human-fail rows.
pub fn tnr(rows: &[Labelled], level: CiLevel) -> Option<Estimate> {
    rate(rows, false, level)
}

fn rate(rows: &[Labelled], human: bool, level: CiLevel) -> Option<Estimate> {
    let agree = |row: &Labelled| if human { row.share } else { 1.0 - row.share };
    let side = rows.iter().filter(|row| row.human == human);
    let values: Vec<RowValue> =
        side.map(|row| RowValue { value: agree(row), cluster: row.cluster, samples: row.samples }).collect();
    Some(Spread::of(&values)?.share_interval(level))
}

/// Cohen's κ, the observed agreement less chance over one less chance (Cohen 1960), from the row-weighted 2×2 table of judge and
/// human; `None` with no rows or when chance agreement is certain.
pub fn kappa(rows: &[Labelled]) -> Option<f64> {
    let count = f64::from(u32::try_from(rows.len()).ok().filter(|&count| count > 0)?);
    let (mut agree, mut judge_pass, mut human_pass) = (0.0, 0.0, 0.0);
    for row in rows {
        agree += if row.human { row.share } else { 1.0 - row.share };
        judge_pass += row.share;
        human_pass += f64::from(u8::from(row.human));
    }
    let (observed, judge, human) = (agree / count, judge_pass / count, human_pass / count);
    let chance = judge.mul_add(human, (1.0 - judge) * (1.0 - human));
    (chance < 1.0).then(|| (observed - chance) / (1.0 - chance))
}

#[cfg(test)]
#[path = "agreement_tests.rs"]
mod tests;
