//! Old spellings a shape still reads (V1019): the migration pass rewrites them to the new one.

use vc_parser::Node;

use super::Shape;

/// A value rewrite: the entries to write in place of the old one, as `(key, YAML value)` pairs,
/// or `None` when the value is already the new spelling. An empty list removes the entry; two or
/// more split it.
pub type RewriteFn = fn(&Node) -> Option<Written>;

/// Entries to write: `(key, YAML value)` pairs.
pub type Written = Vec<(String, String)>;

/// What an old key becomes.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(test), expect(dead_code, reason = "the first package that declares a rename uses it; it drops this"))]
pub enum Renamed {
    /// The same value under another key of the same map.
    Key(&'static str),
    /// The same value at `path` below the map the key is in: `&["body", "size"]`.
    Path(&'static [&'static str]),
    /// The entry the function returns, for a value that changes with the key (an inversion, a split).
    Value(RewriteFn),
    /// The entry is dropped.
    Removed,
    /// An enum word of the key's value: `(old, new)`. The key stays.
    Word(&'static str, &'static str),
}

/// One old spelling of a shape's key, with the decision that changed it.
#[derive(Clone, Copy, Debug)]
pub struct Rename {
    /// The key as written before; for [`Renamed::Value`] and [`Renamed::Word`] it may be the current key.
    pub old: &'static str,
    /// What it becomes.
    pub to: Renamed,
    /// The decision, `D853`, named in the diagnostic's help.
    pub decision: &'static str,
}

/// The old key `old`, now `to`, by `decision`.
#[must_use]
#[cfg_attr(not(test), expect(dead_code, reason = "the first package that declares a rename uses it; it drops this"))]
pub const fn renamed(old: &'static str, to: Renamed, decision: &'static str) -> Rename {
    Rename { old, to, decision }
}

/// The enum word `old` of `key`, now `new`, by `decision`: `renamed_value("mode", ("quick", "fast"), "D1")`.
#[must_use]
#[cfg_attr(not(test), expect(dead_code, reason = "the first package that declares a rename uses it; it drops this"))]
pub const fn renamed_value(
    key: &'static str,
    (old, new): (&'static str, &'static str),
    decision: &'static str,
) -> Rename {
    Rename { old: key, to: Renamed::Word(old, new), decision }
}

impl Shape {
    /// The old spellings of its keys, as `&[renamed("keep", Renamed::Key("cleanup"), "D857")]`.
    #[must_use]
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the first package that declares a rename uses it; it drops this")
    )]
    pub const fn renamed(mut self, renames: &'static [Rename]) -> Self {
        self.renames = renames;
        self
    }

    /// Every old spelling, own first, then each mixin's.
    pub fn all_renames(&self) -> impl Iterator<Item = &'static Rename> + use<'_> {
        self.renames.iter().chain(self.mixins.iter().flat_map(|mixin| mixin().renames.iter()))
    }
}
