//! "Did you mean": the known IDs within a few edits of an unknown selector.

/// At most this many suggestions are given.
const MAX: usize = 3;

/// The names within `len / 3` edits (at least one) of `wanted`, ignoring case, closest first;
/// at most three.
#[must_use]
pub fn closest<'n>(wanted: &str, names: impl Iterator<Item = &'n str>) -> Vec<String> {
    let wanted = wanted.to_lowercase();
    let reach = (wanted.chars().count() / 3).max(1);
    let mut near: Vec<(usize, &str)> = names
        .map(|name| (strsim::osa_distance(&wanted, &name.to_lowercase()), name))
        .filter(|(edits, _)| *edits <= reach)
        .collect();
    near.sort_unstable();
    near.dedup();
    near.into_iter().take(MAX).map(|(_, name)| name.to_owned()).collect()
}

/// The selector for the files under `wanted` when it names a folder (`sample` for
/// `sample.basics`): the one file, or the glob `wanted.*` for several.
#[must_use]
pub fn under<'n>(wanted: &str, file_ids: impl Iterator<Item = &'n str>) -> Vec<String> {
    let prefix = format!("{wanted}.");
    let mut files: Vec<&str> = file_ids.filter(|id| id.starts_with(&prefix)).collect();
    files.sort_unstable();
    files.dedup();
    match files.as_slice() {
        [] => Vec::new(),
        [one] => vec![(*one).to_owned()],
        _ => vec![format!("{wanted}.*")],
    }
}

#[cfg(test)]
mod tests {
    use super::{closest, under};

    #[test]
    fn a_folder_name_suggests_its_file_or_a_glob() {
        assert_eq!(under("sample", ["sample.basics", "sample.basics", "other.x"].into_iter()), ["sample.basics"]);
        assert_eq!(under("sample", ["sample.a", "sample.b"].into_iter()), ["sample.*"]);
        assert_eq!(under("sample", ["samples.a"].into_iter()), Vec::<String>::new());
    }

    #[test]
    fn suggests_near_names_closest_first_and_at_most_three() {
        let names = ["users.crud", "users.crud#getsUser", "users.curd", "orders.crud", "users.cru", "users.crux"];
        assert_eq!(closest("users.crd", names.into_iter()), ["users.cru", "users.crud", "users.curd"]);
        assert_eq!(closest("USERS.CRUD#GETSUSR", names.into_iter()), ["users.crud#getsUser"]);
        assert_eq!(closest("zzzz", names.into_iter()), Vec::<String>::new());
        assert_eq!(closest("ab", ["ac", "abcd"].into_iter()), ["ac"]);
    }
}
