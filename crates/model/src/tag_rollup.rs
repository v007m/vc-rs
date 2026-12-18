//! The run-wide rollup by tag (D1452): each tag of a namespace, with the instances of the tests
//! it is on, from each test's and its file's tags. Display only, never a gate.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    Program, SummaryResult, SummaryStatus, TAG_NAMESPACES, TestId, TestResult, Totals, in_namespace, tag_title,
};

/// One namespace's rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TagRollup {
    /// The namespace, as named: `owasp`, `acme-pii`.
    pub namespace: String,
    /// One row per tag in it, in tag order.
    pub rows: Vec<TagRow>,
}

/// One tag's counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TagRow {
    /// The tag: `owasp-llm01`.
    pub tag: String,
    /// Its title when a known namespace lists it: `Prompt Injection`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The tests it is on that the run reported.
    pub tests: usize,
    /// Their instances and skipped tests by status, and their failed summaries.
    #[serde(flatten)]
    pub totals: Totals,
}

impl TagRow {
    /// The instances counted, skipped tests included.
    #[must_use]
    pub const fn instances(&self) -> usize {
        self.totals.total()
    }
}

/// What the run reported: its results and its summaries.
pub type RunOutcome<'a> = (&'a [TestResult], &'a [SummaryResult]);

/// The rollup of each of `namespaces`, in the order given (D1452). A test counts toward every
/// tag of its own and its file's that is in the namespace; a namespace no test's tag is in has no
/// rows.
#[must_use]
pub fn tag_rollup(program: &Program, run: RunOutcome<'_>, namespaces: &[String]) -> Vec<TagRollup> {
    namespaces.iter().map(|namespace| one(program, run, namespace)).collect()
}

/// Every known namespace a tag of a reported test is in, in registry order, then the `named`
/// ones not among them: the rollups JSON, HTML and the snapshot carry (D1452).
#[must_use]
pub fn rollup_namespaces(program: &Program, results: &[TestResult], named: &[String]) -> Vec<String> {
    let tests: BTreeSet<TestId> = results.iter().map(|result| result.test).collect();
    let tags: BTreeSet<String> = tests.into_iter().flat_map(|test| tags_of(program, test)).collect();
    let known = TAG_NAMESPACES.iter().map(|namespace| namespace.word.to_owned());
    let mut found: Vec<String> = known.filter(|word| tags.iter().any(|tag| in_namespace(tag, word))).collect();
    for name in named {
        if !found.contains(name) {
            found.push(name.clone());
        }
    }
    found
}

fn one(program: &Program, (results, summaries): RunOutcome<'_>, namespace: &str) -> TagRollup {
    let mut rows: BTreeMap<String, (BTreeSet<TestId>, Totals)> = BTreeMap::new();
    let in_it = |test: TestId| tags_of(program, test).into_iter().filter(|tag| in_namespace(tag, namespace));
    for result in results {
        for tag in in_it(result.test) {
            let (tests, totals) = rows.entry(tag).or_default();
            let _: bool = tests.insert(result.test);
            totals.add(result.status);
        }
    }
    for summary in summaries.iter().filter(|summary| summary.status == SummaryStatus::Failed) {
        for tag in in_it(summary.test) {
            rows.entry(tag).or_default().1.summaries_failed += 1;
        }
    }
    let row = |(tag, (tests, totals)): (String, (BTreeSet<TestId>, Totals))| TagRow {
        title: tag_title(&tag).map(str::to_owned),
        tag,
        tests: tests.len(),
        totals,
    };
    TagRollup { namespace: namespace.to_owned(), rows: rows.into_iter().map(row).collect() }
}

/// A test's tags and its file's, each once.
fn tags_of(program: &Program, test: TestId) -> BTreeSet<String> {
    let Some(found) = program.tests.get(&test) else { return BTreeSet::new() };
    let file = program.test_files.get(&found.file).map(|file| file.tags.as_slice()).unwrap_or_default();
    found.tags.iter().chain(file).map(|tag| tag.0.clone()).collect()
}

#[cfg(test)]
#[path = "tag_rollup_tests.rs"]
mod tests;
