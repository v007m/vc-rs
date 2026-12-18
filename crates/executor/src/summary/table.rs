//! One label's samples in one cell as rows (D1302, D1303): each row's valid samples with its
//! cluster, groups and human label, and the counts of the samples left out.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Number;
use vc_model::{SampleCounts, Verdict};

use super::columns::{Columns, human};
use super::grouping::Grouping;
use super::job::{LabelSample, Sampled, Slot};

/// One row: an example row, or without `examples` one sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// The example row, or the repeat without `examples`.
    pub key: u32,
    /// Its cluster: the row itself unless `cluster` groups rows (D1306).
    pub cluster: u32,
    /// Its `groupBy` groups: none, one, or with `tag:<ns>` several (D1453).
    pub groups: Vec<String>,
    /// Its human label.
    pub human: Option<bool>,
    /// Its valid samples' values.
    pub values: Vec<f64>,
    /// How many of them passed.
    pub passes: u32,
    /// Its samples left out: unknown, error or missing.
    pub left_out: u32,
    /// Its valid samples' categories.
    pub categories: Vec<String>,
}

impl Row {
    /// Its valid samples, K.
    pub fn valid(&self) -> u32 {
        u32::try_from(self.values.len()).unwrap_or(u32::MAX)
    }

    /// The mean of its valid samples.
    pub fn mean(&self) -> Option<f64> {
        let valid = self.valid();
        (valid > 0).then(|| self.values.iter().sum::<f64>() / f64::from(valid))
    }

    /// The share of its valid samples that passed.
    pub fn pass_share(&self) -> Option<f64> {
        let valid = self.valid();
        (valid > 0).then(|| f64::from(self.passes) / f64::from(valid))
    }
}

/// Takes an instance's sample of the label: a score's, or `overall`'s.
pub type Pick<'p> = dyn Fn(&Sampled) -> Option<LabelSample> + 'p;

/// How rows are keyed and what they read from the example columns.
pub struct Layout<'a> {
    columns: Columns<'a>,
    clusters: BTreeMap<u32, u32>,
    /// `cluster` is set, so the counts state the clusters (D1346).
    clustered: bool,
    group: Option<Grouping<'a>>,
    labels: Option<&'a str>,
}

impl<'a> Layout<'a> {
    /// Rows of `columns` clustered by the `cluster` column, grouped and labelled by an entry's
    /// `groupBy` and `labels` columns.
    pub fn new(
        columns: Columns<'a>,
        cluster: Option<&str>,
        (group, labels): (Option<&'a str>, Option<&'a str>),
    ) -> Self {
        let clusters = cluster.map(|column| columns.clusters(column)).unwrap_or_default();
        let group = group.map(|group_by| Grouping::new(group_by, &columns));
        Self { columns, clusters, clustered: cluster.is_some(), group, labels }
    }

    /// The row an instance at `slot` belongs to: its example row, or its own without examples.
    pub fn key(&self, slot: Slot) -> u32 {
        if self.columns.examples() { slot.row.unwrap_or(0) } else { slot.repeat }
    }

    fn row(&self, key: u32) -> Row {
        let cluster = self.clusters.get(&key).copied().unwrap_or(key);
        let text = |column: Option<&str>| self.columns.text(key, column?);
        let human = text(self.labels).and_then(|label| human(&label));
        let groups = self.group.as_ref().map(|group| group.of(&self.columns, key)).unwrap_or_default();
        Row { key, cluster, groups, human, ..Row::default() }
    }
}

/// A label's rows in one cell, in key order, and what counted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// The rows with any sample, valid or not.
    pub rows: Vec<Row>,
    /// What counted, and why the rest did not.
    pub counts: SampleCounts,
}

impl Table {
    /// The rows of `ran`, sorted by slot, each instance's sample taken by `pick`.
    pub fn build(ran: &[&Sampled], pick: &Pick<'_>, layout: &Layout<'_>) -> Self {
        let mut rows: BTreeMap<u32, Row> = BTreeMap::new();
        let mut counts = SampleCounts::default();
        for sampled in ran {
            let key = layout.key(sampled.slot);
            let row = rows.entry(key).or_insert_with(|| layout.row(key));
            take(row, &mut counts, pick(sampled));
        }
        let rows: Vec<Row> = rows.into_values().collect();
        counts.rows = count(rows.iter().filter(|row| row.valid() > 0));
        let clusters: BTreeSet<u32> = rows.iter().filter(|row| row.valid() > 0).map(|row| row.cluster).collect();
        counts.clusters = layout.clustered.then(|| count(clusters.iter()));
        let unlabelled = rows.iter().filter(|row| row.valid() > 0 && row.human.is_none());
        counts.unlabelled = if layout.labels.is_some() { count(unlabelled) } else { 0 };
        if let Some(group) = &layout.group {
            grouped(&rows, group, &mut counts);
        }
        Self { rows, counts }
    }

    /// Every row's samples as one row: a test without `examples` for pass@k (D1302).
    pub fn merged(&self) -> Option<Row> {
        let first = self.rows.first()?;
        let values = self.rows.iter().flat_map(|row| row.values.iter().copied()).collect();
        let passes = self.rows.iter().map(|row| row.passes).fold(0, u32::saturating_add);
        Some(Row { key: first.key, cluster: first.cluster, values, passes, ..Row::default() })
    }
}

/// Counts `sample` into `row` and `counts`: a valid one's value, or why it was left out.
fn take(row: &mut Row, counts: &mut SampleCounts, sample: Option<LabelSample>) {
    let Some(sample) = sample else {
        counts.missing += 1;
        row.left_out += 1;
        return;
    };
    match (sample.verdict, sample.value.as_ref().and_then(Number::as_f64)) {
        (Verdict::Pass | Verdict::Fail, Some(value)) => {
            row.values.push(value);
            row.passes += u32::from(sample.verdict == Verdict::Pass);
            row.categories.extend(sample.categories);
            counts.samples += 1;
        }
        (Verdict::Unknown, _) => {
            counts.unknown += 1;
            row.left_out += 1;
        }
        _ => {
            counts.error += 1;
            row.left_out += 1;
        }
    }
}

/// The rows in no group, and with tag groups those in two or more (D1453).
fn grouped(rows: &[Row], group: &Grouping<'_>, counts: &mut SampleCounts) {
    let valid = || rows.iter().filter(|row| row.valid() > 0);
    counts.ungrouped = Some(count(valid().filter(|row| row.groups.is_empty())));
    counts.overlapping = group.overlaps().then(|| count(valid().filter(|row| row.groups.len() > 1)));
}

fn count<T>(items: impl Iterator<Item = T>) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}
