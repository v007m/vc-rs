use std::sync::Arc;

use vc_engine::{CheckReport, CheckRequest, EngineBuilder};
use vc_testkit::{FakeVcs, MemoryCompileCache, MemoryEnvironment};

use super::{Lesson, base_files, find, lessons};
use crate::guide_files::write_files;

#[test]
fn the_lessons_parse_in_order_each_step_with_a_file_and_a_check() {
    let lessons = lessons().unwrap();
    let ids: Vec<(usize, &str)> = lessons.iter().map(|lesson| (lesson.number(), lesson.id())).collect();
    let expected = [
        "first-test",
        "matchers",
        "chaining",
        "vars",
        "data-driven",
        "lifecycle",
        "auth",
        "contract",
        "break-fix",
        "load",
    ];
    assert_eq!(ids, expected.iter().enumerate().map(|(at, id)| (at + 1, *id)).collect::<Vec<_>>());
    for lesson in &lessons {
        assert!(!lesson.title().is_empty() && !lesson.text().is_empty(), "{}", lesson.id());
        assert!(lesson.step_count() >= 3, "{} teaches in a few steps", lesson.id());
        for step in lesson.steps() {
            assert!(!step.checks.is_empty() && !step.file.is_empty(), "{}: {}", lesson.id(), step.text);
        }
    }
}

#[test]
fn a_lesson_is_found_by_number_or_id() {
    let lessons = lessons().unwrap();
    let found = |name| find(&lessons, name).map(|lesson| lesson.number());
    assert_eq!([found("2"), found("02"), found("matchers"), found("chaining")], [Some(2), Some(2), Some(2), Some(3)]);
    assert_eq!([found("10"), found("load")], [Some(10), Some(10)]);
    assert_eq!([found("11"), found("0"), found("nope")], [None, None, None]);
}

#[test]
fn a_broken_lesson_says_which_step_and_why() {
    let parsed = |source: &str| Lesson::parse(source, 1).unwrap_err();
    assert_eq!(parsed("id: a\ntitle: A\ntext: x\n"), "it has no `steps` list");
    let step = |rest: &str| parsed(&format!("id: a\ntitle: A\ntext: x\nsteps:\n  - text: t\n    file: f\n{rest}"));
    assert_eq!(step(""), "step 1: `check` names no check");
    assert!(step("    check: {passes: true}\n").starts_with("step 1: `passes` is not a check"));
    assert_eq!(step("    line: two\n    check: {ran: check}\n"), "step 1: `line` is not a number");
    let climbing = step("    files: {../x.yaml: a}\n    check: {ran: check}\n");
    assert_eq!(climbing, "step 1: `../x.yaml` is not a path inside the project");
}

/// The codes `vc check` reports for the project at `root`.
fn codes(root: &std::path::Path) -> Vec<String> {
    let engine = EngineBuilder::new(root.to_path_buf())
        .vcs(Arc::new(FakeVcs::default()))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .build()
        .unwrap();
    let report: CheckReport = engine.check(&CheckRequest::default()).unwrap();
    report.diagnostics.iter().map(|found| found.code.to_string()).collect()
}

/// Each lesson is walked as the guide walks it: the base project, then each step's files and
/// then its answer, written over what the steps before it left.
#[test]
fn every_step_begins_as_the_last_one_left_it_and_its_answer_checks_as_the_step_says() {
    for lesson in lessons().unwrap() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let kept = tempfile::tempdir().unwrap();
        let backup = kept.path().to_path_buf();
        write_files(&root, &base_files().unwrap(), None).unwrap();
        let mut left: Vec<String> = Vec::new();
        for (at, step) in lesson.steps().iter().enumerate() {
            let place = format!("{} step {}", lesson.id(), at + 1);
            write_files(&root, &step.files, Some(backup.as_path())).unwrap();
            let begun = codes(&root);
            assert!(begun.iter().all(|code| left.contains(code)), "{place} begins clean: {begun:?}");
            write_files(&root, &step.answer, Some(backup.as_path())).unwrap();
            left = step.checks.iter().find_map(|check| check.wants_code()).map(str::to_owned).into_iter().collect();
            assert_eq!(codes(&root), left, "{place}'s answer checks as the step wants");
        }
    }
}
