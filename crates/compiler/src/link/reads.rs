//! What the link reads besides its files, recorded as it reads (#109, D1764): the project's other
//! paths, through [`Listing`], and today's date, through [`Today`]. The link memo is keyed on
//! these records, so it misses only when one of the reads would answer differently.
#![expect(
    clippy::disallowed_types,
    reason = "one compile's own record of what its link read: made, filled and taken on one thread, never shared"
)]

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use vc_model::{Date, SourcePath};

/// The paths a link looked up and scanned, with what each gave.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Looked {
    /// Each path looked up, and whether it was listed.
    found: BTreeMap<String, bool>,
    /// Each folder prefix scanned, and the paths under it.
    under: BTreeMap<String, Vec<String>>,
    /// Every path, when the link read them all.
    every: Option<Vec<String>>,
}

impl Looked {
    /// Whether `paths` give every lookup and scan the answer it gave.
    #[must_use]
    pub fn holds(&self, paths: &BTreeSet<SourcePath>) -> bool {
        let listing = Listing::new(paths);
        let found = self.found.iter().all(|(path, was)| listing.has(path) == *was);
        let under = self.under.iter().all(|(prefix, was)| texts(&listing.scan(prefix)) == *was);
        let every = self.every.as_ref().is_none_or(|was| texts(&listing.paths) == *was);
        found && under && every
    }
}

/// The project's other files, as the link reads them: each read is recorded in a [`Looked`].
#[derive(Debug)]
pub struct Listing<'a> {
    /// The paths, in order.
    paths: Vec<&'a str>,
    looked: RefCell<Looked>,
}

impl<'a> Listing<'a> {
    /// `paths`, with nothing read yet.
    #[must_use]
    pub fn new(paths: &'a BTreeSet<SourcePath>) -> Self {
        Self { paths: paths.iter().map(SourcePath::as_str).collect(), looked: RefCell::new(Looked::default()) }
    }

    /// Whether `path` is listed.
    pub fn contains(&self, path: &str) -> bool {
        let listed = self.has(path);
        let _: Option<bool> = self.looked.borrow_mut().found.insert(path.to_owned(), listed);
        listed
    }

    /// The listed paths that start with `prefix`, in path order.
    pub fn under(&self, prefix: &str) -> Vec<&'a str> {
        let found = self.scan(prefix);
        drop(self.looked.borrow_mut().under.insert(prefix.to_owned(), texts(&found)));
        found
    }

    /// Every listed path, in path order.
    pub fn every(&self) -> Vec<&'a str> {
        self.looked.borrow_mut().every = Some(texts(&self.paths));
        self.paths.clone()
    }

    /// What was read.
    #[must_use]
    pub fn looked(self) -> Looked {
        self.looked.into_inner()
    }

    fn has(&self, path: &str) -> bool {
        self.paths.binary_search(&path).is_ok()
    }

    fn scan(&self, prefix: &str) -> Vec<&'a str> {
        let from = self.paths.partition_point(|path| *path < prefix);
        let rest = self.paths.get(from..).unwrap_or_default().iter();
        rest.take_while(|path| path.starts_with(prefix)).copied().collect()
    }
}

/// The paths as owned text.
fn texts(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| (*path).to_owned()).collect()
}

/// What the link's date checks read of today: nothing, or that every date it compared was not
/// before today, or that one was, which the output then names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dated {
    /// No date was compared.
    #[default]
    Unread,
    /// Nothing had expired: the same holds with no date, or one not after this, the earliest compared.
    Until(Date),
    /// Something had expired on this day, which its diagnostic names: the same holds on it only.
    On(Date),
}

impl Dated {
    /// Whether the date checks read the same with `today`.
    #[must_use]
    pub fn holds(self, today: Option<Date>) -> bool {
        match self {
            Self::Unread => true,
            Self::Until(last) => today.is_none_or(|today| today <= last),
            Self::On(day) => today == Some(day),
        }
    }
}

/// Today's date, when the caller knows it, as the link's date checks read it.
#[derive(Debug)]
pub struct Today {
    date: Option<Date>,
    dated: Cell<Dated>,
}

impl Today {
    /// `date`, with no check made yet.
    #[must_use]
    pub const fn new(date: Option<Date>) -> Self {
        Self { date, dated: Cell::new(Dated::Unread) }
    }

    /// Today, when it is after `last`: what was dated `last` has expired.
    pub fn after(&self, last: Date) -> Option<Date> {
        let expired = self.date.filter(|today| *today > last);
        let dated = match (expired, self.dated.get()) {
            (Some(today), _) => Dated::On(today),
            (None, on @ Dated::On(_)) => on,
            (None, Dated::Until(earliest)) => Dated::Until(earliest.min(last)),
            (None, Dated::Unread) => Dated::Until(last),
        };
        self.dated.set(dated);
        expired
    }

    /// What the checks read.
    #[must_use]
    pub const fn dated(&self) -> Dated {
        self.dated.get()
    }
}

#[cfg(test)]
#[path = "reads_tests.rs"]
mod tests;
