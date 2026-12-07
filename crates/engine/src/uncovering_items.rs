//! The top-level items of a file (a test, an api, an action; a load file is one scenario), by where they sit,
//! so `vc check --fix` can tell an error in an item that already had one (D973).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use vc_diagnostics::Diagnostics;
use vc_model::{SourceFileId, SourceFiles, SourcePath};
use vc_parser::{Node, Syntax};

/// The items of one file: the key of the top-level list, the item's index in it and its bytes.
pub(crate) type Ranges = Vec<(String, usize, Range<usize>)>;

/// An item: the file's path, the key of its list and its index in the list.
pub(crate) type Item = (String, String, usize);

/// The items of the file at `path` whose text is `text`; none when it does not parse.
pub(crate) fn ranges(path: &str, text: &str) -> Ranges {
    let Ok(path) = SourcePath::new(path) else { return Vec::new() };
    let (root, _) = vc_parser::parse(SourceFileId::new(0), Syntax::of(&path), text);
    let Some(root) = root else { return Vec::new() };
    if path.file_name().contains(".load.") {
        return vec![(String::new(), 0, bytes(&root))];
    }
    root.entries()
        .iter()
        .flat_map(|entry| {
            let key = entry.key.as_str();
            entry.value.items().iter().enumerate().map(move |(at, item)| (key.to_owned(), at, bytes(item)))
        })
        .collect()
}

fn bytes(item: &Node) -> Range<usize> {
    item.span.start.offset..item.span.end.offset
}

/// The list and index of the item of `ranges` that holds the byte `offset`.
pub(crate) fn locate(ranges: &Ranges, offset: usize) -> Option<(&str, usize)> {
    let held = |at: &Range<usize>| at.start <= offset && offset < at.end.max(at.start + 1);
    ranges.iter().find(|(_, _, at)| held(at)).map(|(key, index, _)| (key.as_str(), *index))
}

/// The items that hold an error in `before`, and the ranges of the files they are in.
pub(crate) fn broken(before: &Diagnostics, files: &SourceFiles) -> (BTreeSet<Item>, BTreeMap<String, Ranges>) {
    let (mut items, mut by_file) = (BTreeSet::new(), BTreeMap::new());
    for error in before.iter().filter(|d| d.is_error()) {
        let Some(file) = files.get(error.primary.span.file) else { continue };
        let path = file.path.to_string();
        let held = by_file.entry(path.clone()).or_insert_with(|| ranges(&path, &file.text));
        if let Some((key, index)) = locate(held, error.primary.span.start.offset) {
            items.insert((path, key.to_owned(), index));
        }
    }
    (items, by_file)
}
