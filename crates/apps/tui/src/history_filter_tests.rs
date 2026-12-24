use std::collections::BTreeSet;

use vc_engine::RunFilter;

use super::{described, next};

#[test]
fn next_steps_through_the_values_seen_then_back_to_any() {
    let values: BTreeSet<String> = ["load", "run"].map(str::to_owned).into();
    let first = next(&values, None);
    assert_eq!(first.as_deref(), Some("load"));
    let second = next(&values, first.as_ref());
    assert_eq!(second.as_deref(), Some("run"));
    assert_eq!(next(&values, second.as_ref()), None);
    assert_eq!(next(&values, Some(&"gone".to_owned())).as_deref(), Some("load"), "a value no longer seen steps on");
    assert_eq!(next(&BTreeSet::new(), None), None);
}

#[test]
fn the_filters_in_force_are_named_in_order() {
    assert_eq!(described(&RunFilter::default()), "");
    let filter = RunFilter { kind: Some("run".to_owned()), branch: Some("main".to_owned()), ..RunFilter::default() };
    assert_eq!(described(&filter), " · kind run · branch main");
}
