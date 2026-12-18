//! Golden values from an independent computation in Python's `statistics` (`fmean`, `stdev`,
//! `NormalDist`) with t quantiles from the exact distribution function, to 1e-9.

use proptest::prelude::{prop, prop_assert, proptest};
use vc_model::CiLevel;

use super::super::interval::{n_eff, wilson};
use super::{RowValue, Spread};

const UNIT: (f64, f64) = (0.0, 1.0);

fn close(got: Option<f64>, want: f64) {
    let got = got.unwrap();
    assert!((got - want).abs() < 1e-9, "{got} against {want}");
}

fn rows(values: &[(f64, u32)], samples: u32) -> Vec<RowValue> {
    values.iter().map(|&(value, cluster)| RowValue { value, cluster, samples }).collect()
}

fn alone(values: &[f64]) -> Vec<RowValue> {
    let numbered: Vec<(f64, u32)> = values.iter().zip(0..).map(|(&value, cluster)| (value, cluster)).collect();
    rows(&numbered, 1)
}

#[test]
fn wilson_gives_the_design_and_textbook_bounds() {
    let z = 1.959_963_984_5;
    let (lo, hi) = wilson(0.9, 20.0, z);
    close(Some(lo), 0.698_966_354_771_512_8);
    close(Some(hi), 0.972_133_518_786_231_9);
    let (lo, hi) = wilson(0.0, 10.0, z);
    assert!(lo.abs() < 1e-15, "0 of 10 starts at 0");
    close(Some(hi), 0.277_532_799_862_889_03);
    let (lo, hi) = wilson(1.0, 10.0, z);
    close(Some(lo), 0.722_467_200_137_110_9);
    close(Some(hi), 1.0);
}

#[test]
fn n_eff_takes_its_low_end_at_the_boundaries_and_its_high_end_with_no_variance() {
    assert!((n_eff(0.0, 0.01, (5.0, 15.0)) - 5.0).abs() < 1e-12);
    assert!((n_eff(1.0, 0.0, (5.0, 15.0)) - 5.0).abs() < 1e-12);
    assert!((n_eff(0.5, 0.0, (5.0, 15.0)) - 15.0).abs() < 1e-12);
    assert!((n_eff(0.5, 1.0, (5.0, 15.0)) - 5.0).abs() < 1e-12, "clamped up to the units");
    assert!((n_eff(0.5, 0.001, (5.0, 15.0)) - 15.0).abs() < 1e-12, "clamped down to the samples");
}

#[test]
fn one_sample_per_row_gives_n_eff_n_and_plain_wilson() {
    let values: Vec<f64> = (0..20).map(|at| if at < 18 { 1.0 } else { 0.0 }).collect();
    let estimate = Spread::of(&alone(&values)).unwrap().share_interval(CiLevel::Ci95);
    close(Some(estimate.value), 0.9);
    close(estimate.n_eff, 20.0);
    close(estimate.lo, 0.698_966_354_771_512_8);
    close(estimate.hi, 0.972_133_518_786_231_9);
}

#[test]
fn repeated_rows_give_an_effective_n_between_rows_and_samples() {
    let shares = [1.0, 2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0];
    let numbered: Vec<(f64, u32)> = shares.iter().zip(0..).map(|(&share, row)| (share, row)).collect();
    let estimate = Spread::of(&rows(&numbered, 3)).unwrap().share_interval(CiLevel::Ci95);
    close(Some(estimate.value), 0.6);
    close(estimate.n_eff, 7.941_176_470_588_234);
    close(estimate.lo, 0.285_777_952_697_289_3);
    close(estimate.hi, 0.849_016_620_405_787_2);
    close(estimate.se, (0.24 / 7.941_176_470_588_234_f64).sqrt());
}

