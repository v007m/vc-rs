use std::fmt::Write as _;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::labels::InstanceLabels;
use crate::{
    ActionId, ActionKind, CheckKind, CheckResult, FileId, InstanceId, OwnerKey, Path, Plan, Program, Segment,
    SourceSpan, Sym, TestId, TestResult,
};

/// Text shown for an ID the program does not know.
const UNKNOWN: &str = "?";

/// Where something is in the project's sources.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Location {
    /// The file's project path.
    pub path: String,
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1.
    pub column: u32,
}

/// An instance of the plan: the test it runs, its example row and its repeat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Planned {
    /// The instance.
    pub instance: InstanceId,
    /// The test it runs.
    pub test: TestId,
    /// Its example row, from 0, when the test has examples.
    pub example_row: Option<u32>,
    /// Its repeat, from 0.
    pub repeat_index: u32,
    /// Its `matrix` cell, from 0, when the test has a matrix (D1315).
    pub cell: Option<u32>,
}

/// Turns the IDs in events into the text reports show, from the program and the plan.
///
/// IDs the program does not know are shown as `?` (or by their index), never an error.
#[derive(Clone, Debug)]
pub struct Names {
    program: Arc<Program>,
    /// The plan's instances in plan order.
    planned: Vec<Planned>,
    /// How each instance is labelled after its test's ID.
    labels: InstanceLabels,
}

impl Names {
    /// Names for a run of `plan` over `program`.
    #[must_use]
    pub fn new(program: Arc<Program>, plan: &Plan) -> Self {
        let planned: Vec<Planned> = plan
            .files
            .iter()
            .flat_map(|file| &file.instances)
            .map(|i| Planned {
                instance: i.id,
                test: i.test,
                example_row: i.example_row,
                repeat_index: i.repeat_index,
                cell: i.cell,
            })
            .collect();
        Self { program, planned, labels: InstanceLabels::new(plan) }
    }

    /// The plan's instances, in plan order.
    #[must_use]
    pub fn planned(&self) -> &[Planned] {
        &self.planned
    }

    /// The program the names come from.
    #[must_use]
    pub fn program(&self) -> &Program {
        &self.program
    }

    /// The text behind `sym`.
    #[must_use]
    pub fn text(&self, sym: Sym) -> &str {
        self.program.str(sym).unwrap_or(UNKNOWN)
    }

    /// A test's full ID: `users.crud#getsUser`.
    #[must_use]
    pub fn test(&self, test: TestId) -> &str {
        self.text(test.sym())
    }

    /// The file a test is in: from the program, else the full ID before its `#`.
    #[must_use]
    pub fn file_of(&self, test: TestId) -> String {
        if let Some(file) = self.program.tests.get(&test).map(|t| t.file) {
            return self.text(file.sym()).to_owned();
        }
        let id = self.test(test);
        id.split_once('#').map_or(id, |(file, _)| file).to_owned()
    }

    /// A file ID as text.
    #[must_use]
    pub fn file(&self, file: FileId) -> &str {
        self.text(file.sym())
    }

    /// A test's `name`, when it gives one.
    #[must_use]
    pub fn test_name(&self, test: TestId) -> Option<&str> {
        self.program.tests.get(&test).and_then(|found| found.name.as_deref())
    }

    /// The `name` of a test's file, when it gives one.
    #[must_use]
    pub fn file_name_of(&self, test: TestId) -> Option<&str> {
        let file = self.program.tests.get(&test)?.file;
        self.program.test_files.get(&file).and_then(|found| found.name.as_deref())
    }

    /// The `name` of profile `id`, when it gives one.
    #[must_use]
    pub fn profile_name(&self, id: &str) -> Option<&str> {
        let found = self.program.profiles.values().find(|profile| self.text(profile.id.sym()) == id);
        found.and_then(|profile| profile.name.as_deref())
    }

    /// The instance as people know it: `users.crud#rejectsBadEmail [row 2, repeat 1]`, numbered
    /// from 1, or `users.crud#rejectsBadEmail › missing @ [repeat 1]` for a row with a `name`;
    /// a row whose `name` another row of the test gives too keeps its number as well
    /// (`› Bob [row 2]`), so no two instances share a label. The repeat shows on every instance
    /// of a test the plan repeats, and on none of one it does not.
    #[must_use]
    pub fn instance(&self, result: &TestResult) -> String {
        self.label(result.test, result.instance)
    }

    /// The instance's label followed by its test's `name`, as the console and the HTML report
    /// show it: `users.crud#listsUsers — Lists every user`; the bare label when it has none.
    #[must_use]
    pub fn titled(&self, result: &TestResult) -> String {
        let label = self.instance(result);
        match self.test_name(result.test) {
            Some(name) => format!("{label} — {name}"),
            None => label,
        }
    }

    /// The label of [`Names::instance`] for `test` run as `instance`.
    #[must_use]
    pub fn label(&self, test: TestId, instance: Option<InstanceId>) -> String {
        format!("{}{}", self.test(test), self.labels.suffix(test, instance))
    }

    /// The example row and repeat index of a result's instance; `(None, 0)` without one.
    #[must_use]
    pub fn slot(&self, result: &TestResult) -> (Option<u32>, u32) {
        result.instance.and_then(|id| self.labels.slot(id)).unwrap_or((None, 0))
    }

    /// The `matrix` cell of a result's instance, from 0; `None` without a matrix or an instance.
    #[must_use]
    pub fn cell(&self, result: &TestResult) -> Option<u32> {
        let instance = result.instance?;
        let at = usize::try_from(instance.index()).ok();
        let planned = at.and_then(|at| self.planned.get(at)).filter(|planned| planned.instance == instance);
        planned.or_else(|| self.planned.iter().find(|planned| planned.instance == instance))?.cell
    }

