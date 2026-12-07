//! `vc check --fix` applies a certain fix whose only effect is to uncover an error a check
//! before it had hidden (D973), and leaves that error for the next check.

use std::path::PathBuf;
use std::sync::Arc;

use vc_diagnostics::Code;
use vc_engine::{CheckRequest, Engine, EngineBuilder};
use vc_model::Date;
use vc_testkit::{FixedClock, MemoryCompileCache, MemorySources};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

const CONFIG: (&str, &str) = ("vibranium.config.yaml", "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n");

fn engine(files: &[(&str, &str)]) -> Outcome<Engine> {
    let mut owned: Vec<(&str, &[u8])> = vec![(CONFIG.0, CONFIG.1.as_bytes())];
    owned.extend(files.iter().map(|(path, text)| (*path, text.as_bytes())));
    let today = Date::parse("2026-12-07").ok_or("not a date")?;
    Ok(EngineBuilder::new(PathBuf::from("/project"))
        .sources(Arc::new(MemorySources::new(&owned)))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .clock(Arc::new(FixedClock(today)))
        .build()?)
}

/// The text of each of `files` after one `--fix`, the titles not applied and the codes a check of
/// the fixed project still reports.
/// Each file's path and text, the reasons given for fixes left out, and the codes still reported.
type Fixed = (Vec<(String, String)>, Vec<String>, Vec<Code>);

fn fixed(files: &[(&str, &str)]) -> Outcome<Fixed> {
    let report = engine(files)?.fix(&CheckRequest::default())?;
    let after: Vec<(String, String)> = files
        .iter()
        .map(|(path, text)| {
            let change = report.changes.files.iter().find(|file| file.path == *path);
            ((*path).to_owned(), change.map_or_else(|| (*text).to_owned(), |file| file.after.clone()))
        })
        .collect();
    let again: Vec<(&str, &str)> = after.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let left = engine(&again)?.check(&CheckRequest::default())?;
    let skipped = report.not_applied.iter().map(|left| format!("{}: {}", left.title, left.reason)).collect();
    Ok((after, skipped, left.diagnostics.iter().map(|d| d.code).collect()))
}

fn text<'a>(after: &'a [(String, String)], path: &str) -> &'a str {
    after.iter().find(|(file, _)| file == path).map_or("", |(_, text)| text.as_str())
}

const API: &str = "apis:\n  - id: getUser\n    path: /users/1\n    expect: {status: 2XX}\n";

#[test]
fn a_fix_that_uncovers_an_error_in_another_file_applies() -> Outcome<()> {
    let tests = "tests:\n  - id: readsUser\n    call: sample#getOrders\n";
    let files = [("services/sample/sample.api.yaml", API), ("services/sample/d.test.yaml", tests)];
    let (after, skipped, left) = fixed(&files)?;
    assert!(text(&after, "services/sample/sample.api.yaml").contains("2xx"), "{after:?}");
    assert_eq!((skipped, left), (Vec::<String>::new(), vec![Code::V2003]));
    Ok(())
}

#[test]
fn a_fix_that_uncovers_an_error_in_its_item_applies_with_the_others() -> Outcome<()> {
    let api = "apis:\n  - id: get\n    path: /users/1\n";
    let tests = concat!(
        "tags: smoke\ntests:\n  - id: getsUser\n    tag: smoke\n    call: sample#get\n",
        "    expects: {status: 200}\n    var: {a: 1}\n  - id: makesUser\n    step:\n",
        "      - test: sample.old#getsUser\n        saves: {x: body.id}\n",
    );
    let files = [("services/sample/sample.api.yaml", api), ("services/sample/old.test.yaml", tests)];
    let (after, skipped, left) = fixed(&files)?;
    let file = text(&after, "services/sample/old.test.yaml");
    for part in ["tags: [smoke]", "steps:", "expect:", "vars:"] {
        assert!(file.contains(part), "{part}\n{file}");
    }
    assert_eq!((skipped, left), (Vec::<String>::new(), vec![Code::V2302]), "{file}");
    Ok(())
}

#[test]
fn the_wrap_of_abort_on_applies_and_leaves_v2211() -> Outcome<()> {
    let api = "apis:\n  - id: get\n    path: /users/1\n";
    let tests = "tests:\n  - id: getsUser\n    call: sample#get\n";
    let load = concat!(
        "mix:\n  - {test: sample.crud#getsUser, weight: 1}\nstages:\n  - {duration: 1m, users: 5}\n",
        "thresholds: {p95: {$lt: 500ms}}\nabortOn: errorRate\n",
    );
    let files = [
        ("services/sample/sample.api.yaml", api),
        ("services/sample/crud.test.yaml", tests),
        ("services/sample/soak.load.yaml", load),
    ];
    let (after, skipped, left) = fixed(&files)?;
    assert!(text(&after, "services/sample/soak.load.yaml").contains("abortOn: [errorRate]"), "{skipped:?}");
    assert_eq!((skipped, left), (Vec::<String>::new(), vec![Code::V2211]));
    Ok(())
}
