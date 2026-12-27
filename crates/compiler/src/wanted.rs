//! The compile loop (D172, D173): a compile names the data and hook files it was not given; the
//! caller reads them and the loop compiles again, until no file it has not asked for is wanted.
//! Pure: the reading is the closure the caller passes, so the engine reads the disk and the
//! docs playground its in-memory project through the same loop.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use vc_model::{SourceFile, SourcePath};

use crate::cache::{LinkKey, Round, Rounds};
use crate::compile::keyed;
use crate::link::{allowed_roots, root_of};
use crate::{CompileInput, Compiled};

/// How many times wanted files are read and compiled again; a hook's import chain is read one
/// level per round.
const ROUNDS: usize = 8;

/// A file a compile wants: its path, and the `datasets.allowRoots` folder it must stay under
/// when it is outside the project (`None` for a file inside it).
pub type Wanted = (SourcePath, Option<SourcePath>);

/// What reading wanted files gave: the files read, and a problem for each one that could not be.
pub type WantedRead<P> = (Vec<SourceFile>, Vec<P>);

/// A settled compile, and the problems of the files that could not be read.
pub type Settled<P> = (Compiled, Vec<P>);

/// Why the loop stopped without a settled compile.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WantedError<E> {
    /// The reader failed outright.
    Read(E),
    /// The last compile still wants these files after every round.
    TooDeep(Vec<SourcePath>),
}

impl<E> WantedError<E> {
    /// The reader's error, or `too_deep` given the message for files still wanted.
    pub fn into_error(self, too_deep: impl FnOnce(String) -> E) -> E {
        match self {
            Self::Read(error) => error,
            Self::TooDeep(_) => too_deep(self.too_deep_message()),
        }
    }

    fn too_deep_message(&self) -> String {
        let Self::TooDeep(left) = self else { return String::new() };
        let paths: Vec<&str> = left.iter().map(SourcePath::as_str).collect();
        format!(
            "the project still names files after {ROUNDS} rounds of reading them: {}; a hook's imports may be nested too deep",
            paths.join(", ")
        )
    }
}

impl<E: fmt::Display> fmt::Display for WantedError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => error.fmt(formatter),
            Self::TooDeep(_) => formatter.write_str(&self.too_deep_message()),
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for WantedError<E> {}

/// The compile input as files are read into it, and the rounds read so far; none until the
/// first is read, so a loop that reads nothing records nothing.
struct Reading<P> {
    input: CompileInput,
    asked: BTreeSet<SourcePath>,
    problems: Vec<P>,
    rounds: Option<Rounds>,
}

impl<P> Reading<P> {
    const fn new(input: CompileInput) -> Self {
        Self { input, asked: BTreeSet::new(), problems: Vec::new(), rounds: None }
    }

    /// How many rounds were read.
    fn read(&self) -> usize {
        self.rounds.as_ref().map_or(0, Rounds::len)
    }

    /// The files `compiled` wants that have not been asked for yet, in path order, leaving out
    /// any a compile of these files could not want (D1772): `compiled` may be a memo's.
    fn fresh(&self, compiled: &Compiled) -> Vec<Wanted> {
        let data = compiled.data_wanted.iter().map(|data| (&data.path, data.root.as_ref()));
        let hooks = compiled.hooks_wanted.iter().map(|path| (path, None));
        let wanted: BTreeMap<&SourcePath, Option<&SourcePath>> = hooks.chain(data).collect();
        let fresh = wanted.into_iter().filter(|(path, _)| !self.asked.contains(*path));
        let fresh: Vec<Wanted> = fresh.map(|(path, root)| (path.clone(), root.cloned())).collect();
        if fresh.is_empty() {
            return fresh;
        }
        let roots = allowed_roots(&self.input.files);
        fresh.into_iter().filter(|wanted| permitted(wanted, &roots)).collect()
    }

    /// Adds what reading `wanted`, which the compile `key` describes wanted, found, as a round.
    fn add(&mut self, (key, wanted): (LinkKey, Vec<Wanted>), (files, problems): WantedRead<P>) {
        let rounds = self.rounds.get_or_insert_with(|| Rounds::new(&self.input.files));
        rounds.push(Round::new(key, &wanted, &files));
        self.asked.extend(wanted.into_iter().map(|(path, _)| path));
        self.input.files.extend(files);
        self.problems.extend(problems);
    }

