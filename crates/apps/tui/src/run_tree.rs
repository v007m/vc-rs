//! The Run tab's live tree (D1564, D1584): from the run's start every planned instance is listed
//! under its file, `·` while it waits and `▸` once it runs, and takes its place among the
//! finished as it ends. Within a file the rows go in the order the tests are written, then in
//! plan order, so a finished run's tree is the same however its instances were scheduled.

use vc_engine::{InstanceId, Location, Names};

use crate::run_model::Finished;
use crate::theme::clean;

/// Where a row goes in its file: its test's line, then its plan position (`usize::MAX` for a
/// test skipped before the run, which has no instance).
pub type Order = (u32, usize);

/// A planned instance that has not finished.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// The instance.
    pub instance: InstanceId,
    /// Its test's full ID: `users.crud#createsUser`.
    pub test: String,
    /// Its test's tags, for the filter line.
    pub tags: Vec<String>,
    /// The instance within its file: `createsUser [repeat 2]`.
    pub label: String,
    /// Its place in the file.
    pub order: Order,
    /// Whether one of its actions has started.
    pub running: bool,
}

/// The tests of one file: those finished and those still waiting, each in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileGroup {
    /// The file ID: `users.crud`.
    pub file: String,
    /// Its finished instances.
    pub tests: Vec<Finished>,
    /// Its planned instances that have not finished.
    pub waiting: Vec<Waiting>,
}

/// The files of the run `names` names, in plan order, each instance waiting.
pub fn planned(names: &Names) -> Vec<FileGroup> {
    let mut files: Vec<FileGroup> = Vec::new();
    for (position, planned) in names.planned().iter().enumerate() {
        let order = (line(names.test_location(planned.test)), position);
        let label = clean(&inner(&names.label(planned.test, Some(planned.instance))));
        let (test, tags) = (names.test(planned.test).to_owned(), names.tags(planned.test));
        let waiting = Waiting { instance: planned.instance, test, tags, label, order, running: false };
        if let Some(group) = group(&mut files, names.file_of(planned.test)) {
            group.waiting.push(waiting);
        }
    }
    files
}

/// The line a test is written on, 0 when the program does not know where.
pub fn line(at: Option<Location>) -> u32 {
    at.map_or(0, |at| at.line)
}

/// `createsUser [repeat 2]` of `users.crud#createsUser [repeat 2]`.
pub fn inner(label: &str) -> String {
    label.split_once('#').map_or(label, |(_, inner)| inner).to_owned()
}

/// Marks `instance` running.
pub fn started(files: &mut [FileGroup], instance: InstanceId) {
    let waiting = files.iter_mut().flat_map(|group| group.waiting.iter_mut());
    if let Some(row) = waiting.into_iter().find(|row| row.instance == instance) {
        row.running = true;
    }
}

/// Puts `test`, finished, in its place in `file`, and takes `instance` off the waiting.
pub fn finished(files: &mut Vec<FileGroup>, (file, test): (String, Finished), instance: Option<InstanceId>) {
    let Some(group) = group(files, file) else { return };
    group.waiting.retain(|row| Some(row.instance) != instance);
    let at = group.tests.partition_point(|done| done.order <= test.order);
    group.tests.insert(at, test);
}

/// The group of `file`, added last when the run has none yet.
fn group(files: &mut Vec<FileGroup>, file: String) -> Option<&mut FileGroup> {
    let at = files.iter().position(|group| group.file == file).unwrap_or_else(|| {
        files.push(FileGroup { file, ..FileGroup::default() });
        files.len() - 1
    });
    files.get_mut(at)
}

/// How the finished tests of each file are ordered; `s` cycles through them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Sort {
    /// As written, then in plan order, the waiting among them.
    #[default]
    Plan,
    /// In the order they finished, the waiting after them.
    Finish,
    /// The slowest first, the waiting after them.
    Slowest,
}

impl Sort {
    /// The next order `s` gives.
    pub const fn next(self) -> Self {
        match self {
            Self::Plan => Self::Finish,
            Self::Finish => Self::Slowest,
            Self::Slowest => Self::Plan,
        }
    }

    /// How the tree's title names the order; nothing for plan order.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Plan => "",
            Self::Finish => " · finish order",
            Self::Slowest => " · slowest first",
        }
    }

    /// Puts `tests`, in plan order, in this order.
    pub fn apply(self, tests: &mut [&Finished]) {
        match self {
            Self::Plan => {}
            Self::Finish => tests.sort_by_key(|test| test.key),
            Self::Slowest => tests.sort_by_key(|test| std::cmp::Reverse(test.duration)),
        }
    }
}