    /// The api a `call` action calls.
    #[must_use]
    pub fn api_of(&self, action: ActionId) -> Option<String> {
        let found = usize::try_from(action.index()).ok().and_then(|at| self.program.actions.get(at))?;
        if let ActionKind::Call(api) = &found.kind { Some(self.text(api.sym()).to_owned()) } else { None }
    }

    /// An action as people know it: its `id`, else what it runs (`call users#create`).
    #[must_use]
    pub fn action(&self, action: ActionId) -> String {
        let found = usize::try_from(action.index()).ok().and_then(|at| self.program.actions.get(at));
        let Some(found) = found else { return format!("action {}", action.index()) };
        if let Some(id) = found.id {
            return self.text(id).to_owned();
        }
        match &found.kind {
            ActionKind::Call(api) => format!("call {}", self.text(api.sym())),
            ActionKind::Test(test) => format!("test {}", self.test(*test)),
            ActionKind::Script(hook) => format!("script {}#{}", hook.file, hook.export),
            ActionKind::Command(_) => "command".to_owned(),
            ActionKind::Inline(_) => "request".to_owned(),
        }
    }

    /// The frame an action ran in: `run`, `file users.crud`, `instance 4` (counted from 1).
    #[must_use]
    pub fn owner(&self, owner: OwnerKey) -> String {
        match owner {
            OwnerKey::Run => "run".to_owned(),
            OwnerKey::File(file) => format!("file {}", self.file(file)),
            OwnerKey::Instance(instance) => format!("instance {}", instance.index().saturating_add(1)),
        }
    }

    /// Where `span` points, when its file is in the program.
    #[must_use]
    pub fn location(&self, span: SourceSpan) -> Option<Location> {
        let file = self.program.files.get(span.file)?;
        Some(Location { path: file.path.as_str().to_owned(), line: span.start.line, column: span.start.column })
    }

    /// Where a test is written, when the program has it.
    #[must_use]
    pub fn test_location(&self, test: TestId) -> Option<Location> {
        self.program.tests.get(&test).and_then(|t| self.location(t.span))
    }

    /// The test's tags, the file's first.
    #[must_use]
    pub fn tags(&self, test: TestId) -> Vec<String> {
        let Some(found) = self.program.tests.get(&test) else { return Vec::new() };
        let file = self.program.test_files.get(&found.file).map(|f| f.tags.as_slice()).unwrap_or_default();
        let mut tags: Vec<String> = Vec::new();
        for tag in file.iter().chain(&found.tags) {
            if !tags.contains(&tag.0) {
                tags.push(tag.0.clone());
            }
        }
        tags
    }
}

/// The `expect` key a check was written under: `status`, `body.match.items[*].price`.
#[must_use]
pub fn check_label(check: &CheckResult) -> String {
    check_label_of(check.kind, check.target.as_ref())
}

/// The label of a check of `kind` that targets `target`, as [`check_label`] gives a result's:
/// the one form every surface prints (D966, D977).
#[must_use]
pub fn check_label_of(kind: CheckKind, target: Option<&Path>) -> String {
    match parts_of(kind, target) {
        (key, Some(target)) if target.starts_with('[') => format!("{key}{target}"),
        (key, Some(target)) => format!("{key}.{target}"),
        (key, None) => key.to_owned(),
    }
}

/// What a failed check says, the same on every surface (D945): `expected 201, got 200`.
///
/// One status reads bare and a list in brackets, `expected [201,204], got 200` (D1631). A
/// timing reads `expected {"$lt":"1ms"}, got 3.87ms`, a score adds its scorer's reason as
/// `expected {"$gte":1}, got 0 (<reason>)` (D1227), and a check that hit an error says that.
#[must_use]
pub fn check_detail(check: &CheckResult) -> String {
    if let Some(error) = &check.error {
        return error.clone();
    }
    let got = check.actual.as_ref().map_or_else(
        || "nothing".to_owned(),
        |actual| check.kind.readout(actual).unwrap_or_else(|| actual.to_string()),
    );
    let expected = check.kind.expected_readout(&check.expected).unwrap_or_else(|| check.expected.to_string());
    let detail = format!("expected {expected}, got {got}");
    match check.score.as_ref().filter(|score| !score.reason.is_empty()) {
        Some(score) => format!("{detail} ({})", score.reason),
        None => detail,
    }
}

/// The `expect` key of a check and the path it targets, when the key takes one:
/// `("body.match", Some("errors[0].field"))`.
#[must_use]
pub fn check_parts(check: &CheckResult) -> (&'static str, Option<String>) {
    parts_of(check.kind, check.target.as_ref())
}

fn parts_of(kind: CheckKind, target: Option<&Path>) -> (&'static str, Option<String>) {
    let target = target.map(|path| path_text(&path.segments)).unwrap_or_default();
    let with_target = matches!(
        kind,
        CheckKind::Header
            | CheckKind::Trailer
            | CheckKind::Match
            | CheckKind::Error
            | CheckKind::Ai
            | CheckKind::Rate
            | CheckKind::Timing
            | CheckKind::Cel
            | CheckKind::Score
    );
    (kind.key(), (with_target && !target.is_empty()).then_some(target))
}

/// A path as written: `items[*].price`.
fn path_text(segments: &[Segment]) -> String {
    let mut out = String::new();
    for segment in segments {
        match segment {
            Segment::Key(key) if out.is_empty() => out.push_str(key),
            Segment::Key(key) => {
                out.push('.');
                out.push_str(key);
            }
            Segment::Index(index) => {
                let _ = write!(out, "[{index}]");
            }
            Segment::All => out.push_str("[*]"),
        }
    }
    out
}
