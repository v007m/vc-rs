//! What a summary is reduced from (D1302, D1318): each instance's samples, where it sits in its
//! test, and the job the run machine hands its shell.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Number;
use vc_model::{Instance, InstanceId, SummaryScope, TestId, TestStatus, Verdict};

use crate::AiStats;

/// One score label's sample from an instance's last attempt (D1302): its occurrences combined.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LabelSample {
    /// Fail if any occurrence failed, else error, else unknown, else pass.
    pub verdict: Verdict,
    /// The mean of the occurrences' values.
    pub value: Option<Number>,
    /// The entry's `weight`, for `overall`.
    pub weight: Number,
    /// Whether the entry gates its call, for `overall.passRate`.
    pub gates: bool,
    /// Its categories, for `entropy` and `distribution` (D1309).
    pub categories: Vec<String>,
}

impl LabelSample {
    /// A sample of `verdict` with `value`, weight 1, gating, with no categories.
    #[must_use]
    pub fn new(verdict: Verdict, value: Option<Number>) -> Self {
        Self { verdict, value, weight: Number::from(1), gates: true, categories: Vec::new() }
    }
}

/// One call of an instance's last attempt (D1313).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CallSample {
    /// `timing.total`.
    pub elapsed: Duration,
    /// The `ai` numbers of an `ai` api's response.
    pub ai: Option<AiStats>,
}

impl CallSample {
    /// A call that took `elapsed`, with the `ai` numbers it gave.
    #[must_use]
    pub const fn new(elapsed: Duration, ai: Option<AiStats>) -> Self {
        Self { elapsed, ai }
    }
}

/// What an instance kept for its test's summary: each label's sample and each call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct InstanceSamples {
    /// Each score label's sample.
    pub labels: BTreeMap<String, LabelSample>,
    /// Each call, in order.
    pub calls: Vec<CallSample>,
}

/// Where an instance sits in its test: its example row, matrix cell and repeat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub struct Slot {
    /// The example row, from 0.
    pub row: Option<u32>,
    /// The matrix cell, from 0.
    pub cell: Option<u32>,
    /// The repeat, from 0.
    pub repeat: u32,
}

impl Slot {
    /// The slot of row `row`, cell `cell` and repeat `repeat`.
    #[must_use]
    pub const fn new(row: Option<u32>, cell: Option<u32>, repeat: u32) -> Self {
        Self { row, cell, repeat }
    }
}

impl Slot {
    /// Where `instance` sits.
    #[must_use]
    pub const fn of(instance: &Instance) -> Self {
        Self::new(instance.example_row, instance.cell, instance.repeat_index)
    }
}

/// How an instance ended, as its shell tells the run: its status (for `--bail`) and, for a test
/// with a summary or one a summary's `baseline` names, what it kept (D1318).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct InstanceEnd {
    /// The instance.
    pub instance: InstanceId,
    /// Its test.
    pub test: TestId,
    /// Where it sits in its test.
    pub slot: Slot,
    /// How it ended.
    pub status: TestStatus,
    /// What its last attempt kept; empty when its test is not summarised.
    pub samples: InstanceSamples,
}

impl InstanceEnd {
    /// `instance` ended with `status`, keeping `samples`.
    #[must_use]
    pub const fn new(instance: &Instance, status: TestStatus, samples: InstanceSamples) -> Self {
        Self { instance: instance.id, test: instance.test, slot: Slot::of(instance), status, samples }
    }
}

/// One instance that ran, with what it kept.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Sampled {
    /// Where it sits.
    pub slot: Slot,
    /// What it kept.
    pub samples: InstanceSamples,
}

impl Sampled {
    /// The instance at `slot` that kept `samples`.
    #[must_use]
    pub const fn new(slot: Slot, samples: InstanceSamples) -> Self {
        Self { slot, samples }
    }
}

/// A test's instances that ran, and whether its summary can be judged (D1320).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TestRuns {
    /// Each instance that ran and kept samples.
    pub ran: Vec<Sampled>,
    /// The instances the plan has for the test.
    pub planned: u32,
    /// Whether the plan picked only some of the test's instances, and how many it has (D1347).
    pub scope: SummaryScope,
}

/// A summary to reduce (D1318).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SummaryJob {
    /// The test.
    pub test: TestId,
    /// Its instances.
    pub runs: TestRuns,
    /// The samples per row and cell (`repeat`, or `--repeat`): the default k (D1307).
    pub repeat: u32,
    /// The test may fail (D248), so a failed summary is an allowed failure.
    pub allowed: bool,
    /// The instances of the test `baseline` names, when it was planned.
    pub baseline: Option<TestRuns>,
}
