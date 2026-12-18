//! Golden values from Python's `statistics` (`fmean`, `stdev`, `correlation`) with the t quantile
//! from the exact distribution function, to 1e-9.

use vc_model::CiLevel;

use super::{Pair, paired};

fn pairs(target: &[f64], baseline: &[f64]) -> Vec<Pair> {
    target
        .iter()
        .zip(baseline)
        .zip(0..)
        .map(|((&target, &baseline), cluster)| Pair { target, baseline, cluster })
        .collect()
}

fn close(got: Option<f64>, want: f64) {
    let got = got.unwrap();
    assert!((got - want).abs() < 1e-9, "{got} against {want}");
}

#[test]
fn the_difference_has_a_t_interval_on_the_paired_differences_and_pearsons_r() {
    let found = paired(&pairs(&[0.9, 0.8, 0.6, 1.0, 0.7], &[0.8, 0.8, 0.5, 0.7, 0.75]), CiLevel::Ci95).unwrap();
    close(Some(found.diff.value), 0.09);
    close(found.diff.se, 0.06);
    assert_eq!((found.pairs, found.diff.df), (5, Some(4)));
    close(found.diff.lo, -0.076_586_706_311_867_65);
    close(found.diff.hi, 0.256_586_706_311_867_64);
    close(found.r, 0.571_500_571_500_857_2);
}

#[test]
fn a_side_that_does_not_vary_has_no_r_and_no_pairs_no_difference() {
    let found = paired(&pairs(&[1.0, 1.0, 1.0], &[0.2, 0.5, 0.9]), CiLevel::Ci95).unwrap();
    assert_eq!(found.r, None);
    close(Some(found.diff.value), 0.466_666_666_666_666_6);
    assert_eq!(paired(&[], CiLevel::Ci95), None);
}

#[test]
fn shared_clusters_pair_as_one_unit() {
    let mut rows = pairs(&[0.9, 0.8, 0.6, 1.0], &[0.8, 0.8, 0.5, 0.7]);
    for row in &mut rows {
        row.cluster /= 2;
    }
    let found = paired(&rows, CiLevel::Ci95).unwrap();
    assert_eq!((found.pairs, found.diff.df), (4, Some(1)));
}
