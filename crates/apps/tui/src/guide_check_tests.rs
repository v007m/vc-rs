use super::{Check, Found, RunSeen, Seen, StepView, Verdict, judge_all};
use crate::guide_yaml::Yaml;

fn check(yaml: &str) -> Check {
    let parsed = Yaml::parse(yaml).unwrap();
    let (name, argument) = parsed.entries().first().unwrap();
    Check::new(name, argument).unwrap()
}

fn judge(yaml: &str, seen: &Seen, commands: &[Vec<String>]) -> Verdict {
    check(yaml).judge(&StepView { seen, commands })
}

fn passed(yaml: &str, seen: &Seen) -> bool {
    judge(yaml, seen, &[]) == Verdict::Passed
}

fn found(code: &str, error: bool) -> Found {
    Found { code: code.to_owned(), message: "unknown step".to_owned(), path: "a.test.yaml".to_owned(), line: 4, error }
}

fn run(id: &str, tests: &[(&str, bool)]) -> RunSeen {
    RunSeen { id: id.to_owned(), tests: tests.iter().map(|(test, passed)| ((*test).to_owned(), *passed)).collect() }
}

#[test]
fn clean_check_waits_for_a_check_then_for_the_errors_to_go() {
    let mut seen = Seen::default();
    assert_eq!(judge("cleanCheck: true", &seen, &[]), Verdict::Waiting("checking…".to_owned()));
    seen.checked = true;
    seen.diagnostics = vec![found("V4001", false)];
    assert!(passed("cleanCheck: true", &seen), "a warning does not stop it");
    seen.diagnostics.push(found("V2105", true));
    let Verdict::Waiting(why) = judge("cleanCheck: true", &seen, &[]) else { panic!("an error stops it") };
    assert_eq!(why, "fix V2105 at a.test.yaml:4: unknown step");
}

#[test]
fn file_has_reads_the_named_file() {
    let mut seen = Seen::default();
    let yaml = "fileHas: {path: a.test.yaml, text: 'status: 200'}";
    assert_eq!(judge(yaml, &seen, &[]), Verdict::Waiting("a.test.yaml does not have `status: 200` yet".to_owned()));
    seen.files.insert("a.test.yaml".to_owned(), "expect:\n  status: 200\n".to_owned());
    assert!(passed(yaml, &seen));
    seen.files.insert("a.test.yaml".to_owned(), "expect:\n  status: 404\n".to_owned());
    assert!(!passed(yaml, &seen));
}

#[test]
fn diagnostic_wants_its_code_at_any_severity() {
    let mut seen = Seen { checked: true, ..Seen::default() };
    assert!(!passed("diagnostic: V2105", &seen));
    seen.diagnostics = vec![found("V2105", true)];
    assert!(passed("diagnostic: V2105", &seen));
}

#[test]
fn run_checks_read_the_newest_run_that_ran_the_test() {
    let mut seen = Seen::default();
    let Verdict::Waiting(why) = judge("runPassed: u.crud#listsUsers", &seen, &[]) else { panic!("no run yet") };
    assert!(why.contains(":run"), "{why}");
    seen.runs = vec![run("7", &[("u.crud#other", true)]), run("6", &[("u.crud#listsUsers", false)])];
    assert!(passed("runFailed: u.crud#listsUsers", &seen), "the newest run with the test counts");
    assert!(!passed("runPassed: u.crud#listsUsers", &seen));
    seen.runs.insert(0, run("8", &[("u.crud#listsUsers", true)]));
    assert!(passed("runPassed: u.crud#listsUsers", &seen));
    assert_eq!(
        judge("runFailed: u.crud#listsUsers", &seen, &[]),
        Verdict::Waiting("u.crud#listsUsers did not fail in run 8".to_owned())
    );
}

#[test]
fn a_test_with_example_rows_passes_only_when_every_row_did() {
    let seen = Seen { runs: vec![run("3", &[("u.crud#rows", true), ("u.crud#rows", false)])], ..Seen::default() };
    assert!(passed("runFailed: u.crud#rows", &seen));
}

#[test]
fn ran_matches_the_first_words_typed() {
    let seen = Seen::default();
    let typed = |line: &str| vec![line.split(' ').map(str::to_owned).collect::<Vec<_>>()];
    assert_eq!(judge("ran: check", &seen, &[]), Verdict::Waiting("type :check".to_owned()));
    assert_eq!(judge("ran: check", &seen, &typed("check --json")), Verdict::Passed);
    assert_eq!(judge("ran: run u.crud", &seen, &typed("run")), Verdict::Waiting("type :run u.crud".to_owned()));
}

#[test]
fn every_check_of_a_step_must_pass_and_the_first_failure_is_told() {
    let seen = Seen { checked: true, ..Seen::default() };
    let checks = [check("cleanCheck: true"), check("ran: check")];
    assert_eq!(
        judge_all(&checks, &StepView { seen: &seen, commands: &[] }),
        Verdict::Waiting("type :check".to_owned())
    );
    let commands = [vec!["check".to_owned()]];
    assert_eq!(judge_all(&checks, &StepView { seen: &seen, commands: &commands }), Verdict::Passed);
}

#[test]
fn unknown_checks_and_wrong_arguments_are_refused_with_the_reason() {
    let refused = |name: &str, argument: &str| Check::new(name, &Yaml::parse(argument).unwrap()).unwrap_err();
    assert!(refused("passes", "true").contains("the checks are cleanCheck, fileHas"));
    assert_eq!(refused("cleanCheck", "yes"), "`cleanCheck` takes `true`");
    assert_eq!(refused("fileHas", "{path: a}"), "`fileHas` takes `{path, text}`");
    assert_eq!(refused("runPassed", "[a]"), "`runPassed` takes one word of text");
}