    /// The first compile to make: after the rounds the cache recorded for a loop from these files,
    /// each read again in place of a compile while its key fits and reading gives what it gave
    /// (D1763). With none, the compile of the files as given.
    fn start<E>(
        &mut self,
        read: &mut impl FnMut(&[Wanted]) -> Result<WantedRead<P>, E>,
    ) -> Result<(Compiled, LinkKey), WantedError<E>> {
        let Some(recorded) = self.input.previous.rounds() else { return Ok(keyed(self.input.clone())) };
        let fresh = Rounds::new(&self.input.files);
        let recorded = recorded.following(&fresh).map(<[Round]>::to_vec).unwrap_or_default();
        let recorded = trusted(recorded, &self.input.files);
        self.rounds = Some(fresh);
        for round in recorded {
            let Some(wanted) = round.wanted(&self.input) else { break };
            let found = read(&wanted).map_err(WantedError::Read)?;
            let same = round.read_again(&found.0);
            self.add((round.key().clone(), wanted), found);
            if !same {
                break;
            }
        }
        Ok(keyed(self.input.clone()))
    }

    /// The loop's result: `compiled`, its memo holding the rounds that settled on it.
    fn settled(self, mut compiled: Compiled) -> Settled<P> {
        if let Some(rounds) = self.rounds {
            compiled.cache = compiled.cache.settled(rounds);
        }
        (compiled, self.problems)
    }
}

/// `recorded`, the rounds a cache holds, when a loop could have made them: no more than
/// [`ROUNDS`] (D1775), and every file they name one a compile of `files` could want; none
/// otherwise, so a cache written by anyone but a compile reads nothing (D1772).
fn trusted(recorded: Vec<Round>, files: &[SourceFile]) -> Vec<Round> {
    if recorded.len() > ROUNDS {
        return Vec::new();
    }
    if recorded.is_empty() {
        return recorded;
    }
    let roots = allowed_roots(files);
    let wanted = |round: &Round| round.names().is_some_and(|names| names.iter().all(|name| permitted(name, &roots)));
    if recorded.iter().all(wanted) { recorded } else { Vec::new() }
}

/// Whether a compile whose config allows `roots` could want `wanted`: a path inside the project
/// with no root, or one outside it with the root V1012 finds for it.
fn permitted((path, root): &Wanted, roots: &[SourcePath]) -> bool {
    *root == root_of(path, roots) && (root.is_some() || !path.is_outside())
}

/// Compiles `input`, then has `read` read each file the compile wanted and compiles again.
///
/// It runs for at most eight rounds. A file asked for once is not asked for again, so one that
/// cannot be read ends the loop and comes back as one of the problems, next to the last compile.
/// The rounds are kept with the last compile's memo, so the next loop from the same files reads
/// them without compiling each (D1763).
///
/// # Errors
///
/// [`WantedError::Read`] when `read` fails, and [`WantedError::TooDeep`] when the last compile
/// still wants files no round has asked for.
pub fn compile_wanted<P, E>(
    input: CompileInput,
    mut read: impl FnMut(&[Wanted]) -> Result<WantedRead<P>, E>,
) -> Result<Settled<P>, WantedError<E>> {
    let mut reading = Reading::new(input);
    let (mut compiled, mut key) = reading.start(&mut read)?;
    while reading.read() < ROUNDS {
        let wanted = reading.fresh(&compiled);
        if wanted.is_empty() {
            return Ok(reading.settled(compiled));
        }
        let found = read(&wanted).map_err(WantedError::Read)?;
        reading.add((key, wanted), found);
        reading.input.previous = compiled.cache;
        (compiled, key) = keyed(reading.input.clone());
    }
    let left = reading.fresh(&compiled);
    if left.is_empty() {
        Ok(reading.settled(compiled))
    } else {
        Err(WantedError::TooDeep(left.into_iter().map(|(path, _)| path).collect()))
    }
}

#[cfg(test)]
#[path = "wanted_tests.rs"]
mod tests;
