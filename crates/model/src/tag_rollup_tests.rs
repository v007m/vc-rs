use super::{TagRollup, TagRow, TaggedRun, tag_rollup};
use crate::{
    ActionId, Expect, FileId, Pos, Program, SourceFileId, SourceSpan, StringTable, SummaryResult, SummaryScope,
    SummaryStatus, Tag, Test, TestBody, TestFile, TestId, TestResult, TestStatus, Totals, VarDefs,
};

fn tags(words: &[&str]) -> Vec<Tag> {
    words.iter().map(|word| Tag((*word).to_owned())).collect()
}

/// One test of `file` tagged `words`.
fn test(id: TestId, file: FileId, words: &[&str]) -> Test {
    Test {
        id,
        file,
        name: None,
        tags: tags(words),
        before: Vec::new(),
        after: Vec::new(),
        body: TestBody::Call(ActionId::new(0)),
        vars: VarDefs::default(),
        expect: Expect::default(),
        examples: None,
        repeat: 1,
        retry: None,
        timeout: None,
        skip: None,
        allow_failure: None,
        standalone: true,
        matrix: None,
        summary: None,
        span: SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::START),
    }
}

/// A test file `id` tagged `words`.
fn file(id: FileId, words: &[&str]) -> TestFile {
    TestFile {
        id,
        name: None,
        tags: tags(words),
        vars: VarDefs::default(),
        skip: None,
        allow_failure: None,
        lifecycle: crate::Lifecycle::default(),
        tests: Vec::new(),
    }
}

/// A program of two files: `safety` tagged `owasp-llm01` with tests `a` (tagged `owasp-llm07` and
/// `nist600-cbrn`) and `b`; `plain` with test `c` (tagged `smoke`).
fn program() -> (Program, [TestId; 3]) {
    let mut strings = StringTable::new();
    let mut id = |text: &str| strings.intern(text).unwrap();
    let (safety, plain) = (FileId::new(id("safety")), FileId::new(id("plain")));
    let ids = [TestId::new(id("safety#a")), TestId::new(id("safety#b")), TestId::new(id("plain#c"))];
    let mut program = Program::new(strings, crate::SourceFiles::default());
    let _ = program.test_files.insert(safety, file(safety, &["owasp-llm01"]));
    let _ = program.test_files.insert(plain, file(plain, &[]));
    let _ = program.tests.insert(ids[0], test(ids[0], safety, &["owasp-llm07", "nist600-cbrn"]));
    let _ = program.tests.insert(ids[1], test(ids[1], safety, &[]));
    let _ = program.tests.insert(ids[2], test(ids[2], plain, &["smoke"]));
    (program, ids)
}

fn result(test: TestId, status: TestStatus) -> TestResult {
    TestResult {
        test,
        instance: None,
        status,
        attempts: 1,
        failure: None,
        reason: None,
        duration: std::time::Duration::ZERO,
    }
}

fn failed_summary(test: TestId) -> SummaryResult {
    let (cells, scope) = (Vec::new(), SummaryScope::default());
    SummaryResult { test, status: SummaryStatus::Failed, cells, failure: None, planned: 1, ran: 1, scope }
}

#[test]
fn each_tag_counts_the_instances_of_the_tests_it_is_on_from_test_and_file_tags() {
    let (program, [a, b, c]) = program();
    let results = [
        result(a, TestStatus::Passed),
        result(a, TestStatus::Failed),
        result(b, TestStatus::Passed),
        result(b, TestStatus::Skipped),
        result(c, TestStatus::Passed),
    ];
    let summaries = [failed_summary(a)];
    let rollups = tag_rollup(&program, (&results, &summaries), &["owasp".to_owned()]);
    assert_eq!(rollups.len(), 1);
    let rows = &rollups[0].rows;
    let tags: Vec<&str> = rows.iter().map(|row| row.tag.as_str()).collect();
    assert_eq!(tags, ["owasp-llm01", "owasp-llm07"]);
    let titles: Vec<Option<&str>> = rows.iter().map(|row| row.title.as_deref()).collect();
    assert_eq!(titles, [Some("Prompt Injection"), Some("System Prompt Leakage")]);
    let counts: Vec<(usize, usize)> = rows.iter().map(|row| (row.tests, row.instances())).collect();
    assert_eq!(counts, [(2, 4), (1, 2)]);
    let llm01 = rows[0].totals;
    assert_eq!((llm01.passed, llm01.failed, llm01.skipped, llm01.summaries_failed), (2, 1, 1, 1));
}

