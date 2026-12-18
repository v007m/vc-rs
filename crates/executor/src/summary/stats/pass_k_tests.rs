//! Golden values: the design's checks, and `1 - comb(n-c, k)/comb(n, k)` and
//! `comb(c, k)/comb(n, k)` from Python's `math.comb`, the closed forms of Chen et al. 2021 and
//! τ-bench (Yao et al. 2024).

use proptest::prelude::{prop_assert, proptest};

use super::{pass_all, pass_any};

fn close(got: Option<f64>, want: f64) {
    let got = got.unwrap();
    assert!((got - want).abs() < 1e-12, "{got} against {want}");
}

#[test]
fn pass_any_is_chens_unbiased_estimator() {
    close(pass_any(5, 2, 3), 0.9);
    close(pass_any(10, 3, 5), 0.916_666_666_666_666_6);
    close(pass_any(5, 0, 3), 0.0);
    close(pass_any(5, 3, 3), 1.0);
}

#[test]
fn pass_all_is_the_unbiased_estimator_of_p_to_the_k() {
    close(pass_all(5, 4, 3), 0.4);
    close(pass_all(10, 7, 5), 0.083_333_333_333_333_33);
    close(pass_all(5, 2, 3), 0.0);
    close(pass_all(5, 5, 3), 1.0);
}

#[test]
fn k_equal_to_n_is_the_any_and_all_indicator() {
    close(pass_any(3, 1, 3), 1.0);
    close(pass_any(3, 0, 3), 0.0);
    close(pass_all(3, 3, 3), 1.0);
    close(pass_all(3, 2, 3), 0.0);
}

#[test]
fn k_of_0_or_above_n_has_no_estimate() {
    assert_eq!(pass_any(3, 1, 4), None);
    assert_eq!(pass_all(3, 1, 0), None);
    assert_eq!(pass_any(3, 4, 2), None, "more passes than samples");
}

/// C(a, b) as a float, for the property below.
fn comb(a: u32, b: u32) -> f64 {
    if b > a {
        return 0.0;
    }
    (0..b).map(|j| f64::from(a - j) / f64::from(j + 1)).product()
}

proptest! {
    #[test]
    fn the_product_forms_equal_the_binomial_forms(n in 1u32..30, c in 0u32..30, k in 1u32..30) {
        let (c, k) = (c.min(n), k.min(n));
        let any = pass_any(n, c, k).unwrap();
        let all = pass_all(n, c, k).unwrap();
        prop_assert!((any - (1.0 - comb(n - c, k) / comb(n, k))).abs() < 1e-9);
        prop_assert!((all - comb(c, k) / comb(n, k)).abs() < 1e-9);
        prop_assert!(all <= any + 1e-12 && (0.0..=1.0).contains(&any) && (0.0..=1.0).contains(&all));
    }
}
