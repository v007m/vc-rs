//! The 1,000-file project the compile benches check, and engines over it with an empty, a full
//! or a nearly full compile cache (D119, D120); and the project with a dataset and a hook, which
//! compiles in two rounds, and with an unrelated file added, each over its own full cache (D1763).

use std::fmt::Display;
use std::path::PathBuf;
use std::sync::Arc;

use vc_engine::{CheckRequest, Engine, EngineBuilder};
use vc_interfaces::{CompileCacheStore, MemorySources};
use vc_testkit::{GeneratedProject, MemoryCompileCache};

/// How many files the project has; the budgets are stated for this size.
const FILES: usize = 1_000;
/// Fixed, so every run checks the same bytes.
const SEED: u64 = 2_026;
/// The hook and the dataset [`Scenario::WarmData`] adds, and the test file that calls the hook.
const DATA: [(&str, &str); 2] =
    [("hooks/check.ts", "export function check() { return true; }\n"), ("datasets/cities.csv", "id,name\n1,Oslo\n")];
/// A file no definition reads, as an editor or a report leaves one.
const UNRELATED: (&str, &str) = ("reports/last-run.html", "<html></html>\n");

/// A project's files: each path and its text.
type Files = Vec<(String, String)>;

/// Which compile a bench measures.
#[derive(Clone, Copy, Debug)]
pub enum Scenario {
    /// No compile cache: every file is compiled.
    Cold,
    /// The cache from a check of the same files: nothing changed.
    Warm,
    /// The cache from a check before the last file was edited.
    Changed,
    /// The project with a dataset and a hook, and the cache from a check of it: nothing changed.
    WarmData,
    /// The cache from a check before an unrelated file was added.
    Unrelated,
}

/// The project, its variants, and the caches a check of the project and of its variant with a
/// dataset and a hook leave.
pub struct Bench {
    project: Files,
    changed: Files,
    data: Files,
    unrelated: Files,
    cache: Option<Vec<u8>>,
    data_cache: Option<Vec<u8>>,
}

impl Bench {
    /// Generates the project and its variants, and checks the project and the one with data
    /// once each to fill their caches.
    pub fn prepare() -> Self {
        let generated = vc_testkit::generate_project(SEED, FILES);
        let (project, changed) = (files(&generated), files(&generated.with_one_file_changed()));
        let data = with_data(&project);
        let unrelated = project.iter().cloned().chain([own(UNRELATED)]).collect();
        let (cache, data_cache) = (filled(&project), filled(&data));
        Self { project, changed, data, unrelated, cache, data_cache }
    }

    /// A fresh engine for `scenario`, its cache store holding what that scenario starts from.
    pub fn engine(&self, scenario: Scenario) -> Engine {
        let (project, cache) = match scenario {
            Scenario::Cold => (&self.project, None),
            Scenario::Warm => (&self.project, self.cache.clone()),
            Scenario::Changed => (&self.changed, self.cache.clone()),
            Scenario::WarmData => (&self.data, self.data_cache.clone()),
            Scenario::Unrelated => (&self.unrelated, self.cache.clone()),
        };
        build(project, Arc::new(MemoryCompileCache::holding(cache)))
    }
}

/// Runs `vc check` on the whole project and returns how many diagnostics it reported.
pub fn check(engine: &Engine) -> usize {
    or_exit(engine.check(&CheckRequest::default())).diagnostics.iter().count()
}

/// The cache a check of `project` leaves.
fn filled(project: &Files) -> Option<Vec<u8>> {
    let store = MemoryCompileCache::new();
    check(&build(project, Arc::new(store.clone())));
    or_exit(store.load())
}

fn files(project: &GeneratedProject) -> Files {
    project.files().iter().map(|file| (file.path.clone(), file.text.clone())).collect()
}

fn own((path, text): (&str, &str)) -> (String, String) {
    (path.to_owned(), text.to_owned())
}

/// `project` with [`DATA`] and a test file of the first service that checks with the hook.
fn with_data(project: &Files) -> Files {
    let service = project.iter().find_map(|(path, _)| path.strip_prefix("services/")?.split_once('/'));
    let service = service.map_or("svc", |(name, _)| name);
    let test = format!(
        "tests:\n  - id: checksWithAHook\n    call: {service}#create\n    expect:\n      custom:\n        - script: ../../hooks/check.ts#check\n"
    );
    let added = DATA.into_iter().map(own).chain([(format!("services/{service}/hooked.test.yaml"), test)]);
    project.iter().cloned().chain(added).collect()
}

fn build(project: &Files, cache: Arc<dyn CompileCacheStore>) -> Engine {
    let sources =
        MemorySources::from_files(project.iter().map(|(path, text)| (path.clone(), text.clone().into_bytes())));
    let builder = EngineBuilder::new(PathBuf::from("/bench")).sources(Arc::new(sources));
    or_exit(builder.compile_cache(cache).build())
}

/// A bench cannot measure anything once its setup failed, so it says why and stops.
fn or_exit<T, E: Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|error| {
        eprintln!("bench setup failed: {error}");
        std::process::exit(1)
    })
}
