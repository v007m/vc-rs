use std::collections::BTreeSet;

use vc_model::{Plan, PlannedFile};
use vc_planner::{PlanError, Selection};

use crate::common;

const RUNNABLE: &[&str] = &["paysOrder", "voidsOrder", "listsUsers", "createsUser", "readsWarm"];

fn tags(exprs: &[&str]) -> Selection {
    Selection { tags: exprs.iter().map(|expr| (*expr).to_owned()).collect(), ..Selection::default() }
}

fn paths(paths: &[&str]) -> Selection {
    Selection { paths: paths.iter().map(|path| (*path).to_owned()).collect(), ..Selection::default() }
}

fn changed(files: &[&str]) -> Selection {
    Selection {
        changed: Some(files.iter().map(|file| (*file).to_owned()).collect::<BTreeSet<_>>()),
        ..Selection::default()
    }
}

/// A selector case: its name, the selection, the tests it plans and the tests it reports skipped.
type Row = (&'static str, Selection, &'static [&'static str], &'static [&'static str]);

#[test]
fn each_selector_kind_picks_its_tests() {
    let program = common::project();
    let filtered = Selection { tags: vec!["slow".into()], ..common::ids(&["users.crud"]) };
    let table: Vec<Row> = vec![
        ("everything", Selection::default(), RUNNABLE, &["runsOld", "refundsOrder"]),
        ("a test ID", common::ids(&["users.crud#readsWarm"]), &["readsWarm"], &[]),
        (
            "two test IDs",
            common::ids(&["orders.checkout#paysOrder", "users.crud#readsWarm"]),
            &["paysOrder", "readsWarm"],
            &[],
        ),
        ("a file ID", common::ids(&["users.crud"]), &["listsUsers", "createsUser", "readsWarm"], &[]),
        ("a skipped file", common::ids(&["legacy.old"]), &[], &["runsOld"]),
        ("a glob over IDs", common::ids(&["orders.*"]), &["paysOrder", "voidsOrder"], &["refundsOrder"]),
        ("a glob over tests", common::ids(&["*#creates*"]), &["createsUser"], &[]),
        ("a path given as an ID", common::ids(&["services/orders"]), &["paysOrder", "voidsOrder"], &["refundsOrder"]),
        ("a folder", paths(&["services/orders/"]), &["paysOrder", "voidsOrder"], &["refundsOrder"]),
        ("a file", paths(&["./services/users/crud.test.yaml"]), &["listsUsers", "createsUser", "readsWarm"], &[]),
        ("the root", paths(&["."]), RUNNABLE, &["runsOld", "refundsOrder"]),
        ("a tag", tags(&["slow"]), &["createsUser"], &["refundsOrder"]),
        ("a tag expression", tags(&["checkout & !slow"]), &["paysOrder", "voidsOrder"], &[]),
        ("two tag flags", tags(&["smoke", "!slow"]), &["listsUsers", "readsWarm"], &[]),
        (
            "grep",
            Selection { grep: Some("ORDER".into()), ..Selection::default() },
            &["paysOrder", "voidsOrder"],
            &["refundsOrder"],
        ),
        ("a changed api file", changed(&["users"]), &["listsUsers", "createsUser", "readsWarm"], &["runsOld"]),
        ("a changed test file", changed(&["orders.checkout"]), &["paysOrder", "voidsOrder"], &["refundsOrder"]),
        ("an ID and a filter", filtered, &["createsUser"], &[]),
    ];
    for (case, selection, expected, expected_skipped) in table {
        let plan = common::planned(&program, &selection);
        assert_eq!(common::tests(&program, &plan), expected, "{case}");
        assert_eq!(common::skipped(&program, &plan), expected_skipped, "{case}");
    }
}

#[test]
fn each_planned_file_lists_the_skipped_tests_of_its_own() {
    let program = common::project();
    let plan = common::planned(&program, &common::ids(&["orders.checkout", "users.crud"]));
    let of_file = |file: &PlannedFile| Plan { skipped: file.skipped.clone(), ..Plan::default() };
    let skipped: Vec<Vec<&str>> = plan.files.iter().map(|file| common::skipped(&program, &of_file(file))).collect();
    assert_eq!(skipped, [vec!["refundsOrder"], vec![]]);
}

#[test]
fn include_skipped_plans_skipped_tests_and_files() {
    let program = common::project();
    let plan = common::planned(&program, &Selection { include_skipped: true, ..Selection::default() });
    let all = ["runsOld", "paysOrder", "refundsOrder", "voidsOrder", "listsUsers", "createsUser", "readsWarm"];
    assert_eq!(common::tests(&program, &plan), all);
    assert_eq!(plan.skipped, []);
}

#[test]
fn an_instance_selector_picks_one_instance() {
    let program = common::project();
    let plan = common::planned(&program, &common::ids(&["users.crud#listsUsers:2"]));
    assert_eq!(common::slots(&program, &plan, "users.crud#listsUsers"), [(None, 1)]);
    let both = common::planned(&program, &common::ids(&["users.crud#listsUsers:2", "users.crud#listsUsers:1"]));
    assert_eq!(common::slots(&program, &both, "users.crud#listsUsers"), [(None, 0), (None, 1)]);
    let whole = common::planned(&program, &common::ids(&["users.crud#listsUsers:2", "users.crud"]));
    assert_eq!(common::slots(&program, &whole, "users.crud#listsUsers"), [(None, 0), (None, 1)]);
}

#[test]
fn a_tag_that_matches_nothing_is_refused_with_the_tag() {
    let program = common::project();
    let error = common::try_plan(&program, &tags(&["nope"])).unwrap_err();
    assert_eq!(error, PlanError::NothingSelected { reason: "no test has the tag `nope`".into(), suggestion: None });
    assert_eq!(error.help().as_deref(), Some("`vc list tests` lists the tests and their tags"));
}

/// A lone `--tag` that only a near tag would match names that tag; an expression gets none.
#[test]
fn a_tag_close_to_a_known_one_suggests_it() {
    let program = common::project();
    for (wanted, near) in [("Smoke", Some("smoke")), ("slw", Some("slow")), ("Smoke,nope", None), ("zzzz", None)] {
        let error = common::try_plan(&program, &tags(&[wanted])).unwrap_err();
        let PlanError::NothingSelected { suggestion, .. } = &error else { panic!("{error:?}") };
        assert_eq!(suggestion.as_deref(), near, "{wanted}");
    }
    let error = common::try_plan(&program, &tags(&["Smoke"])).unwrap_err();
    assert_eq!(error.help().as_deref(), Some("did you mean the tag `smoke`?"));
}

/// A tag some test has is never offered back: `-t smoke --grep nomatch` is empty because of the
/// grep, so the help is the general one, not "did you mean the tag `smoke`?".
#[test]
fn a_tag_a_test_has_is_not_suggested_when_another_filter_empties_the_selection() {
    let program = common::project();
    let selection = Selection { tags: vec!["smoke".into()], grep: Some("nomatch".into()), ..Selection::default() };
    let error = common::try_plan(&program, &selection).unwrap_err();
    let reason = "no test has the tag `smoke` and matches `--grep nomatch`";
    assert_eq!(error, PlanError::NothingSelected { reason: reason.into(), suggestion: None });
    assert_eq!(error.help().as_deref(), Some("`vc list tests` lists the tests and their tags"));
}

#[test]
fn every_filter_names_itself_in_the_reason_of_an_empty_selection() {
    let program = common::project();
    let grep = Selection { grep: Some("zzz".into()), ..Selection::default() };
    let both = Selection { tags: vec!["checkout".into(), "smoke".into()], ..Selection::default() };
    let several = Selection { tags: vec!["checkout & smoke".into()], ..Selection::default() };
    let mixed = Selection { tags: vec!["nope".into()], grep: Some("zzz".into()), ..Selection::default() };
    let table = [
        (grep, "no test matches `--grep zzz`"),
        (both, "no test matches the tags `checkout` and `smoke`"),
        (several, "no test matches the tags `checkout & smoke`"),
        (mixed, "no test has the tag `nope` and matches `--grep zzz`"),
    ];
    for (selection, reason) in table {
        let error = common::try_plan(&program, &selection).unwrap_err();
        assert_eq!(error, PlanError::NothingSelected { reason: reason.into(), suggestion: None });
    }
}

#[test]
fn a_changed_selection_that_touches_no_test_is_not_a_failure() {
    let program = common::project();
    let error = common::try_plan(&program, &changed(&["nothing.here"])).unwrap_err();
    assert_eq!(error, PlanError::NothingChanged);
    let touched = Selection { tags: vec!["nope".into()], ..changed(&["users"]) };
    let error = common::try_plan(&program, &touched).unwrap_err();
    assert_eq!(error, PlanError::NothingSelected { reason: "no test has the tag `nope`".into(), suggestion: None });
}

#[test]
fn bad_selectors_are_errors_with_help() {
    let program = common::project();
    let unknown = common::try_plan(&program, &common::ids(&["users.crud#listUsers"])).unwrap_err();
    let PlanError::UnknownSelector { suggestions, .. } = &unknown else { panic!("{unknown:?}") };
    assert_eq!(suggestions.first().map(String::as_str), Some("users.crud#listsUsers"));
    assert_eq!(unknown.help().as_deref(), Some("did you mean `users.crud#listsUsers`?"));
    let file = common::try_plan(&program, &common::ids(&["users.crd"])).unwrap_err();
    assert!(
        matches!(file, PlanError::UnknownSelector { ref suggestions, .. } if suggestions.contains(&"users.crud".to_owned()))
    );
    let folder = common::try_plan(&program, &common::ids(&["legacy"])).unwrap_err();
    assert_eq!(folder.help().as_deref(), Some("did you mean `legacy.old`?"));
}

#[test]
fn bad_ordinals_globs_tag_expressions_and_paths_are_errors() {
    let program = common::project();
    let errors = [
        (
            common::ids(&["users.crud#listsUsers:3"]),
            PlanError::NoSuchInstance { selector: "users.crud#listsUsers:3".into(), count: 2 },
        ),
        (
            common::ids(&["users.crud#listsUsers:0"]),
            PlanError::NoSuchInstance { selector: "users.crud#listsUsers:0".into(), count: 2 },
        ),
    ];
    for (selection, expected) in errors {
        assert_eq!(common::try_plan(&program, &selection), Err(expected));
    }
    assert!(matches!(common::try_plan(&program, &common::ids(&["users.[a"])), Err(PlanError::BadGlob { .. })));
    assert!(matches!(common::try_plan(&program, &tags(&["smoke slow"])), Err(PlanError::BadTagExpr { .. })));
    assert!(matches!(common::try_plan(&program, &paths(&["services/nope"])), Err(PlanError::UnknownSelector { .. })));
}
