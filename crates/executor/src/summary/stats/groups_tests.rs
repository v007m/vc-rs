//! Golden values from Python's `statistics` (`fmean`, `stdev`, `NormalDist`), to 1e-9.

use vc_model::CiLevel;

use super::super::rows::RowValue;
use super::{gap, groups};

fn rows(groups: &[(&str, &[f64])]) -> Vec<(String, RowValue)> {
    let mut cluster = 0;
    let mut found = Vec::new();
    for (name, values) in groups {
        for &value in *values {
            found.push(((*name).to_owned(), RowValue { value, cluster, samples: 1 }));
            cluster += 1;
        }
    }
    found
}

fn close(got: Option<f64>, want: f64) {
    let got = got.unwrap();
    assert!((got - want).abs() < 1e-9, "{got} against {want}");
}

#[test]
fn each_group_has_its_mean_in_name_order() {
    let found = groups(&rows(&[("shipping", &[0.5, 0.7, 0.6, 0.4]), ("billing", &[0.9, 0.8, 1.0])]), CiLevel::Ci95);
    let names: Vec<&str> = found.iter().map(|group| group.name.as_str()).collect();
    assert_eq!(names, ["billing", "shipping"]);
    close(Some(found[0].mean.value), 0.9);
    close(found[0].mean.se, 0.057_735_026_918_962_57);
    close(found[1].mean.se, 0.064_549_722_436_790_26);
}

#[test]
fn gap_is_max_minus_min_with_an_unpaired_normal_interval() {
    let found = groups(&rows(&[("billing", &[0.9, 0.8, 1.0]), ("shipping", &[0.5, 0.7, 0.6, 0.4])]), CiLevel::Ci95);
    let gap = gap(&found, None, CiLevel::Ci95).unwrap();
    close(Some(gap.value), 0.35);
    close(gap.lo, 0.180_262_139_888_574_34);
    close(gap.hi, 0.519_737_860_111_425_6);
}

#[test]
fn a_baseline_group_measures_the_largest_distance_from_it() {
    let found = groups(&rows(&[("a", &[0.5, 0.5]), ("b", &[0.6, 0.6]), ("c", &[0.2, 0.2])]), CiLevel::Ci95);
    close(gap(&found, Some("b"), CiLevel::Ci95).map(|gap| gap.value), 0.4);
    close(gap(&found, Some("a"), CiLevel::Ci95).map(|gap| gap.value), 0.3);
    close(gap(&found, None, CiLevel::Ci95).map(|gap| gap.value), 0.4);
    assert_eq!(gap(&found, Some("z"), CiLevel::Ci95), None, "no rows in the baseline group");
}

#[test]
fn one_group_has_no_gap_and_one_row_groups_no_interval() {
    let one = groups(&rows(&[("a", &[0.5, 0.7])]), CiLevel::Ci95);
    assert_eq!(gap(&one, None, CiLevel::Ci95), None);
    let singles = groups(&rows(&[("a", &[0.5]), ("b", &[0.9])]), CiLevel::Ci95);
    let gap = gap(&singles, None, CiLevel::Ci95).unwrap();
    assert_eq!((gap.lo, gap.hi), (None, None));
}
