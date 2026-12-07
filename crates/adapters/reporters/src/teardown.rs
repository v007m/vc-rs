//! The lifecycle blocks a run's reports name when an action in one fails (D279, D304, D971):
//! each file's `beforeAll` and `afterAll`, and the run's `beforeRun` and `afterRun`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use vc_model::{ActionId, Names, OwnerKey, Plan};

use crate::collect::StepRecord;

/// A lifecycle block that failed (D304, D971): `afterAll` with its file, or `afterRun` with none, and
/// the masked message of its first failed action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeardownView {
    pub block: String,
    pub file: Option<String>,
    pub message: String,
}

impl TeardownView {
    /// The block as the console names it: `afterAll in users.crud`, `afterRun`.
    pub fn label(&self) -> String {
        self.file.as_ref().map_or_else(|| self.block.clone(), |file| format!("{} in {file}", self.block))
    }
}

/// Whether a block runs before the tests (D971) or after them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Setup,
    Teardown,
}

/// A lifecycle block: `afterAll` with its file, or `afterRun` with none, with its phase.
type Block = (Phase, &'static str, Option<String>);

/// The block each lifecycle action of a plan belongs to: `beforeAll` or `afterAll` with its file,
/// or `beforeRun` or `afterRun`.
#[derive(Debug, Default)]
pub struct Teardown {
    blocks: HashMap<(OwnerKey, ActionId), Block>,
}

impl Teardown {
    /// The lifecycle actions of `plan`, each with its block.
    pub fn new(plan: &Plan, names: &Names) -> Self {
        let mut blocks = HashMap::new();
        for file in &plan.files {
            let name = Some(names.file(file.id).to_owned());
            let owner = OwnerKey::File(file.id);
            let before = (Phase::Setup, "beforeAll", name.clone());
            blocks.extend(file.before_all.iter().map(|a| ((owner, a.action), before.clone())));
            let after = (Phase::Teardown, "afterAll", name);
            blocks.extend(file.after_all.iter().map(|a| ((owner, *a), after.clone())));
        }
        blocks.extend(plan.before_run.iter().map(|a| ((OwnerKey::Run, a.action), (Phase::Setup, "beforeRun", None))));
        blocks.extend(plan.after_run.iter().map(|a| ((OwnerKey::Run, *a), (Phase::Teardown, "afterRun", None))));
        Self { blocks }
    }

    /// The teardown blocks with a failed action among `lifecycle`, each once, in the order they
    /// failed, with the (masked) message of the first action that failed in it.
    pub fn failures(&self, lifecycle: &[StepRecord]) -> Vec<TeardownView> {
        self.failures_of(Phase::Teardown, lifecycle)
    }

    /// The setup blocks (`beforeAll`, `beforeRun`) with a failed action, as [`Teardown::failures`].
    pub fn setup_failures(&self, lifecycle: &[StepRecord]) -> Vec<TeardownView> {
        self.failures_of(Phase::Setup, lifecycle)
    }

    fn failures_of(&self, phase: Phase, lifecycle: &[StepRecord]) -> Vec<TeardownView> {
        let mut failed: Vec<TeardownView> = Vec::new();
        for step in lifecycle {
            let (Some(failure), Some((_, block, file))) =
                (step.outcome.failure(), self.blocks.get(&(step.owner, step.action)).filter(|(of, ..)| *of == phase))
            else {
                continue;
            };
            if !failed.iter().any(|seen| seen.block == *block && seen.file == *file) {
                let message = failure.message.clone();
                failed.push(TeardownView { block: (*block).to_owned(), file: file.clone(), message });
            }
        }
        failed
    }

    /// The names of the blocks [`Teardown::setup_failures`] gives: `beforeAll in users.crud`, `beforeRun`.
    pub fn setup_failed(&self, lifecycle: &[StepRecord]) -> Vec<String> {
        self.setup_failures(lifecycle).iter().map(TeardownView::label).collect()
    }

    /// The names of the blocks [`Teardown::failures`] gives: `afterAll in users.crud`, `afterRun`.
    pub fn failed(&self, lifecycle: &[StepRecord]) -> Vec<String> {
        self.failures(lifecycle).iter().map(TeardownView::label).collect()
    }
}

#[cfg(test)]
#[path = "teardown_tests.rs"]
mod tests;
