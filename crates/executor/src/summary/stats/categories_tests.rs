//! Golden values: Shannon entropies from Python's `math.log2`; total variation by hand.

use std::collections::BTreeMap;

use vc_model::CiLevel;

use super::{Unit, distance, entropy, shares};

fn unit(cluster: u32, counts: &[(&str, u32)]) -> Unit {
    Unit { cluster, counts: counts.iter().map(|&(name, count)| (name.to_owned(), count)).collect() }
}

fn map(pairs: &[(&str, f64)]) -> BTreeMap<String, f64> {
    pairs.iter().map(|&(name, share)| (name.to_owned(), share)).collect()
}

#[test]
fn a_uniform_two_way_split_has_one_bit() {
    let (mean, dropped) = entropy(&[unit(0, &[("a", 3), ("b", 3)])]);
    assert!((mean.unwrap() - 1.0).abs() < 1e-12);
    assert_eq!(dropped, 0);
}

#[test]
fn one_category_has_no_entropy_and_it_is_a_positive_zero() {
    let (mean, _) = entropy(&[unit(0, &[("pass", 4)])]);
    assert_eq!(mean.map(f64::to_bits), Some(0.0_f64.to_bits()), "never -0, which reports print as -0.00");
}

#[test]
fn entropy_averages_units_and_drops_those_with_one_observation() {
    let units = [unit(0, &[("a", 3), ("b", 1)]), unit(1, &[("a", 1), ("b", 1), ("c", 1)]), unit(2, &[("a", 1)])];
    let (mean, dropped) = entropy(&units);
    let want = f64::midpoint(0.811_278_124_459_132_8, 1.584_962_500_721_156);
    assert!((mean.unwrap() - want).abs() < 1e-12);
    assert_eq!(dropped, 1);
    assert_eq!(entropy(&[unit(0, &[("a", 1)])]), (None, 1));
}

#[test]
fn shares_are_mean_per_unit_shares_with_intervals() {
    let units = [unit(0, &[("a", 3), ("b", 1)]), unit(1, &[("a", 1), ("b", 1)])];
    let found = shares(&units, CiLevel::Ci95);
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert!((found[0].1.value - 0.625).abs() < 1e-12);
    assert!((found[1].1.value - 0.375).abs() < 1e-12);
    assert!(found[0].1.lo.is_some(), "two units give an interval");
    let one = shares(&units[..1], CiLevel::Ci95);
    assert_eq!(one[0].1.lo, None, "one unit gives the point only");
}

#[test]
fn distance_is_total_variation_over_the_union() {
    let found = map(&[("a", 0.5), ("b", 0.3), ("c", 0.2)]);
    let reference = map(&[("a", 0.4), ("b", 0.4), ("d", 0.2)]);
    assert!((distance(&found, &reference) - 0.3).abs() < 1e-12);
    assert!(distance(&reference, &reference).abs() < 1e-12);
}