#[test]
fn unclustered_rows_give_students_t_on_their_means() {
    let estimate = Spread::of(&alone(&[0.2, 0.5, 0.9, 0.4, 0.7])).unwrap().t_interval(CiLevel::Ci95, UNIT);
    close(Some(estimate.value), 0.54);
    close(estimate.se, 0.120_830_459_735_945_72);
    assert_eq!(estimate.df, Some(4));
    close(estimate.lo, 0.204_520_861_507_334_45);
    close(estimate.hi, 0.875_479_138_492_665_7);
}

#[test]
fn clustered_rows_give_cr1_with_c_minus_1_df_clamped_to_the_range() {
    let values = [(0.2, 0), (0.5, 0), (0.9, 1), (0.4, 2), (0.7, 2), (1.0, 3)];
    let spread = Spread::of(&rows(&values, 1)).unwrap();
    assert_eq!((spread.rows, spread.clusters, spread.samples), (6, 4, 6));
    let estimate = spread.t_interval(CiLevel::Ci95, UNIT);
    close(Some(estimate.value), 0.616_666_666_666_666_7);
    close(estimate.se, 0.140_032_330_188_219);
    assert_eq!(estimate.df, Some(3));
    close(estimate.lo, 0.171_021_294_838_901_1);
    close(estimate.hi, 1.0);
}

#[test]
fn fewer_than_two_units_give_no_interval() {
    let one = Spread::of(&rows(&[(0.4, 0), (0.8, 0)], 3)).unwrap();
    assert_eq!(one.t_interval(CiLevel::Ci95, UNIT).lo, None);
    assert_eq!(one.share_interval(CiLevel::Ci95).lo, None);
    assert!((one.share_interval(CiLevel::Ci95).value - 0.6).abs() < 1e-12);
    assert_eq!(Spread::of(&[]), None);
}

proptest! {
    #[test]
    fn cr1_with_every_row_its_own_cluster_is_the_plain_formula(
        values in prop::collection::vec(0.0f64..=1.0, 2..30),
    ) {
        let plain = Spread::of(&alone(&values)).unwrap().t_interval(CiLevel::Ci90, UNIT);
        let count = f64::from(u32::try_from(values.len()).unwrap());
        let mean = values.iter().sum::<f64>() / count;
        let variance = values.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / (count - 1.0);
        prop_assert!((plain.se.unwrap() - (variance / count).sqrt()).abs() < 1e-12);
    }

    #[test]
    fn every_interval_holds_its_point_within_0_and_1(
        values in prop::collection::vec((0.0f64..=1.0, 0u32..6, 1u32..5), 1..40),
    ) {
        let rows: Vec<RowValue> =
            values.iter().map(|&(value, cluster, samples)| RowValue { value, cluster, samples }).collect();
        let spread = Spread::of(&rows).unwrap();
        for estimate in [spread.share_interval(CiLevel::Ci99), spread.t_interval(CiLevel::Ci80, UNIT)] {
            let (lo, hi) = (estimate.lo.unwrap_or(estimate.value), estimate.hi.unwrap_or(estimate.value));
            prop_assert!((0.0..=1.0).contains(&lo) && (0.0..=1.0).contains(&hi));
            prop_assert!(lo <= estimate.value + 1e-12 && estimate.value <= hi + 1e-12);
        }
    }

    #[test]
    fn the_order_rows_arrive_in_changes_nothing_but_rounding(
        values in prop::collection::vec((0.0f64..=1.0, 0u32..6), 2..30),
    ) {
        let forward = Spread::of(&rows(&values, 2)).unwrap().share_interval(CiLevel::Ci95);
        let reversed: Vec<(f64, u32)> = values.iter().rev().copied().collect();
        let backward = Spread::of(&rows(&reversed, 2)).unwrap().share_interval(CiLevel::Ci95);
        prop_assert!((forward.value - backward.value).abs() < 1e-12);
        prop_assert!((forward.lo.unwrap_or(0.0) - backward.lo.unwrap_or(0.0)).abs() < 1e-9);
    }
}
