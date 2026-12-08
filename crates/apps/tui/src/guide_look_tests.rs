use std::sync::Arc;

use vc_engine::EngineBuilder;
use vc_testkit::{FakeVcs, MemoryCompileCache, MemoryEnvironment};

use super::{latest, look};
use crate::guide_files::write_files;
use crate::guide_lesson::base_files;

#[test]
fn a_look_reads_the_check_and_the_steps_files_and_no_runs_before_any() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    write_files(&root, &base_files().unwrap(), None).unwrap();
    let broken = "tests:\n  - id: listsSeedUsers\n    call: users#listUserz\n";
    std::fs::write(root.join("services/users/crud.test.yaml"), broken).unwrap();
    let engine = EngineBuilder::new(root)
        .vcs(Arc::new(FakeVcs::default()))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .build()
        .unwrap();
    let paths = ["services/users/crud.test.yaml".to_owned(), "services/users/gone.test.yaml".to_owned()];
    let seen = look(&engine, 0, &paths).unwrap();
    assert!(seen.checked && seen.runs.is_empty() && seen.latest.is_none());
    assert_eq!(seen.files.keys().collect::<Vec<_>>(), ["services/users/crud.test.yaml"], "a missing file is left out");
    let error = seen.diagnostics.iter().find(|found| found.error).unwrap();
    assert_eq!((error.path.as_str(), error.line), ("services/users/crud.test.yaml", 3), "{error:?}");
    assert_eq!(latest(&engine).unwrap(), None);
}
