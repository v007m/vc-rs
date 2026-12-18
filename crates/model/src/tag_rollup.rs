//! The run-wide rollup by tag (D1452): each tag of a namespace, with the instances of the tests
//! it is on, from each test's and its file's tags. Display only, never a gate.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    Program, SummaryResult, SummaryStatus, TAG_NAMESPACES, TestId, TestResult, TestStatus, Totals, in_namespace,
    tag_title,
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

    /// The tag, then its title when a known namespace lists it: `owasp-llm01 Prompt Injection`.
    #[must_use]
    pub fn named(&self) -> String {
        self.title.as_ref().map_or_else(|| self.tag.clone(), |title| format!("{} {title}", self.tag))
    }
}

impl TagRollup {
    /// Its lines as `vc run --by-tag` and the TUI print them: `by tag (owasp)`, then each tag
    /// with its title, its tests, its instances and their counts as every surface words them.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let header = format!("by tag ({})", self.namespace);
        if self.rows.is_empty() {
            return vec![format!("{header}: no test has a tag in it")];
        }
        let width = self.rows.iter().map(|row| row.named().chars().count()).max().unwrap_or_default();
        let line = |row: &TagRow| {
            let (tests, instances) = (plural(row.tests, "test"), plural(row.instances(), "instance"));
            format!("  {:<width$}  {tests} · {instances} · {}", row.named(), row.totals.summary())
        };
        std::iter::once(header).chain(self.rows.iter().map(line)).collect()
    }
}

/// `tag`, then its title when a known namespace lists it: `owasp-llm01 Prompt Injection`.
#[must_use]
pub fn titled(tag: &str) -> String {
    tag_title(tag).map_or_else(|| tag.to_owned(), |title| format!("{tag} {title}"))
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") }
}

/// What the run reported: its results and its summaries.
pub type RunOutcome<'a> = (&'a [TestResult], &'a [SummaryResult]);

/// The rollup of each of `namespaces`, in the order given (D1452). A test counts toward every
/// tag of its own and its file's that is in the namespace; a namespace no test's tag is in has no
/// rows.
#[must_use]
pub fn tag_rollup(program: &Program, run: RunOutcome<'_>, namespaces: &[String]) -> Vec<TagRollup> {
    TaggedRun::of(program, run).rollups(namespaces)
}

/// An instance: its test, that test's tags and its file's, and its status.
type Instance = (String, BTreeSet<String>, TestStatus);

/// A tag's tests so far and their instances' counts.
type Counted<'a> = (BTreeSet<&'a str>, Totals);

/// What a rollup counts, read from a run's results or from a report snapshot (D1498): each
/// instance's test, that test's tags and its file's, and its status; and the tags of each failed
/// summary's test.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaggedRun {
    instances: Vec<Instance>,
    failed: Vec<BTreeSet<String>>,
}

impl TaggedRun {
    /// What `program`'s tests reported in `run`.
    #[must_use]
    pub fn of(program: &Program, (results, summaries): RunOutcome<'_>) -> Self {
        let mut tagged = Self::default();
        for result in results {
            let test = program.str(result.test.sym()).unwrap_or_default();
            tagged.instance(test, tags_of(program, result.test), result.status);
        }
        for summary in summaries.iter().filter(|summary| summary.status == SummaryStatus::Failed) {
            tagged.failed_summary(tags_of(program, summary.test));
        }
        tagged
    }

    /// Counts an instance of `test`, tagged `tags` (its file's included), that ended `status`.
    pub fn instance(&mut self, test: &str, tags: impl IntoIterator<Item = String>, status: TestStatus) {
        self.instances.push((test.to_owned(), tags.into_iter().collect(), status));
    }

    /// Counts a failed summary of a test tagged `tags`.
    pub fn failed_summary(&mut self, tags: impl IntoIterator<Item = String>) {
        self.failed.push(tags.into_iter().collect());
    }

    /// Every known namespace a tag of an instance is in, in registry order, then the `named`
    /// ones not among them: the rollups JSON, HTML and the snapshot carry (D1452).
    #[must_use]
    pub fn namespaces(&self, named: &[String]) -> Vec<String> {
        let tags: BTreeSet<&String> = self.instances.iter().flat_map(|(_, tags, _)| tags).collect();
        let known = TAG_NAMESPACES.iter().map(|namespace| namespace.word.to_owned());
        let mut found: Vec<String> = known.filter(|word| tags.iter().any(|tag| in_namespace(tag, word))).collect();
        for name in named {
            if !found.contains(name) {
                found.push(name.clone());
            }
        }
        found
    }

    /// The rollup of each of `namespaces`, in the order given.
    #[must_use]
    pub fn rollups(&self, namespaces: &[String]) -> Vec<TagRollup> {
        namespaces.iter().map(|namespace| self.one(namespace)).collect()
    }

    fn one(&self, namespace: &str) -> TagRollup {
        let mut rows: BTreeMap<&str, Counted<'_>> = BTreeMap::new();
        for (test, tags, status) in &self.instances {
            for tag in in_it(tags, namespace) {
                let (tests, totals) = rows.entry(tag).or_default();
                let _: bool = tests.insert(test.as_str());
                totals.add(*status);
            }
        }
        for tags in &self.failed {
            for tag in in_it(tags, namespace) {
                rows.entry(tag).or_default().1.summaries_failed += 1;
            }
        }
        let row = |(tag, (tests, totals)): (&str, Counted<'_>)| TagRow {
            title: tag_title(tag).map(str::to_owned),
            tag: tag.to_owned(),
            tests: tests.len(),
            totals,
        };
        TagRollup { namespace: namespace.to_owned(), rows: rows.into_iter().map(row).collect() }
    }
}

/// The tags of `tags` in `namespace`.
fn in_it<'a>(tags: &'a BTreeSet<String>, namespace: &str) -> impl Iterator<Item = &'a str> {
    tags.iter().filter(move |tag| in_namespace(tag, namespace)).map(String::as_str)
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
