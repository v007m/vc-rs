//! The link memo (D333): what the last clean compile produced, under everything it read besides
//! the files, so a compile of the same files and the same world does not parse or link again.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vc_diagnostics::Diagnostics;
use vc_model::{Program, SourceFiles, SourcePath, SourceSpan};

use super::{Rounds, encode, read_all};
use crate::link::{DataWanted, Dated, Looked};
use crate::{CompileInput, PluginFormatInput, PluginScorerInput, PluginTypeInput};

/// What a compile reads besides its files: what its date checks read of today and what its link
/// looked up and scanned among the project's other files (D1764, D1765), then the secret schema,
/// the files that may hold callbacks and the api types, scorers and formats plugins add. A
/// compile fits the key when each recorded read answers the same and the rest is equal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkKey {
    dated: Dated,
    assets: Option<Looked>,
    given: Given,
}

/// What a compile is given besides its files and does not read piece by piece: compared whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Given {
    schema: Option<(String, [u8; 32])>,
    #[serde(default)]
    callback_files: Vec<String>,
    #[serde(default)]
    plugin_types: Vec<AddedType>,
    #[serde(default)]
    plugin_scorers: Vec<AddedScorer>,
    #[serde(default)]
    plugin_formats: Vec<AddedFormat>,
}

/// An api type a plugin adds, as the memo tells one from another: its name, its plugin, its
/// state, the hash of its schema and the secrets its plugin is granted.
type AddedType = (String, String, String, Option<[u8; 32]>, Vec<String>);

/// A scorer a plugin adds, as the memo tells one from another: its name, its plugin, its state,
/// what it scores and the hash of its schema (D1399).
type AddedScorer = (String, String, String, String, Option<[u8; 32]>);

/// A response format a plugin adds, as the memo tells one from another: its name, its plugin and
/// its state (D1431).
type AddedFormat = (String, String, String);

impl LinkKey {
    /// The key of a compile of `input` whose link read `assets` (`None` when they were not
    /// listed) and `dated` (D1764).
    pub fn of(input: &CompileInput, (assets, dated): (Option<Looked>, Dated)) -> Self {
        Self { dated, assets, given: Given::of(input) }
    }

    /// Whether a compile of `input` reads what this key's compile read: each recorded read
    /// answers the same, and the rest of what it is given is equal.
    #[must_use]
    pub fn fits(&self, input: &CompileInput) -> bool {
        let assets = match (&self.assets, &input.assets) {
            (None, None) => true,
            (Some(looked), Some(paths)) => looked.holds(paths),
            _ => false,
        };
        assets && self.dated.holds(input.today) && self.given == Given::of(input)
    }
}

impl Given {
    fn of(input: &CompileInput) -> Self {
        let paths = |paths: &BTreeSet<SourcePath>| paths.iter().map(|path| path.as_str().to_owned()).collect();
        let schema = input.secret_schema.as_ref();
        Self {
            schema: schema.map(|schema| (schema.path.as_str().to_owned(), *schema.hash.as_bytes())),
            callback_files: paths(&input.callback_files),
            plugin_types: input.plugin_types.iter().map(added).collect(),
            plugin_scorers: input.plugin_scorers.iter().map(scorer).collect(),
            plugin_formats: input.plugin_formats.iter().map(format).collect(),
        }
    }
}

/// The memo's view of the type `name` adds.
fn added((name, added): (&String, &PluginTypeInput)) -> AddedType {
    let state = added.state.reason().to_owned();
    (name.clone(), added.plugin.clone(), state, added.schema.as_ref().map(hashed), added.secrets.clone())
}

/// The memo's view of the scorer `name`.
fn scorer((name, added): (&String, &PluginScorerInput)) -> AddedScorer {
    let (state, of) = (added.state.reason().to_owned(), added.of.word().to_owned());
    (name.clone(), added.plugin.clone(), state, of, added.schema.as_ref().map(hashed))
}

/// The memo's view of the format `name`.
fn format((name, added): (&String, &PluginFormatInput)) -> AddedFormat {
    (name.clone(), added.plugin.clone(), added.state.reason().to_owned())
}

/// The hash of a plugin's schema, as its text.
fn hashed(schema: &serde_json::Value) -> [u8; 32] {
    *blake3::hash(schema.to_string().as_bytes()).as_bytes()
}

