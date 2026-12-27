//! The one rule for every path key: `$file`, `script:`, `source.openapi` and the `http.tls`
//! files (D955). A path is read from the folder of the file that holds it, or from the project root
//! when it starts with `/`; a path that exists from the root gets one certain fix, and a close
//! file name in the same folder and extension is only suggested (D952).

use vc_diagnostics::{Fix, TextEdit};
use vc_parser::Node;

use super::assets::{self, Known};
use super::project::Source;

/// The sentence every path help says.
pub const PATH_RULE: &str =
    "a path is read from this file's folder; one that starts with `/` is read from the project root";

/// The names in `names` close to `name`, nearest first.
///
/// A close name has the same extension and a stem (the name before it) within about a third of
/// its length in edits: a `.key` is never offered for a `.pem`, `user.json` is not offered
/// `order.json`, a one-letter `b.ts` is offered no `a.ts`, and `cb.pem` is offered `ca.pem`.
pub fn close_names<'a>(name: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let (stem, extension) = split(name);
    let (stem, limit) = (stem.to_lowercase(), (stem.chars().count() + 1) / 3);
    let mut found: Vec<(usize, &str)> = names
        .into_iter()
        .filter_map(|other| {
            let (other_stem, other_extension) = split(other);
            let distance = strsim::damerau_levenshtein(&stem, &other_stem.to_lowercase());
            (extension.eq_ignore_ascii_case(other_extension) && distance <= limit).then_some((distance, other))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, other)| other).collect()
}

/// A file name's stem and extension: `users` and `json` for `users.json`.
fn split(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or((name, ""))
}

/// The files beside the one `written` names whose names are close to its name, written as
/// `written` writes its folder.
pub fn close_files(written: &str, known: &Known<'_>) -> Vec<String> {
    let Some(target) = assets::resolve(&known.folder, written) else { return Vec::new() };
    let (dir, name) = target.rsplit_once('/').unwrap_or(("", target.as_str()));
    let prefix = &written[..written.rfind('/').map_or(0, |at| at + 1)];
    let every = known.every();
    let beside = every.iter().filter_map(|path| match path.rsplit_once('/') {
        Some((folder, file)) if folder == dir => Some(file),
        None if dir.is_empty() => Some(*path),
        _ => None,
    });
    close_names(name, beside).into_iter().map(|file| format!("{prefix}{file}")).collect()
}

/// A certain fix writing `written` from the project root, when a bare path names no file from
/// this file's folder but does from the root.
pub fn rooted_fix((source, node, written): (&Source<'_>, &Node, &str), known: &Known<'_>) -> Option<Fix> {
    if written.starts_with('/') || written.starts_with("..") {
        return None;
    }
    let path = assets::resolve(&[], written).filter(|path| known.has(path.as_str()))?;
    let range = assets::path_range(source, node, written)?;
    let edit = TextEdit { file: source.file, range, new_text: format!("/{path}") };
    Some(Fix::certain(format!("Write `/{path}`"), vec![edit]))
}
