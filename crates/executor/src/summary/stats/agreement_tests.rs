//! Golden values: the worked example of Wikipedia's "Cohen's kappa" article (50 items: 20 both
//! yes, 5 human yes and judge no, 10 human no and judge yes, 15 both no; observed 0.7, chance 0.5,
//! κ = 0.4), with Wilson bounds from Python's `NormalDist`, to 1e-9.

use vc_model::CiLevel;

use super::{Labelled, kappa, tnr, tpr};

fn table() -> Vec<Labelled> {
    let cells = [(20, true, 1.0), (5, true, 0.0), (10, false, 1.0), (15, false, 0.0)];
    let mut rows = Vec::new();
    for (count, human, share) in cells {
        for _ in 0..count {
            let cluster = u32::try_from(rows.len()).unwrap();
            rows.push(Labelled { share, human, cluster, samples: 1 });
        }
    }
    rows
}

fn close(got: Option<f64>, want: f64) {
    let got = got.unwrap();
    assert!((got - want).abs() < 1e-9, "{got} against {want}");
}

#[test]
fn tpr_and_tnr_read_each_human_side_with_wilson_bounds() {
    let rows = table();
    let tpr = tpr(&rows, CiLevel::Ci95).unwrap();
    close(Some(tpr.value), 0.8);
    close(tpr.lo, 0.608_690_496_304_596_7);
    close(tpr.hi, 0.911_394_153_131_974_2);
    let tnr = tnr(&rows, CiLevel::Ci95).unwrap();
    close(Some(tnr.value), 0.6);
    close(tnr.lo, 0.407_394_573_589_67);
    close(tnr.hi, 0.765_966_976_222_520_3);
}

#[test]
fn kappa_matches_the_published_example() {
    close(kappa(&table()), 0.4);
}

#[test]
fn certain_chance_agreement_and_no_rows_have_no_kappa() {
    let all_pass = vec![Labelled { share: 1.0, human: true, cluster: 0, samples: 1 }; 3];
    assert_eq!(kappa(&all_pass), None);
    assert_eq!(kappa(&[]), None);
    assert_eq!(tnr(&all_pass, CiLevel::Ci95), None, "no human-fail rows");
}

#[test]
fn repeated_samples_weigh_each_row_once() {
    let rows = [
        Labelled { share: 2.0 / 3.0, human: true, cluster: 0, samples: 3 },
        Labelled { share: 1.0, human: true, cluster: 1, samples: 3 },
        Labelled { share: 1.0 / 3.0, human: false, cluster: 2, samples: 3 },
    ];
    close(tpr(&rows, CiLevel::Ci95).map(|rate| rate.value), 5.0 / 6.0);
    close(tnr(&rows, CiLevel::Ci95).map(|rate| rate.value), 2.0 / 3.0);
}
