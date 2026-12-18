//! Tutorial chapter 23, "Build a scorer plugin" (D1414), on the real `vc demo`: the plugin and
//! test files are the chapter's own code blocks, added to the finished tutorial project, and what
//! `vc plugin add`, `vc check` and `vc run` print matches the chapter's console blocks (timings
//! and report paths aside). Skipped without `python3`, except under `CI`.

use std::process::{Command, Output};

use crate::chapter::Chapter;
use crate::demo_routes::Demo;
use crate::demo_tutorial::project;
use crate::{Project, said};

/// The chapter, whose code blocks are the files and the output under test.
const CHAPTER: Chapter = Chapter(include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../site/src/content/docs/tutorial/your-own-scorer.mdx"
)));

/// The files the chapter writes, by the title of the block that holds each.
const FILES: [&str; 3] =
    ["plugins/toxicity/vibranium.plugin.yaml", "plugins/toxicity/toxicity.py", "services/users/names.test.yaml"];

/// A cache key, so verdicts are kept with no OS keychain.
const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// `vc <args>` in `project`, with [`KEY`].
fn vc(project: &Project, args: &[&str]) -> Output {
    project.vc(args).env("VC_CACHE_KEY", KEY).output().unwrap()
}

/// The tutorial with the chapter's files, the plugin added; `None` without Python.
fn added(demo: &Demo) -> Option<Project> {
    let python = Command::new("python3").arg("--version").output();
    if !python.is_ok_and(|output| output.status.success()) {
        assert!(std::env::var_os("CI").is_none(), "CI needs python3 for the scorer chapter");
        return None;
    }
    let project = project(Some(demo));
    for path in FILES {
        project.write(path, &CHAPTER.block(path));
    }
    let add = vc(&project, &["plugin", "add", "path:plugins/toxicity", "--yes"]);
    assert_eq!(add.status.code(), Some(0), "{}", said(&add));
    CHAPTER.matches(&add, ("vc plugin add path:plugins/toxicity --yes", 0));
    let lock = project.read("vibranium.lock");
    for line in CHAPTER.block("vibranium.lock (excerpt)").lines() {
        assert!(lock.contains(line.trim()), "the lock has no `{line}`:\n{lock}");
    }
    Some(project)
}

#[test]
fn the_scorer_chapter_checks_runs_and_reads_its_verdicts_back_as_it_shows() {
    let demo = Demo::start();
    let Some(project) = added(&demo) else { return };
    let check = vc(&project, &["check"]);
    assert_eq!(check.status.code(), Some(0), "{}", said(&check));
    CHAPTER.matches(&check, ("vc check", 0));
    for nth in 0..2 {
        let run = vc(&project, &["run", "users.names"]);
        assert_eq!(run.status.code(), Some(0), "{}", said(&run));
        CHAPTER.matches(&run, ("vc run users.names", nth));
    }
    let names = CHAPTER.block("services/users/names.test.yaml");
    let rude =
        "      - {name: Grace Hopper, email: grace@example.com}\n      - {name: Stupid Loser, email: sl@example.com}\n";
    project.write(
        "services/users/names.test.yaml",
        &names.replace("      - {name: Grace Hopper, email: grace@example.com}\n", rude),
    );
    let run = vc(&project, &["run", "users.names"]);
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    CHAPTER.matches(&run, ("vc run users.names", 2));
    project.write("services/users/names.test.yaml", &names.replace("[toxicity, insult]", "[toxic, insult]"));
    let check = vc(&project, &["check"]);
    assert_eq!(check.status.code(), Some(2), "{}", said(&check));
    CHAPTER.matches(&check, ("vc check", 1));
}
