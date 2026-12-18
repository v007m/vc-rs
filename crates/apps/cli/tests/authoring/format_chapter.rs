//! Tutorial chapter 24, "Read a model api vc does not know" (D1439): the plugin, api and test
//! files are the chapter's own code blocks, added to the finished tutorial project and pointed at
//! the mock model, and what `vc check`, `vc plugin add` and `vc run` print, through every break,
//! matches the chapter's console blocks (timings and report paths aside). Skipped without
//! `python3`, except under `CI`.

use std::fs;
use std::process::{Command, Output};

use vc_mock_server::MockServer;

use crate::chapter::Chapter;
use crate::demo_tutorial::project;
use crate::{Project, said};

/// The chapter, whose code blocks are the files and the output under test.
const CHAPTER: Chapter = Chapter(include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../site/src/content/docs/tutorial/your-own-format.mdx"
)));

/// The files the chapter writes, by the title of the block that holds each.
const FILES: [&str; 4] = [
    "plugins/gemini-array/vibranium.plugin.yaml",
    "plugins/gemini-array/gemini_array.py",
    "services/gemini/gemini.api.yaml",
    "services/gemini/answers.test.yaml",
];

const PROGRAM: &str = "plugins/gemini-array/gemini_array.py";
const API: &str = "services/gemini/gemini.api.yaml";
const TEST: &str = "services/gemini/answers.test.yaml";

/// Where the chapter's api calls the mock model.
const MOCK_URL: &str = "http://localhost:18080";

/// `vc <args>` in `project`, its exit code `code`, its output matching the chapter's `nth` block.
fn shows(project: &Project, args: &[&str], (code, nth): (i32, usize)) {
    let output: Output = project.vc(args).output().unwrap();
    assert_eq!(output.status.code(), Some(code), "{}", said(&output));
    CHAPTER.matches(&output, (&format!("vc {}", args.join(" ")), nth));
}

/// `path` in `project` with `from` replaced by `to`, the edit asserted.
fn edited(project: &Project, path: &str, (from, to): (&str, &str)) -> String {
    let text = fs::read_to_string(project.path().join(path)).unwrap();
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "`{from}` is in {path}");
    project.write(path, &changed);
    text
}

/// The tutorial with the chapter's files, its api calling `mock`; `None` without Python.
fn written(mock: &str) -> Option<Project> {
    let python = Command::new("python3").arg("--version").output();
    if !python.is_ok_and(|output| output.status.success()) {
        assert!(std::env::var_os("CI").is_none(), "CI needs python3 for the format chapter");
        return None;
    }
    let project = project(None);
    for path in FILES {
        project.write(path, &CHAPTER.block(path).replace(MOCK_URL, mock));
    }
    Some(project)
}

/// Build it: the format unknown, then added, checked and read.
fn builds(project: &Project) {
    shows(project, &["check"], (2, 0));
    shows(project, &["plugin", "add", "path:plugins/gemini-array", "--yes"], (0, 0));
    let lock = project.read("vibranium.lock");
    for line in CHAPTER.block("vibranium.lock (excerpt)").lines() {
        assert!(lock.contains(line.trim()), "the lock has no `{line}`:\n{lock}");
    }
    shows(project, &["check"], (0, 1));
    shows(project, &["run", "gemini.answers"], (0, 0));
}

/// Break it: a body it cannot read, an answer that is not one, a secret, a plugin left out.
fn breaks(project: &Project) {
    let path = "    path: /v1beta/models/gemini-2.5-flash:streamGenerateContent\n";
    let api = edited(project, API, (path, &format!("{path}    query: {{break: shape}}\n")));
    shows(project, &["run", "gemini.answers"], (1, 1));
    project.write(API, &api);
    let joined = "\"text\": \"\".join(part.get(\"text\", \"\") for part in said),";
    let program = edited(project, PROGRAM, (joined, "\"text\": len(said),"));
    shows(project, &["plugin", "add", "path:plugins/gemini-array", "--yes"], (0, 1));
    shows(project, &["run", "gemini.answers"], (1, 2));
    project.write(PROGRAM, &program);
    shows(project, &["plugin", "add", "path:plugins/gemini-array", "--yes"], (0, 1));
    let test = edited(project, TEST, ("{question: where is my order}", "{question: \"${secret.DEMO_CLIENT_SECRET}\"}"));
    shows(project, &["run", "gemini.answers"], (1, 3));
    project.write(TEST, &test);
    let config = project.read("vibranium.config.yaml");
    let (Some(start), Some(end)) = (config.find("plugins:\n"), config.find("source: path:plugins/gemini-array\n"))
    else {
        panic!("the config lists no geminiArray:\n{config}")
    };
    let entry = &config[start..end + "source: path:plugins/gemini-array\n".len()];
    edited(project, "vibranium.config.yaml", (entry, ""));
    shows(project, &["check"], (0, 2));
    shows(project, &["run", "gemini.answers"], (1, 4));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_format_chapter_builds_and_breaks_as_it_shows() {
    let server = MockServer::start().await.unwrap();
    let Some(project) = written(&server.base_url()) else { return };
    builds(&project);
    breaks(&project);
}