/// What a clean compile gives back besides its files and cache.
#[derive(Clone, Debug)]
pub struct Replay {
    /// The program.
    pub program: Arc<Program>,
    /// Every diagnostic, the files' own first, in the order the compile found them.
    pub diagnostics: Diagnostics,
    /// The data files it named that it was not given.
    pub data_wanted: Vec<DataWanted>,
    /// The hook files it named that it was not given.
    pub hooks_wanted: Vec<SourcePath>,
    /// Where the config writes a client key or passphrase as text, for diagnostics added later.
    pub secrets: Vec<SourceSpan>,
}

/// The output of the compile that `key` describes.
#[derive(Clone, Debug)]
pub struct Memo {
    /// What the compile read besides its files.
    pub key: LinkKey,
    output: Output,
    /// The rounds of the compile loop that settled on this compile, when one did (D1763).
    rounds: Option<Arc<Rounds>>,
}

#[derive(Clone, Debug)]
enum Output {
    /// Made by a compile in this process.
    Made(Arc<Replay>),
    /// Read back from a blob; decoded only on a hit.
    Bytes(Arc<[u8]>),
}

/// A [`Replay`] as the blob holds it; the program without its files, the diagnostics as JSON.
#[derive(Serialize)]
struct Out<'r> {
    program: &'r Program,
    diagnostics: String,
    data_wanted: Vec<(&'r str, Option<&'r str>)>,
    hooks_wanted: Vec<&'r str>,
    secrets: &'r [SourceSpan],
}

/// [`Out`], read back.
#[derive(Deserialize)]
struct In {
    program: Program,
    diagnostics: String,
    data_wanted: Vec<(String, Option<String>)>,
    hooks_wanted: Vec<String>,
    secrets: Vec<SourceSpan>,
}

impl Memo {
    /// The memo of a compile in this process.
    pub fn made(key: LinkKey, replay: Replay) -> Self {
        Self { key, output: Output::Made(Arc::new(replay)), rounds: None }
    }

    /// The memo a blob holds, as `bytes`.
    pub fn read(key: LinkKey, bytes: &[u8]) -> Self {
        Self { key, output: Output::Bytes(Arc::from(bytes)), rounds: None }
    }

    /// The memo, holding `rounds`, the loop that settled on it.
    #[must_use]
    pub fn settled(self, rounds: Rounds) -> Self {
        self.settled_by(Some(rounds))
    }

    /// The memo, holding `rounds` when there are any.
    #[must_use]
    pub fn settled_by(self, rounds: Option<Rounds>) -> Self {
        Self { rounds: rounds.map(Arc::new), ..self }
    }

    /// The rounds of the loop that settled on it, when one did.
    #[must_use]
    pub fn rounds(&self) -> Option<&Rounds> {
        self.rounds.as_deref()
    }

    /// The output again, its program holding `files`; `None` when the bytes do not read back.
    /// A memo made in this process already holds them: the cache matched each one by path,
    /// number and content hash, which is the blake3 hash of the file's bytes, so they are not
    /// compared again.
    pub fn replay(&self, files: &SourceFiles) -> Option<Replay> {
        match &self.output {
            Output::Made(made) => Some(Replay::clone(made)),
            Output::Bytes(bytes) => decode(bytes, files),
        }
    }

    /// The output as bytes, or `None` when it cannot be stored.
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        let made = match &self.output {
            Output::Made(made) => made,
            Output::Bytes(bytes) => return Some(bytes.to_vec()),
        };
        let out = Out {
            program: &made.program,
            diagnostics: serde_json::to_string(&made.diagnostics).ok()?,
            data_wanted: made
                .data_wanted
                .iter()
                .map(|data| (data.path.as_str(), data.root.as_ref().map(SourcePath::as_str)))
                .collect(),
            hooks_wanted: made.hooks_wanted.iter().map(SourcePath::as_str).collect(),
            secrets: &made.secrets,
        };
        encode(&out)
    }
}

fn decode(bytes: &[u8], files: &SourceFiles) -> Option<Replay> {
    let read: In = read_all(bytes)?;
    let mut program = read.program;
    program.files = files.clone();
    let data = read.data_wanted.into_iter().map(|(path, root)| {
        let root = root.map(|root| SourcePath::data(&root)).transpose().ok()?;
        Some(DataWanted { path: SourcePath::data(&path).ok()?, root })
    });
    let hooks = read.hooks_wanted.iter().map(|path| SourcePath::data(path).ok());
    Some(Replay {
        program: Arc::new(program),
        diagnostics: serde_json::from_str(&read.diagnostics).ok()?,
        data_wanted: data.collect::<Option<_>>()?,
        hooks_wanted: hooks.collect::<Option<_>>()?,
        secrets: read.secrets,
    })
}

#[cfg(test)]
#[path = "memo_tests.rs"]
mod tests;
