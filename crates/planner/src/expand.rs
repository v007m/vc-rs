//! Instance expansion: each selected test becomes one instance per example row × repeat, or a
//! skipped entry (D126). Files plan in path order (the compiler
//! sorts its sources) and tests keep file order.

use std::collections::{BTreeMap, BTreeSet};

use vc_model::{
    AllowFailure, Examples, FileId, Instance, InstanceId, Needs, Plan, Program, Skip, SkippedTest, Test, TestFile,
    TestId,
};

use crate::select::Pick;
use crate::{PlanError, PlanOptions};

/// An (example row, repeat index) pair.
type Slot = (Option<u32>, u32);

/// Why a test whose examples gave no rows is skipped: it has nothing to run, and a run that
/// passed without it must say so.
pub const NO_ROWS: &str = "examples gave no rows";

/// A notice for each planned test skipped because its examples gave no rows, so a run that
/// passes without it says so.
#[must_use]
pub fn no_rows_notices(program: &Program, plan: &Plan) -> Vec<String> {
    let empty = plan.skipped.iter().filter(|skipped| skipped.reason == NO_ROWS);
    let name = |test: TestId| program.str(test.sym()).unwrap_or_default().to_owned();
    empty.map(|skipped| format!("`{}`: {NO_ROWS}, so it is skipped", name(skipped.test))).collect()
}

/// The instances to run, by file, the selected tests that are skipped, and the planned tests
/// whose failure is allowed (D248).
#[derive(Debug, Default)]
pub struct Expanded {
    pub files: Vec<(FileId, Vec<Instance>)>,
    pub skipped: Vec<SkippedTest>,
    pub allowed: BTreeMap<TestId, AllowFailure>,
    pub repeated: BTreeSet<TestId>,
}

/// Expands the picked tests, numbering instances in plan order.
pub struct Expander<'p> {
    program: &'p Program,
    options: &'p PlanOptions,
    include_skipped: bool,
    next: u32,
}

impl<'p> Expander<'p> {
    pub const fn new(program: &'p Program, options: &'p PlanOptions, include_skipped: bool) -> Self {
        Self { program, options, include_skipped, next: 0 }
    }

    pub fn expand(mut self, picked: &BTreeMap<TestId, Pick>) -> Result<Expanded, PlanError> {
        let mut expanded = Expanded::default();
        for file in self.program.test_files.values() {
            let instances = self.file(file, picked, &mut expanded)?;
            if !instances.is_empty() {
                expanded.files.push((file.id, instances));
            }
        }
        Ok(expanded)
    }

    fn file(
        &mut self,
        file: &TestFile,
        picked: &BTreeMap<TestId, Pick>,
        expanded: &mut Expanded,
    ) -> Result<Vec<Instance>, PlanError> {
        let mut instances = Vec::new();
        let tests = file.tests.iter().filter_map(|id| Some((self.program.tests.get(id)?, picked.get(id)?)));
        for (test, pick) in tests.filter(|(test, _)| test.standalone) {
            if let Some(Skip { reason, until }) = self.not_run(file, test, pick)? {
                expanded.skipped.push(SkippedTest { test: test.id, reason, until });
                continue;
            }
            instances.extend(self.instances(test, pick)?);
            if self.options.repeat.unwrap_or(test.repeat) > 1 {
                expanded.repeated.insert(test.id);
            }
            if let Some(allowed) = self.allowed(file, test) {
                expanded.allowed.insert(test.id, allowed.clone());
            }
        }
        Ok(instances)
    }

    /// The `allowFailure` that holds for `test`: its own, else its file's, unless `until` has
    /// passed, the one that applies is `false`, or the run is `--strict` (D248).
    fn allowed<'t>(&self, file: &'t TestFile, test: &'t Test) -> Option<&'t AllowFailure> {
        if self.options.strict {
            return None;
        }
        let active = |allow: &&AllowFailure| !self.expired(allow.until.as_deref());
        let own = test.allow_failure.as_ref().filter(active);
        own.or_else(|| file.allow_failure.as_ref().filter(active)).filter(|allow| !allow.off)
    }

    /// Why `test` does not run: its file's `skip` or its own, else examples that gave no rows;
    /// `None` when it runs. An instance picked by number (`:n`) is never skipped for having no
    /// rows: it does not exist, which the selection reports.
    fn not_run(&self, file: &TestFile, test: &Test, pick: &Pick) -> Result<Option<Skip>, PlanError> {
        if let Some(skip) = self.skip(file, test) {
            return Ok(Some(skip.clone()));
        }
        let every = matches!(pick, Pick::All);
        Ok((every && self.rows(test)? == Some(0)).then(|| Skip { reason: NO_ROWS.to_owned(), until: None }))
    }

