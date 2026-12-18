//! How `groupBy` puts a row in groups (D1308, D1453): by a column's value, or by the row's tags
//! in a namespace, where a row may be in several groups.

use std::collections::BTreeSet;

use vc_model::in_namespace;

use super::columns::Columns;

/// The prefix of `groupBy: tag:<ns>`.
const TAG_GROUPS: &str = "tag:";

/// What `groupBy` groups rows by.
pub enum Grouping<'a> {
    /// A column: a row is in the group its value names, or in none without one.
    Column(&'a str),
    /// A tag namespace: a row is in a group per tag of it in its `tags` cell, the test's tags and
    /// its file's.
    Tags {
        /// The namespace, `nist600`.
        namespace: &'a str,
        /// The test's and its file's tags in the namespace, which every row has.
        fixed: Vec<String>,
    },
}

impl<'a> Grouping<'a> {
    /// The grouping `group_by` writes, over `columns`.
    pub fn new(group_by: &'a str, columns: &Columns<'_>) -> Self {
        let Some(namespace) = group_by.strip_prefix(TAG_GROUPS) else { return Self::Column(group_by) };
        let fixed = columns.test_tags().filter(|tag| in_namespace(tag, namespace)).map(str::to_owned).collect();
        Self::Tags { namespace, fixed }
    }

    /// The groups row `key` is in, sorted, each once.
    pub fn of(&self, columns: &Columns<'_>, key: u32) -> Vec<String> {
        match self {
            Self::Column(column) => columns.text(key, column).into_iter().collect(),
            Self::Tags { namespace, fixed } => {
                let cell = columns.row_tags(key).into_iter().filter(|tag| in_namespace(tag, namespace));
                let tags: BTreeSet<String> = cell.chain(fixed.iter().cloned()).collect();
                tags.into_iter().collect()
            }
        }
    }

    /// Whether a row may be in several groups.
    pub const fn overlaps(&self) -> bool {
        matches!(self, Self::Tags { .. })
    }
}
