//! Intervals (D1304): the Wilson score interval for a share at an effective sample size, and the
//! estimate every statistic reports.

/// A statistic's point estimate, with its interval when it has one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estimate {
    /// The point estimate.
    pub value: f64,
    /// The interval's lower end.
    pub lo: Option<f64>,
    /// The interval's upper end.
    pub hi: Option<f64>,
    /// The standard error.
    pub se: Option<f64>,
    /// The effective sample size of a share's interval.
    pub n_eff: Option<f64>,
    /// The degrees of freedom of a t interval.
    pub df: Option<u32>,
}

impl Estimate {
    /// `value` with no interval.
    pub const fn point(value: f64) -> Self {
        Self { value, lo: None, hi: None, se: None, n_eff: None, df: None }
    }
}

/// The Wilson score interval of the share `share` over `n` observations at the normal quantile
/// `z` (Wilson 1927; Brown, Cai and Das Gupta 2001), within [0, 1].
pub fn wilson(share: f64, n: f64, z: f64) -> (f64, f64) {
    let z2 = z * z;
    let shrink = 1.0 + z2 / n;
    let centre = (share + z2 / (2.0 * n)) / shrink;
    let half = z / shrink * (share * (1.0 - share) / n + z2 / (4.0 * n * n)).sqrt();
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

/// The effective sample size of the share `share` whose mean has the variance `variance`: the
/// binomial n with that variance (Kish 1965; Korn and Graubard 1998), between `low` (the
/// independent units) and `high` (the samples). At a share of 0 or 1 the ratio is undefined, so
/// it is `low`; with no variance it is `high`.
pub fn n_eff(share: f64, variance: f64, (low, high): (f64, f64)) -> f64 {
    let high = high.max(low);
    if share <= 0.0 || share >= 1.0 {
        return low;
    }
    if variance <= 0.0 {
        return high;
    }
    (share * (1.0 - share) / variance).max(low).min(high)
}
