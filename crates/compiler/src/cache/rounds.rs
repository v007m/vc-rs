//! The rounds of a settled compile loop (D1763): the files its first compile was given, and for
//! each round the key of the compile that wanted files, the files it wanted and what reading them
//! gave. A loop that starts from the same files in a world each round's key fits knows each
//! round's wanted files without compiling, while reading them gives the same files again.

use serde::{Deserialize, Serialize};
use vc_model::{SourceFile, SourcePath};

use super::LinkKey;
use crate::{CompileInput, Wanted};

/// A settled loop's rounds, from the files of its first compile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rounds {
    /// The digest of the first compile's files.
    start: [u8; 32],
    rounds: Vec<Round>,
}

/// One round: the key of the compile that wanted files, the files it wanted, as paths and the
/// roots they must stay under, and the digest of the files reading them gave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    key: LinkKey,
    wanted: Vec<(String, Option<String>)>,
    read: [u8; 32],
}

impl Rounds {
    /// No rounds yet, of a loop whose first compile is given `files`.
    #[must_use]
    pub fn new(files: &[SourceFile]) -> Self {
        Self { start: digest(files), rounds: Vec::new() }
    }

    /// The rounds, when they start from the files `fresh` starts from.
    #[must_use]
    pub fn following(&self, fresh: &Self) -> Option<&[Round]> {
        (self.start == fresh.start).then_some(self.rounds.as_slice())
    }

    /// The rounds with `round` after them.
    pub fn push(&mut self, round: Round) {
        self.rounds.push(round);
    }

    /// How many rounds there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.rounds.len()
    }
}

impl Round {
    /// The round in which the compile `key` describes wanted `wanted`, and reading them gave `read`.
    #[must_use]
    pub fn new(key: LinkKey, wanted: &[Wanted], read: &[SourceFile]) -> Self {
        let text = |path: &SourcePath| path.as_str().to_owned();
        let wanted = wanted.iter().map(|(path, root)| (text(path), root.as_ref().map(text))).collect();
        Self { key, wanted, read: digest(read) }
    }

    /// The files this round wanted, when a compile of `input` would want them: its key fits.
    #[must_use]
    pub fn wanted(&self, input: &CompileInput) -> Option<Vec<Wanted>> {
        if !self.key.fits(input) {
            return None;
        }
        self.names()
    }

    /// The files this round wanted, as written; `None` when one is no data path.
    #[must_use]
    pub fn names(&self) -> Option<Vec<Wanted>> {
        let path = |text: &String| SourcePath::data(text);
        let wanted = self.wanted.iter().map(|(at, root)| Ok((path(at)?, root.as_ref().map(path).transpose()?)));
        wanted.collect::<Result<_, vc_model::ModelError>>().ok()
    }

    /// Whether reading this round's files gave `read` again.
    #[must_use]
    pub fn read_again(&self, read: &[SourceFile]) -> bool {
        self.read == digest(read)
    }

    /// The key of the compile that wanted this round's files.
    #[must_use]
    pub const fn key(&self) -> &LinkKey {
        &self.key
    }
}

/// The digest of `files`: of each one's path and content hash, in path order.
fn digest(files: &[SourceFile]) -> [u8; 32] {
    let mut pairs: Vec<(&str, &[u8; 32])> =
        files.iter().map(|file| (file.path.as_str(), file.hash.as_bytes())).collect();
    pairs.sort_unstable();
    let mut hasher = blake3::Hasher::new();
    for (path, hash) in pairs {
        hasher.update(path.as_bytes());
        hasher.update(&[0]);
        hasher.update(hash);
    }
    *hasher.finalize().as_bytes()
}

#[cfg(test)]
#[path = "rounds_tests.rs"]
mod tests;
