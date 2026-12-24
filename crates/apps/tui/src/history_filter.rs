//! The History tab's filters (D1586): `t`, `p` and `b` step the kind, profile and branch a
//! read counts through the values the runs read so far have shown, then back to any.

use std::collections::BTreeSet;
use std::ops::Bound::{Excluded, Unbounded};

use vc_engine::{RunFilter, RunRow};

use crate::theme::clean;

/// The kinds, profiles and branches of the runs read so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The runs' kinds: `run`, `load`, `adhoc`, `agent`.
    pub kinds: BTreeSet<String>,
    /// Their active profiles.
    pub profiles: BTreeSet<String>,
    /// Their branches, where known.
    pub branches: BTreeSet<String>,
}

impl Seen {
    /// Adds what `runs` show.
    pub fn add(&mut self, runs: &[RunRow]) {
        for run in runs {
            self.kinds.insert(run.start.kind.clone());
            self.profiles.extend(run.start.profiles.iter().cloned());
            self.branches.extend(run.start.git_branch.iter().cloned());
        }
    }
}

/// The value after `current` among `values`, the first after any, and any after the last.
pub fn next(values: &BTreeSet<String>, current: Option<&String>) -> Option<String> {
    let after = |current: &String| values.range::<String, _>((Excluded(current), Unbounded)).next().cloned();
    current.map_or_else(|| values.first().cloned(), after)
}

/// ` · kind run · profile dev · branch main` for the filters in force; empty for none.
pub fn described(filter: &RunFilter) -> String {
    let named = [("kind", &filter.kind), ("profile", &filter.profile), ("branch", &filter.branch)];
    let shown = named.iter().filter_map(|(name, value)| Some(format!(" · {name} {}", clean(value.as_deref()?))));
    shown.collect()
}

#[cfg(test)]
#[path = "history_filter_tests.rs"]
mod tests;