    /// The picked tests that run and read their rows from a template that the options do not
    /// count yet, in plan order. Rows from a file are the compile's to give, so one not given
    /// stays [`PlanError::RowsNotLoaded`].
    pub fn unloaded(&self, picked: &BTreeMap<TestId, Pick>) -> Vec<TestId> {
        let mut wanted = Vec::new();
        for file in self.program.test_files.values() {
            let tests = file.tests.iter().filter(|id| picked.contains_key(id));
            let tests = tests.filter_map(|id| self.program.tests.get(id)).filter(|test| test.standalone);
            let unread = tests.filter(|test| self.skip(file, test).is_none() && self.unread(test));
            wanted.extend(unread.map(|test| test.id));
        }
        wanted
    }

    /// Whether `test`'s rows come from a template the options do not count.
    fn unread(&self, test: &Test) -> bool {
        matches!(test.examples, Some(Examples::Template(_))) && !self.options.example_rows.contains_key(&test.id)
    }

    /// The reason `test` is skipped, from its file's `skip` or its own; `None` when it runs.
    fn skip<'t>(&self, file: &'t TestFile, test: &'t Test) -> Option<&'t Skip> {
        if self.include_skipped {
            return None;
        }
        let active = |skip: &&Skip| !self.expired(skip.until.as_deref());
        file.skip.as_ref().filter(active).or_else(|| test.skip.as_ref().filter(active))
    }

    /// After `until`, a `skip` or `allowFailure` no longer holds.
    fn expired(&self, until: Option<&str>) -> bool {
        let today = self.options.today.as_deref();
        today.zip(until).is_some_and(|(today, until)| today > until)
    }

    fn instances(&mut self, test: &Test, pick: &Pick) -> Result<Vec<Instance>, PlanError> {
        let all = self.slots(test)?;
        let chosen = match pick {
            Pick::All => all,
            Pick::Ordinals(ordinals) => {
                ordinals.iter().map(|(n, selector)| nth(&all, *n, selector)).collect::<Result<_, _>>()?
            }
        };
        Ok(chosen
            .into_iter()
            .map(|(example_row, repeat_index)| self.instance(test.id, example_row, repeat_index))
            .collect())
    }

    fn instance(&mut self, test: TestId, example_row: Option<u32>, repeat_index: u32) -> Instance {
        let id = InstanceId::new(self.next);
        self.next += 1;
        Instance { id, test, example_row, repeat_index, cell: None, needs: Needs::default() }
    }

    /// Every (example row, repeat) of `test`, rows outermost.
    fn slots(&self, test: &Test) -> Result<Vec<Slot>, PlanError> {
        let repeat = self.options.repeat.unwrap_or(test.repeat);
        let Some(rows) = self.rows(test)? else {
            return Ok((0..repeat).map(|index| (None, index)).collect());
        };
        Ok((0..rows).flat_map(|row| (0..repeat).map(move |index| (Some(row), index))).collect())
    }

    /// How many example rows `test` has; `None` when it has no `examples`.
    fn rows(&self, test: &Test) -> Result<Option<u32>, PlanError> {
        match &test.examples {
            None => Ok(None),
            Some(Examples::Rows(rows) | Examples::Data(rows)) => {
                Ok(Some(u32::try_from(rows.len()).unwrap_or(u32::MAX)))
            }
            Some(Examples::File(_) | Examples::Template(_)) => {
                let loaded = self.options.example_rows.get(&test.id).copied();
                let name = || self.program.str(test.id.sym()).unwrap_or_default().to_owned();
                loaded.map(Some).ok_or_else(|| PlanError::RowsNotLoaded { test: name() })
            }
        }
    }
}

/// The `n`th (from 1) of `slots`.
fn nth(slots: &[(Option<u32>, u32)], n: u32, selector: &str) -> Result<(Option<u32>, u32), PlanError> {
    let at = n.checked_sub(1).and_then(|at| usize::try_from(at).ok());
    let count = u32::try_from(slots.len()).unwrap_or(u32::MAX);
    at.and_then(|at| slots.get(at).copied())
        .ok_or_else(|| PlanError::NoSuchInstance { selector: selector.to_owned(), count })
}
