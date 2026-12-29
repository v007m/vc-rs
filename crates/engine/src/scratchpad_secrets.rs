//! The Scratch Pad's secrets (D1688, D1704): each value is one OS keychain entry under
//! [`SCRATCHPAD_SERVICE`], its account the secret's name, and the Scratch Pad's `.env.schema`
//! declares the names, so its files hold only `${secret.NAME}`. Values go in and never come back.

use std::sync::Arc;

use vc_adapter_secrets::SCRATCHPAD_SERVICE;
use vc_interfaces::{Keychain, Secret};
use vc_model::{DEFAULT_SECRETS_SCHEMA, schema_names, template_reads};
use vc_parser::{Node, Value};

use crate::authoring::Authoring;
use crate::edit::{Changes, FileChange, declaring, internal};
use crate::{Engine, EngineError};

/// The longest secret name the Scratch Pad keeps.
const NAME_LIMIT: usize = 128;
/// How long a value lasts on Linux, whose kernel keyring forgets it at a restart (D1755).
const SESSION_ONLY: &str =
    "on Linux the kernel keyring keeps a value for the login session only: after a restart, store it again";

/// A Scratch Pad secret, by name: never its value.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScratchSecret {
    pub name: String,
    /// Whether the keychain holds a value for it.
    pub stored: bool,
}

/// What a removal did: the values are gone from the keychain for every name; `kept` are still
/// declared because a saved request uses them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SecretsRemoved {
    pub removed: Vec<String>,
    pub kept: Vec<String>,
}

impl Engine {
    /// The secrets the Scratch Pad declares, each with whether the keychain holds its value.
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] outside the Scratch Pad or with no keychain, or when the
    /// keychain fails.
    pub fn scratchpad_secrets(&self) -> Result<Vec<ScratchSecret>, EngineError> {
        let keychain = self.scratch_keychain()?;
        let names = self.declared_names()?;
        let stored = |name: &String| keychain.get(SCRATCHPAD_SERVICE, name).map(|value| value.is_some());
        names
            .iter()
            .map(|name| {
                Ok(ScratchSecret { name: name.clone(), stored: stored(name).map_err(|error| keychain_error(&error))? })
            })
            .collect()
    }

    /// Declares `name` in the Scratch Pad's `.env.schema`, then stores `value` as the secret
    /// `name` in the keychain, replacing any value it had: a name that cannot be declared never
    /// leaves a value no list shows, and a value the keychain refuses leaves the name shown as
    /// missing (D1788).
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] outside the Scratch Pad, for a name that is not an identifier, a
    /// blank value, no keychain or a keychain failure; [`EngineError::Sources`] when the schema
    /// cannot be written.
    pub fn set_scratchpad_secret(&self, name: &str, value: String) -> Result<(), EngineError> {
        let keychain = self.scratch_keychain()?;
        checked_name(name)?;
        if value.trim().is_empty() {
            return Err(setting("a secret's value cannot be blank", "type the value, or remove the secret"));
        }
        let found = self.secrets_schema()?;
        let fresh = found.is_none();
        let schema = match found {
            Some(schema) => schema,
            None => empty_schema()?,
        };
        if let Some((mut change, _)) = declaring(&schema, &[name]) {
            if fresh {
                change.before = None;
            }
            self.write_each(&Changes { files: vec![change], titles: Vec::new() }, false)?;
        }
        keychain.set(SCRATCHPAD_SERVICE, name, &Secret::new(value)).map_err(|error| keychain_error(&error))
    }

    /// Deletes each of `names` from the keychain, then its declaration, unless a Scratch Pad
    /// file still reads it as `${secret.NAME}` (D1760), whatever else in the Scratch Pad is broken.
    /// Every name is checked before the first is deleted, so a bad one deletes nothing (D1789).
    ///
    /// # Errors
    ///
    /// As [`Engine::set_scratchpad_secret`]; [`EngineError::Edit`] when the compile guard refuses
    /// to take out a declaration no file reads, saying the value is gone and why the name stays.
    pub fn remove_scratchpad_secrets(&self, names: &[String]) -> Result<SecretsRemoved, EngineError> {
        let keychain = self.scratch_keychain()?;
        names.iter().try_for_each(|name| checked_name(name))?;
        let mut done = SecretsRemoved::default();
        for name in names {
            keychain.delete(SCRATCHPAD_SERVICE, name).map_err(|error| partial(&done, keychain_error(&error)))?;
            let gone = self.undeclared(name).map_err(|error| partial(&done, error))?;
            if gone { done.removed.push(name.clone()) } else { done.kept.push(name.clone()) }
        }
        Ok(done)
    }

    /// How long a stored value lasts when the OS keychain forgets values on its own: on Linux,
    /// the login session (D1755); none elsewhere, where a value stays until it is removed.
    #[must_use]
    pub fn scratchpad_secrets_lifetime(&self) -> Option<&'static str> {
        lifetime(std::env::consts::OS)
    }

    /// The keychain, in the Scratch Pad only.
    fn scratch_keychain(&self) -> Result<Arc<dyn Keychain>, EngineError> {
        if !self.is_scratchpad() {
            let help = "a project's secrets live in its provider (`.env`, the environment or Varlock)";
            return Err(setting("only the Scratch Pad keeps secrets in the OS keychain", help));
        }
        self.keychain
            .clone()
            .ok_or_else(|| setting("no OS keychain on this system", "use the CLI on a system with one"))
    }

    fn declared_names(&self) -> Result<Vec<String>, EngineError> {
        Ok(self.secrets_schema()?.map(|schema| schema_names(&schema.text).declared).unwrap_or_default())
    }

    /// Takes `name`'s line out of `.env.schema` unless a file reads it; whether it is gone.
    fn undeclared(&self, name: &str) -> Result<bool, EngineError> {
        let Some(schema) = self.secrets_schema()? else { return Ok(true) };
        let kept: Vec<&str> = schema.text.split_inclusive('\n').filter(|line| !declares(line, name)).collect();
        let after = kept.concat();
        if after == schema.text {
            return Ok(true);
        }
        let project = self.authoring()?;
        if read_anywhere(&project, name) {
            return Ok(false);
        }
        let path = schema.path.to_string();
        let change = FileChange { path, before: Some(schema.text.clone()), after, moved_from: None };
        let changes = self
            .guarded(&project, Changes { files: vec![change], titles: Vec::new() })
            .map_err(|error| still_declared(name, error))?;
        self.write_each(&changes, false).map(|()| true)
    }
}

