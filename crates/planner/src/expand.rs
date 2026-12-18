//! Instance expansion: each selected test becomes one instance per example row × matrix cell ×
//! repeat, rows outermost (D1315), or a skipped entry (D126). Files plan in path order (the
//! compiler sorts its sources) and tests keep file order.

use std::collections::{BTreeMap, BTreeSet};

use vc_model::{
    AllowFailure, Examples, FileId, Instance, InstanceId, Needs, Plan, PlannedSummary, Program, Skip, SkippedTest,
    Test, TestFile, TestId,
};

use crate::cells::Cells;
use crate::select::Pick;
use crate::{PlanError, PlanOptions};

/// An (example row, matrix cell, repeat index) triple.
type Slot = (Option<u32>, Option<u32>, u32);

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
    pub cell_names: BTreeMap<(TestId, u32), String>,
    pub summaries: BTreeMap<TestId, PlannedSummary>,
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
        let planned: BTreeSet<TestId> = expanded.files.iter().flat_map(|(_, all)| all).map(|one| one.test).collect();
        let whole = |test: &TestId| planned.contains(test) && matches!(picked.get(test), Some(Pick::All));
        for summary in expanded.summaries.values_mut() {
            summary.baseline = summary.baseline.filter(whole);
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
            instances.extend(self.planned(test, pick, expanded)?);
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

    /// The instances of `test`, with the names of the cells they run and what its summary needs.
    fn planned(&mut self, test: &Test, pick: &Pick, expanded: &mut Expanded) -> Result<Vec<Instance>, PlanError> {
        let cells = Cells::of(test, self.options, || self.program.str(test.id.sym()).unwrap_or_default().to_owned())?;
        let named = cells.names(test.matrix.as_ref()).map(|(cell, name)| ((test.id, cell), name));
        expanded.cell_names.extend(named);
        if test.summary.is_some() {
            let total = u32::try_from(self.slots(test, &Cells::every(test))?.len()).unwrap_or(u32::MAX);
            expanded.summaries.extend(cells.summary((test, total), pick).map(|summary| (test.id, summary)));
        }
        self.instances(test, pick, &cells)
    }

    /// The instances `pick` takes: the cells that run, or the `:n`th of every slot, counted over
    /// every cell (D1315).
    fn instances(&mut self, test: &Test, pick: &Pick, cells: &Cells) -> Result<Vec<Instance>, PlanError> {
        let chosen = match pick {
            Pick::All => self.slots(test, &cells.run)?,
            Pick::Ordinals(ordinals) => {
                let every = Cells::every(test);
                let all = self.slots(test, &every)?;
                ordinals.iter().map(|(n, selector)| nth(&all, *n, selector)).collect::<Result<_, _>>()?
            }
        };
        Ok(chosen.into_iter().map(|slot| self.instance(test.id, slot)).collect())
    }

    fn instance(&mut self, test: TestId, (example_row, cell, repeat_index): Slot) -> Instance {
        let id = InstanceId::new(self.next);
        self.next += 1;
        Instance { id, test, example_row, repeat_index, cell, needs: Needs::default() }
    }

    /// Every (example row, cell, repeat) of `test` over `cells`: rows outermost, then cells, then
    /// repeats, so the cells of one row run close in time (D1315).
    fn slots(&self, test: &Test, cells: &[Option<u32>]) -> Result<Vec<Slot>, PlanError> {
        let repeat = self.options.repeat.unwrap_or(test.repeat);
        let rows: Vec<Option<u32>> = self.rows(test)?.map_or_else(|| vec![None], |rows| (0..rows).map(Some).collect());
        let per_row =
            |row: Option<u32>| cells.iter().flat_map(move |cell| (0..repeat).map(move |index| (row, *cell, index)));
        Ok(rows.into_iter().flat_map(per_row).collect())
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
fn nth(slots: &[Slot], n: u32, selector: &str) -> Result<Slot, PlanError> {
    let at = n.checked_sub(1).and_then(|at| usize::try_from(at).ok());
    let count = u32::try_from(slots.len()).unwrap_or(u32::MAX);
    at.and_then(|at| slots.get(at).copied())
        .ok_or_else(|| PlanError::NoSuchInstance { selector: selector.to_owned(), count })
}
