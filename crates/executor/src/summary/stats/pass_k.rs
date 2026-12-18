//! pass@k and pass^k per row (D1307), from a row's n valid samples of which c passed.

/// pass@k: the chance that at least one of k samples drawn without replacement passes, the
/// unbiased 1 − C(n−c, k)/C(n, k) of Chen et al. 2021, in their stable product form
/// 1 − Π_{j=n−c+1}^{n} (1 − k/j). `None` when k is 0 or above n.
pub fn pass_any(n: u32, c: u32, k: u32) -> Option<f64> {
    let fails = drawable(n, c, k)?;
    if fails < k {
        return Some(1.0);
    }
    let kept: f64 = (fails + 1..=n).map(|j| 1.0 - f64::from(k) / f64::from(j)).product();
    Some(1.0 - kept)
}

/// pass^k: the chance that all of k samples drawn without replacement pass, the unbiased
/// C(c, k)/C(n, k) = Π_{j=0}^{k−1} (c − j)/(n − j) (τ-bench, Yao et al. 2024). `None` when k is 0
/// or above n.
pub fn pass_all(n: u32, c: u32, k: u32) -> Option<f64> {
    drawable(n, c, k)?;
    if c < k {
        return Some(0.0);
    }
    Some((0..k).map(|j| f64::from(c - j) / f64::from(n - j)).product())
}

/// The failing samples, n − c, when k samples can be drawn from n and c ≤ n.
fn drawable(n: u32, c: u32, k: u32) -> Option<u32> {
    (k > 0 && k <= n).then(|| n.checked_sub(c)).flatten()
}

#[cfg(test)]
#[path = "pass_k_tests.rs"]
mod tests;
