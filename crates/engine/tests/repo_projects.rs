//! No project the repository holds (the examples, mockup seeds, fixtures, the init template and
//! the compiler's golden cases) is written in an old spelling: V1019 is an error (D844), so the
//! first spelling that goes out of date fails here. The Markdown pages are checked by
//! `docs_examples`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vc_diagnostics::Code;
use vc_engine::{CheckRequest, EngineBuilder};
use vc_testkit::MemoryCompileCache;

type Outcome<T> = Result<T, Box<dyn Error>>;

/// Folders no project of ours is in, and the golden cases that write an old spelling on purpose,
/// to see what V1019 says of it.
const SKIPPED: [&str; 9] = [
    "node_modules",
    "target",
    ".git",
    "to_be_deleted",
    ".claude",
    ".vibranium",
    "dist",
    "v1019_bare_matcher_help_has_no_decision_number",
    "v2302_says_what_to_write",
];

/// The repository root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every folder under `dir` that holds a `vibranium.config.yaml`: a project root.
fn projects(dir: &Path, found: &mut Vec<PathBuf>) -> Outcome<()> {
    if dir.join("vibranium.config.yaml").is_file() {
        found.push(dir.to_owned());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if path.is_dir() && !SKIPPED.contains(&name) {
            projects(&path, found)?;
        }
    }
    Ok(())
}

/// The files of the project at `dir` as (path below it, bytes).
fn files(dir: &Path, below: &Path, found: &mut Vec<(String, Vec<u8>)>) -> Outcome<()> {
    for entry in fs::read_dir(below)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if path.is_dir() && !SKIPPED.contains(&name) {
            files(dir, &path, found)?;
        } else if path.is_file() {
            let relative = path.strip_prefix(dir)?.to_string_lossy().replace('\\', "/");
            found.push((relative, fs::read(&path)?));
        }
    }
    Ok(())
}

/// The V1019s `vc check` reports on the project at `dir`, as `path:line message`.
fn old_spellings(dir: &Path) -> Outcome<Vec<String>> {
    let mut read = Vec::new();
    files(dir, dir, &mut read)?;
    let owned: Vec<(&str, &[u8])> = read.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())).collect();
    let engine = EngineBuilder::new(PathBuf::from("/project"))
        .sources(Arc::new(vc_testkit::MemorySources::new(&owned)))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .build()?;
    let report = engine.check(&CheckRequest::default())?;
    let old = report.diagnostics.iter().filter(|found| found.code == Code::V1019);
    Ok(old.map(|found| format!("{}: {}", dir.display(), found.message)).collect())
}

#[test]
fn no_project_in_the_repository_is_written_in_an_old_spelling() -> Outcome<()> {
    let mut found = Vec::new();
    projects(&root(), &mut found)?;
    assert!(found.len() > 100, "the walk finds the golden cases and the examples: {}", found.len());
    let mut old = Vec::new();
    for dir in &found {
        old.extend(old_spellings(dir)?);
    }
    assert!(old.is_empty(), "old spellings (run `vc check --fix` there):\n{}", old.join("\n"));
    Ok(())
}
