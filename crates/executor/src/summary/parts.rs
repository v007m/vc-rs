//! What several reducers read from one entry's rows (D1308, D1309, D1312): the groups, the
//! category units and the labelled rows.

use std::collections::BTreeMap;

use super::reducers::EntryCx;
use super::stats::{Group, Labelled, RowValue, Unit, groups};
use super::table::Row;

/// Each `groupBy` group's mean; rows in no group are left out, and a row in several groups
/// counts in each (D1453).
pub fn group_means(cx: &EntryCx<'_>) -> Vec<Group> {
    let grouped = |row: &Row| {
        let value = RowValue { value: row.mean()?, cluster: row.cluster, samples: row.valid() };
        Some(row.groups.iter().map(|group| (group.clone(), value)).collect::<Vec<_>>())
    };
    let rows: Vec<(String, RowValue)> = cx.table.rows.iter().filter_map(grouped).flatten().collect();
    groups(&rows, cx.level)
}

/// The units categories are counted in (D1309): each `groupBy` group, else each example row,
/// else the whole test.
pub fn units(cx: &EntryCx<'_>) -> Vec<Unit> {
    if cx.entry.group_by.is_some() {
        let mut by_group: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
        for row in &cx.table.rows {
            for group in &row.groups {
                by_group.entry(group).or_default().push(row);
            }
        }
        return by_group.into_values().zip(0..).map(|(rows, cluster)| unit(&rows, cluster)).collect();
    }
    if cx.examples {
        return cx.table.rows.iter().map(|row| unit(&[row], row.cluster)).collect();
    }
    vec![unit(&cx.table.rows.iter().collect::<Vec<_>>(), 0)]
}

fn unit(rows: &[&Row], cluster: u32) -> Unit {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for category in rows.iter().flat_map(|row| &row.categories) {
        *counts.entry(category.clone()).or_default() += 1;
    }
    Unit { cluster, counts }
}

/// The rows with a human label and a valid sample, as agreement reads them.
pub fn labelled(cx: &EntryCx<'_>) -> Vec<Labelled> {
    let labelled = |row: &Row| {
        Some(Labelled { share: row.pass_share()?, human: row.human?, cluster: row.cluster, samples: row.valid() })
    };
    cx.table.rows.iter().filter_map(labelled).collect()
}
