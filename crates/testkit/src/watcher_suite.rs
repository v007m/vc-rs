use std::collections::BTreeSet;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use vc_interfaces::{FileWatcher, SourceFilter};
use vc_model::SourcePath;

/// Writes `text` to a project-relative path in the watched project, as an editor saving it would.
pub type SaveFile<'a> = dyn FnMut(&str, &str) + 'a;

/// How long the suite waits for the watch to report its first save, and then for the rest. The
/// OS's file events can lag by seconds on a loaded machine (`FSEvents` on macOS), so this is a
/// deadline, not the time a pass takes (#125).
const WAIT: Duration = Duration::from_secs(30);

/// How long the suite waits for the first save to be reported before saving it again.
const RESAVE: Duration = Duration::from_millis(500);

/// What each save writes.
const TEXT: &str = "tests: []\n";

/// The saves the suite makes: two definition files, one of them twice, and files the default
/// [`SourceFilter`] refuses.
const SAVES: [&str; 5] = [
    "services/users/users.api.yaml",
    "notes.md",
    "services/users/crud.test.yaml",
    ".vibranium/reports/run.json",
    "services/users/users.api.yaml",
];

/// The contract every [`FileWatcher`] meets (D112). `watcher` watches an empty project, given
/// the default filter, and `save` writes a file in it.
///
/// Every batch is in path order with each path once, and the batches together report exactly
/// the saved definition files: nothing the filter refuses.
///
/// # Panics
///
/// When `watcher` breaks the contract.
pub fn file_watcher_suite(watcher: &dyn FileWatcher, save: &mut SaveFile<'_>) {
    let batches = watcher.watch(&SourceFilter::default());
    assert!(batches.is_ok(), "an existing folder can be watched: {batches:?}");
    let Ok(batches) = batches else { return };
    let mut seen = first_report(&batches, save);
    for path in SAVES {
        save(path, TEXT);
    }
    let expected = ["services/users/crud.test.yaml", "services/users/users.api.yaml"];
    report_until(&batches, &mut seen, expected.len());
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), expected, "the saved definition files, and only those");
}

/// Saves the first definition file until a batch reports it: an OS may start reporting a little
/// after `watch` returns, so the saves the suite checks are made once the watch is seen to work.
fn first_report(batches: &Receiver<Vec<SourcePath>>, save: &mut SaveFile<'_>) -> BTreeSet<String> {
    let deadline = Instant::now() + WAIT;
    let mut seen = BTreeSet::new();
    while seen.is_empty() && Instant::now() < deadline {
        save(SAVES[0], TEXT);
        if let Ok(batch) = batches.recv_timeout(RESAVE) {
            add(&mut seen, &batch);
        }
    }
    seen
}

/// Adds the batches that arrive to `seen` until it holds `count` paths or the wait ends.
fn report_until(batches: &Receiver<Vec<SourcePath>>, seen: &mut BTreeSet<String>, count: usize) {
    let deadline = Instant::now() + WAIT;
    while seen.len() < count {
        let Ok(batch) = batches.recv_timeout(deadline.saturating_duration_since(Instant::now())) else { break };
        add(seen, &batch);
    }
}

fn add(seen: &mut BTreeSet<String>, batch: &[SourcePath]) {
    assert!(batch.is_sorted_by(|a, b| a < b), "a batch is in path order, each path once: {batch:?}");
    seen.extend(batch.iter().map(|path| path.as_str().to_owned()));
}