/// How long a value lasts in the OS keychain of `os` (`std::env::consts::OS`), when not until
/// it is removed.
fn lifetime(os: &str) -> Option<&'static str> {
    (os == "linux").then_some(SESSION_ONLY)
}

/// Whether a definition file of `project` reads `${secret.<name>}`: in a string of a file that
/// parses, or anywhere in the text of one that does not, so a broken file keeps what it reads.
fn read_anywhere(project: &Authoring, name: &str) -> bool {
    let reads_in = |text: &str| template_reads(text, "secret").iter().any(|read| read == name);
    project.entries().filter(|(_, file)| file.kind().is_some()).any(|entry| match Authoring::open(entry) {
        Ok(opened) => reads(opened.document.root(), &reads_in),
        Err(_) => reads_in(&entry.1.text),
    })
}

/// Whether a string at or under `node` is one `reads_in` takes.
fn reads(node: &Node, reads_in: &dyn Fn(&str) -> bool) -> bool {
    match &node.value {
        Value::Scalar(_) => node.as_str().is_some_and(reads_in),
        Value::Seq(items) => items.iter().any(|item| reads(item, reads_in)),
        Value::Map(entries) => entries.iter().any(|entry| reads(&entry.value, reads_in)),
    }
}

/// The guard's refusal to take `name`, which no file reads, out of `.env.schema`, said as what
/// happened: its value is gone, its name stays, and why.
fn still_declared(name: &str, error: EngineError) -> EngineError {
    match error {
        EngineError::Edit { reason, help } => EngineError::Edit {
            reason: format!("removed the value of {name}, but its name stays in {DEFAULT_SECRETS_SCHEMA}: {reason}"),
            help,
        },
        other => other,
    }
}

/// `error`, met part way through a removal, said with the names whose values `done` already
/// took out of the keychain, so none goes unsaid (D1789).
fn partial(done: &SecretsRemoved, error: EngineError) -> EngineError {
    let names: Vec<&str> = done.removed.iter().chain(&done.kept).map(String::as_str).collect();
    if names.is_empty() {
        return error;
    }
    let first = format!("removed the values of {} first", names.join(", "));
    match error {
        EngineError::Edit { reason, help } => EngineError::Edit { reason: format!("{first}; then {reason}"), help },
        EngineError::Setting { origin, reason, help } => {
            EngineError::Setting { origin, reason: format!("{first}; then {reason}"), help }
        }
        other => other,
    }
}

/// Whether the schema line `line` declares `name`, read as [`schema_names`] reads it, so an
/// `export NAME=` line declares `NAME` (D1790).
fn declares(line: &str, name: &str) -> bool {
    schema_names(line).declared.iter().any(|declared| declared == name)
}

/// The Scratch Pad's `.env.schema` before it has one.
fn empty_schema() -> Result<vc_model::SourceFile, EngineError> {
    let path = vc_model::SourcePath::new(DEFAULT_SECRETS_SCHEMA).map_err(internal)?;
    vc_interfaces::source_file(path, Vec::new()).map_err(internal)
}

/// Whether `name` is a secret name: a letter or `_`, then letters, digits and `_`, at most
/// [`NAME_LIMIT`] long.
pub fn is_secret_name(name: &str) -> bool {
    let mut chars = name.chars();
    let first = chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    first && name.len() <= NAME_LIMIT && chars.all(|rest| rest.is_ascii_alphanumeric() || rest == '_')
}

fn checked_name(name: &str) -> Result<(), EngineError> {
    if is_secret_name(name) {
        return Ok(());
    }
    Err(setting(&format!("`{name}` is not a secret name"), "use letters, digits and `_`, such as GITHUB_TOKEN"))
}

fn setting(reason: &str, help: &str) -> EngineError {
    EngineError::Setting { origin: "Scratch Pad".to_owned(), reason: reason.to_owned(), help: Some(help.to_owned()) }
}

fn keychain_error(error: &vc_interfaces::KeychainError) -> EngineError {
    setting(&format!("the OS keychain: {error}"), "unlock the keychain and try again")
}

#[cfg(test)]
#[path = "scratchpad_secrets_tests.rs"]
mod tests;
