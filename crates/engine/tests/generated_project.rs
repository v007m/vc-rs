//! A generated project uses most of the syntax reference and is clean, so `vc check` reports
//! nothing on it; the compile benches rely on that.

use std::path::PathBuf;
use std::sync::Arc;

use vc_engine::{CheckRequest, EngineBuilder};
use vc_testkit::MemoryCompileCache;

#[test]
fn a_generated_project_checks_without_diagnostics() {
    let project = vc_testkit::generate_project(11, 60);
    let engine = EngineBuilder::new(PathBuf::from("/generated"))
        .sources(Arc::new(project.sources()))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .build()
        .unwrap();
    let report = engine.check(&CheckRequest::default()).unwrap();
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    assert_eq!(report.checked, 60);
}

type Failure = Box<dyn std::error::Error>;
type Outcome = Result<(), Failure>;
type Initialised = (tempfile::TempDir, vc_engine::Changes);

/// `vc init`'s files, written into an empty folder.
fn initialised(sample: bool) -> Result<Initialised, Failure> {
    let dir = tempfile::tempdir()?;
    let engine = EngineBuilder::new(dir.path().to_path_buf()).build()?;
    let changes = engine.init(sample)?;
    for file in &changes.files {
        let path = dir.path().join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, &file.after)?;
    }
    Ok((dir, changes))
}

#[test]
fn a_fresh_init_project_checks_clean_and_links_to_no_design_doc() -> Outcome {
    for sample in [true, false] {
        let (dir, changes) = initialised(sample)?;
        for file in &changes.files {
            assert!(!file.after.contains("github.com"), "{} links to GitHub", file.path);
            assert!(!file.after.contains("docs/design"), "{} links to a design doc", file.path);
        }
        let engine = EngineBuilder::new(dir.path().to_path_buf()).build()?;
        let report = engine.check(&CheckRequest::default())?;
        assert!(report.diagnostics.is_empty(), "sample={sample}: {:?}", report.diagnostics);
    }
    Ok(())
}

#[test]
fn the_init_sample_explains_the_dollar_matcher_rule() -> Outcome {
    let (_dir, changes) = initialised(true)?;
    let tests = changes.files.iter().find(|file| file.path.ends_with("basics.test.yaml"));
    let text = tests.map(|file| file.after.as_str()).unwrap_or_default();
    assert!(text.contains("a key that starts with $ is a matcher; a plain value means \"equals\""), "{text}");
    Ok(())
}
