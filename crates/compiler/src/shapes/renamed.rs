//! Old spellings a shape still reads (V1019): the migration pass rewrites them to the new one.

use vc_parser::{Entry, Node};

use super::Shape;

/// A value rewrite: the entries to write in place of the old one, as `(key, YAML value)` pairs,
/// or `None` when the value is already the new spelling. An empty list removes the entry; two or
/// more split it.
pub type RewriteFn = fn(&Node) -> Option<Written>;

/// Where a value rewrite is reported and what it says there, for a change inside the value: the span of the
/// old key and the message, or `None` to report at the entry.
pub type FocusFn = fn(&Node) -> Option<(vc_model::SourceSpan, String)>;

/// The entries of a value that move to a key the author has already written, so the move is by hand:
/// the span of each old key and the new place, as `limits.concurrency`.
pub type HandFn = fn(&Node) -> Vec<(vc_model::SourceSpan, String)>;

/// Entries to write: `(key, YAML value)` pairs.
pub type Written = Vec<(String, String)>;

/// A rewrite that reads the map's other entries too: `call` and `approve` become one `call` map.
pub type FoldFn = fn(&[Entry]) -> Option<Folded>;

/// What a [`FoldFn`] writes.
#[derive(Clone, Debug)]
pub struct Folded {
    /// The entries to write in place of the old one.
    pub written: Written,
    /// The keys of the map's other entries the rewrite takes in, which are removed.
    pub gone: &'static [&'static str],
    /// Whether the fix is certain; a guess is a suggested fix.
    pub certain: bool,
}

/// What an old key becomes.
#[derive(Clone, Copy, Debug)]
pub enum Renamed {
    /// The same value under another key of the same map.
    Key(&'static str),
    /// The same value at `path` below the map the key is in: `&["body", "size"]`.
    Path(&'static [&'static str]),
    /// The entry the function returns, for a value that changes with the key (an inversion, a split).
    Value(RewriteFn),
    /// As [`Renamed::Value`], and when the entries it writes are already written by the author the
    /// second function names what moves, and each is reported with no fix.
    Moved(RewriteFn, HandFn),
    /// As [`Renamed::Value`], reported at the key inside the value that the function names.
    ValueAt(RewriteFn, FocusFn),
    /// As [`Renamed::Path`], only when the map also writes the key `.0` (`headers` beside `steps`).
    /// The function gives the text the fix writes, one flow map under the group's key, so siblings
    /// that move into the same map fold into one fix; the tree keeps the entry itself.
    PathBeside(&'static str, &'static [&'static str], RewriteFn),
    /// As [`Renamed::Value`], from the whole map: the entry and the siblings the function names are
    /// written as the entries it returns, and the fix is suggested unless the function says it is certain.
    Fold(FoldFn),
    /// The entry is dropped; the text says why, for the fix's help.
    Removed(&'static str),
    /// An enum word of the key's value: `(old, new)`. The key stays.
    Word(&'static str, &'static str),
}

/// One old spelling of a shape's key.
#[derive(Clone, Copy, Debug)]
pub struct Rename {
    /// The key as written before; for [`Renamed::Value`] and [`Renamed::Word`] it may be the current key.
    pub old: &'static str,
    /// What it becomes.
    pub to: Renamed,
}

/// The old key `old`, now `to`. `_decision` (`D853`) is the record at the call site; a help never
/// names it (D942).
#[must_use]
pub const fn renamed(old: &'static str, to: Renamed, _decision: &'static str) -> Rename {
    Rename { old, to }
}

/// The enum word `old` of `key`, now `new`, by `decision`: `renamed_value("mode", ("quick", "fast"), "D1")`.
#[must_use]
pub const fn renamed_value(
    key: &'static str,
    (old, new): (&'static str, &'static str),
    _decision: &'static str,
) -> Rename {
    Rename { old: key, to: Renamed::Word(old, new) }
}

impl Shape {
    /// The old spellings of its keys, as `&[renamed("keep", Renamed::Key("cleanup"), "D857")]`.
    #[must_use]
    pub const fn renamed(mut self, renames: &'static [Rename]) -> Self {
        self.renames = renames;
        self
    }

    /// Every old spelling, own first, then each mixin's.
    pub fn all_renames(&self) -> impl Iterator<Item = &'static Rename> + use<'_> {
        self.renames.iter().chain(self.mixins.iter().flat_map(|mixin| mixin().renames.iter()))
    }
}
