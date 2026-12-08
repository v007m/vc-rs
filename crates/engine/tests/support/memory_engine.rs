//! An engine over files held in memory, checked on a fixed day, for the `--fix` tests.

use std::path::PathBuf;
use std::sync::Arc;

use vc_engine::{Engine, EngineBuilder};
use vc_model::Date;
use vc_testkit::{FixedClock, MemoryCompileCache, MemorySources};

/// What a helper gives: a value, or why the project could not be built.
pub type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// An engine over `files` (path, text) at `/project`, whose clock reads `today`.
pub fn memory_engine(files: &[(&str, &str)], today: &str) -> Outcome<Engine> {
    let owned: Vec<(&str, &[u8])> = files.iter().map(|(path, text)| (*path, text.as_bytes())).collect();
    let today = Date::parse(today).ok_or("not a date")?;
    Ok(EngineBuilder::new(PathBuf::from("/project"))
        .sources(Arc::new(MemorySources::new(&owned)))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .clock(Arc::new(FixedClock(today)))
        .build()?)
}
