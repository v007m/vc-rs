use vc_model::CiLevel;

use super::{t, z};

/// Two-sided quantiles at 80, 90, 95 and 99%, as R's `qt(c(.9, .95, .975, .995), df)` gives
/// them; checked against an independent computation from the exact finite-sum distribution
/// function for whole df (Abramowitz & Stegun 26.7.3–26.7.4), inverted by bisection.
const PUBLISHED: [(u32, [f64; 4]); 7] = [
    (1, [3.077_683_537, 6.313_751_515, 12.706_204_736, 63.656_741_163]),
    (2, [1.885_618_083, 2.919_985_580, 4.302_652_730, 9.924_843_201]),
    (10, [1.372_183_641, 1.812_461_123, 2.228_138_852, 3.169_272_673]),
    (30, [1.310_415_025, 1.697_260_887, 2.042_272_456, 2.749_995_654]),
    (31, [1.309_463_5, 1.695_518_8, 2.039_513_4, 2.744_041_9]),
    (40, [1.303_077_1, 1.683_851_0, 2.021_075_4, 2.704_459_3]),
    (120, [1.288_646_2, 1.657_650_9, 1.979_930_4, 2.617_421_1]),
];

#[test]
fn z_is_the_normal_quantile_python_statistics_gives() {
    let expected = [1.281_551_565_5, 1.644_853_627_0, 1.959_963_984_5, 2.575_829_303_5];
    for (level, want) in CiLevel::ALL.into_iter().zip(expected) {
        assert!((z(level) - want).abs() < 1e-9, "{level:?}");
    }
}

#[test]
fn t_matches_r_qt_from_the_table_and_within_1e_4_above_30() {
    for (df, row) in PUBLISHED {
        let tolerance = if df <= 30 { 1e-9 } else { 1e-4 };
        for (level, want) in CiLevel::ALL.into_iter().zip(row) {
            let got = t(level, df).unwrap();
            assert!((got - want).abs() < tolerance, "df {df} {level:?}: {got} against {want}");
        }
    }
}

#[test]
fn cornish_fisher_gives_the_design_check_at_40_and_tends_to_z() {
    assert!((t(CiLevel::Ci95, 40).unwrap() - 2.021_075).abs() < 1e-6);
    assert!((t(CiLevel::Ci95, 1000).unwrap() - 1.962_339_1).abs() < 1e-6, "qt(.975, 1000)");
    assert!((t(CiLevel::Ci99, 1_000_000).unwrap() - z(CiLevel::Ci99)).abs() < 1e-5);
}

#[test]
fn t_falls_as_df_grows_across_the_table_edge() {
    for level in CiLevel::ALL {
        let values: Vec<f64> = (1..=60).map(|df| t(level, df).unwrap()).collect();
        assert!(values.windows(2).all(|pair| pair[1] < pair[0]), "{level:?}");
    }
}

#[test]
fn no_df_has_no_quantile() {
    assert_eq!(t(CiLevel::Ci95, 0), None);
}
