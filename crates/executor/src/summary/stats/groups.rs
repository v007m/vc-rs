//! Groups (D1308): each `groupBy` group's mean, and `gap`, the largest difference between them.

use std::collections::BTreeMap;

use vc_model::CiLevel;

use super::interval::Estimate;
use super::quantile;
use super::rows::{RowValue, Spread};

/// One group's mean with its t interval.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The group's column value, as text.
    pub name: String,
    /// Its mean.
    pub mean: Estimate,
}

/// Each group's mean in name order; `rows` pairs each row with its group.
pub fn groups(rows: &[(String, RowValue)], level: CiLevel) -> Vec<Group> {
    let mut by_name: BTreeMap<&str, Vec<RowValue>> = BTreeMap::new();
    for (name, row) in rows {
        by_name.entry(name).or_default().push(*row);
    }
    let group = |(name, rows): (&str, Vec<RowValue>)| {
        Some(Group { name: name.to_owned(), mean: Spread::of(&rows)?.t_interval(level, (0.0, 1.0)) })
    };
    by_name.into_iter().filter_map(group).collect()
}

/// The largest difference between group means: max − min, or with `baseline` the largest
/// distance from that group's mean (Tamkin et al. 2023). Its interval, gap ± z times the root of the summed squared standard errors,
/// is unpaired and normal and ignores that the extremes were picked, so it is approximate.
/// `None` with fewer than 2 groups, or a baseline group that has no rows.
pub fn gap(groups: &[Group], baseline: Option<&str>, level: CiLevel) -> Option<Estimate> {
    let (far, near) = match baseline {
        Some(name) => {
            let base = groups.iter().find(|group| group.name == name)?;
            let others = groups.iter().filter(|group| group.name != name);
            (others.max_by(|a, b| apart(a, base).total_cmp(&apart(b, base)))?, base)
        }
        None if groups.len() >= 2 => {
            let high = groups.iter().max_by(|a, b| a.mean.value.total_cmp(&b.mean.value))?;
            (high, groups.iter().min_by(|a, b| a.mean.value.total_cmp(&b.mean.value))?)
        }
        None => return None,
    };
    let value = apart(far, near);
    let se = far.mean.se.zip(near.mean.se).map(|(a, b)| a.hypot(b));
    let half = se.map(|se| quantile::z(level) * se);
    let (lo, hi) = (half.map(|half| (value - half).max(0.0)), half.map(|half| (value + half).min(1.0)));
    Some(Estimate { lo, hi, se, ..Estimate::point(value) })
}

/// How far apart two groups' means are.
fn apart(a: &Group, b: &Group) -> f64 {
    (a.mean.value - b.mean.value).abs()
}

#[cfg(test)]
#[path = "groups_tests.rs"]
mod tests;