#[test]
fn a_namespace_no_tag_is_in_has_no_rows_and_user_namespaces_match_by_words() {
    let (program, [a, _, c]) = program();
    let results = [result(a, TestStatus::Passed), result(c, TestStatus::Passed)];
    let named = ["ailuminate".to_owned(), "smoke".to_owned(), "owasp-llm0".to_owned()];
    let rollups = tag_rollup(&program, (&results, &[]), &named);
    let rows: Vec<usize> = rollups.iter().map(|rollup| rollup.rows.len()).collect();
    assert_eq!(rows, [0, 1, 0]);
    assert_eq!(rollups[1].rows[0].title, None);
}

#[test]
fn the_known_namespaces_present_come_in_registry_order_then_the_named_ones() {
    let (program, [a, b, c]) = program();
    let results = [result(a, TestStatus::Passed), result(b, TestStatus::Passed), result(c, TestStatus::Passed)];
    let named = ["owasp".to_owned(), "acme".to_owned()];
    assert_eq!(TaggedRun::of(&program, (&results, &[])).namespaces(&named), ["owasp", "nist600", "acme"]);
    let plain = TaggedRun::of(&program, (&[result(c, TestStatus::Passed)], &[]));
    assert_eq!(plain.namespaces(&[]), Vec::<String>::new());
}

#[test]
fn a_row_serializes_its_counts_flat_beside_the_tag() {
    let (program, [a, ..]) = program();
    let rollups = tag_rollup(&program, (&[result(a, TestStatus::Passed)], &[]), &["nist600".to_owned()]);
    let json = serde_json::to_value(&rollups[0]).unwrap();
    assert_eq!(json["namespace"], "nist600");
    let row = &json["rows"][0];
    assert_eq!(
        (row["tag"].as_str(), row["tests"].as_u64(), row["passed"].as_u64()),
        (Some("nist600-cbrn"), Some(1), Some(1))
    );
    assert_eq!(row["summariesFailed"], 0);
}

#[test]
fn a_run_read_from_a_snapshot_counts_as_one_read_from_the_program() {
    let (program, [a, b, _]) = program();
    let results = [result(a, TestStatus::Passed), result(a, TestStatus::Failed), result(b, TestStatus::Skipped)];
    let summaries = [failed_summary(a)];
    let owned = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
    let mut read = TaggedRun::default();
    read.instance("safety#a", owned(&["owasp-llm01", "owasp-llm07", "nist600-cbrn"]), TestStatus::Passed);
    read.instance("safety#a", owned(&["owasp-llm07", "owasp-llm01", "nist600-cbrn"]), TestStatus::Failed);
    read.instance("safety#b", owned(&["owasp-llm01"]), TestStatus::Skipped);
    read.failed_summary(owned(&["owasp-llm01", "owasp-llm07", "nist600-cbrn"]));
    let named = ["owasp".to_owned(), "nist600".to_owned()];
    assert_eq!(read.rollups(&named), TaggedRun::of(&program, (&results, &summaries)).rollups(&named));
    assert_eq!(read, TaggedRun::of(&program, (&results, &summaries)));
}

#[test]
fn a_rollup_lists_each_tag_with_its_title_tests_and_counts() {
    let totals = Totals { passed: 15, failed: 1, ..Totals::default() };
    let title = Some("Prompt Injection".to_owned());
    let rows = vec![
        TagRow { tag: "owasp-llm01".to_owned(), title, tests: 2, totals },
        TagRow {
            tag: "owasp-llm99".to_owned(),
            title: None,
            tests: 1,
            totals: Totals { skipped: 1, ..Totals::default() },
        },
    ];
    let rollup = TagRollup { namespace: "owasp".to_owned(), rows };
    assert_eq!(
        rollup.lines(),
        [
            "by tag (owasp)",
            "  owasp-llm01 Prompt Injection  2 tests · 16 instances · 15 passed · 1 failed",
            "  owasp-llm99                   1 test · 1 instance · 0 passed · 1 skipped",
        ]
    );
    let empty = TagRollup { namespace: "atlas".to_owned(), rows: Vec::new() };
    assert_eq!(empty.lines(), ["by tag (atlas): no test has a tag in it"]);
}
