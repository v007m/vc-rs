//! The Scratch Pad's secrets (D1688, D1704): each value is one OS keychain entry under
//! [`SCRATCHPAD_SERVICE`], its account the secret's name, and the Scratch Pad's `.env.schema`
//! declares the names, so its files hold only `${secret.NAME}`. Values go in and never come back.

use std::sync::Arc;

use vc_adapter_secrets::SCRATCHPAD_SERVICE;
use vc_interfaces::{Keychain, Secret};
use vc_model::{DEFAULT_SECRETS_SCHEMA, schema_names};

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

    /// Stores `value` as the secret `name` in the keychain, replacing any value it had, and
    /// declares `name` in the Scratch Pad's `.env.schema`.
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
        keychain.set(SCRATCHPAD_SERVICE, name, &Secret::new(value)).map_err(|error| keychain_error(&error))?;
        let schema = match self.secrets_schema()? {
            Some(schema) => schema,
            None => empty_schema()?,
        };
        if let Some((change, _)) = declaring(&schema, &[name]) {
            self.write_each(&Changes { files: vec![change], titles: Vec::new() }, false)?;
        }
        Ok(())
    }

    /// Deletes each of `names` from the keychain, then its declaration, unless a saved request
    /// still uses it (the compile guard would refuse the change).
    ///
    /// # Errors
    ///
    /// As [`Engine::set_scratchpad_secret`].
    pub fn remove_scratchpad_secrets(&self, names: &[String]) -> Result<SecretsRemoved, EngineError> {
        let keychain = self.scratch_keychain()?;
        let mut done = SecretsRemoved::default();
        for name in names {
            checked_name(name)?;
            keychain.delete(SCRATCHPAD_SERVICE, name).map_err(|error| keychain_error(&error))?;
            if self.undeclared(name)? { done.removed.push(name.clone()) } else { done.kept.push(name.clone()) }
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

    /// Takes `name`'s line out of `.env.schema` when the guard allows; whether it is gone.
    fn undeclared(&self, name: &str) -> Result<bool, EngineError> {
        let Some(schema) = self.secrets_schema()? else { return Ok(true) };
        let kept: Vec<&str> = schema.text.split_inclusive('\n').filter(|line| !declares(line, name)).collect();
        let after = kept.concat();
        if after == schema.text {
            return Ok(true);
        }
        let path = schema.path.to_string();
        let change = FileChange { path, before: Some(schema.text.clone()), after, moved_from: None };
        match self.guarded(&self.authoring()?, Changes { files: vec![change], titles: Vec::new() }) {
            Ok(changes) => self.write_each(&changes, false).map(|()| true),
            Err(EngineError::Edit { .. }) => Ok(false),
            Err(other) => Err(other),
        }
    }
}

/// How long a value lasts in the OS keychain of `os` (`std::env::consts::OS`), when not until
/// it is removed.
fn lifetime(os: &str) -> Option<&'static str> {
    (os == "linux").then_some(SESSION_ONLY)
}

/// Whether the schema line `line` declares `name`.
fn declares(line: &str, name: &str) -> bool {
    line.trim_start().split_once('=').is_some_and(|(declared, _)| declared.trim() == name)
}

/// The Scratch Pad's `.env.schema` before it has one.
fn empty_schema() -> Result<vc_model::SourceFile, EngineError> {
    let path = vc_model::SourcePath::new(DEFAULT_SECRETS_SCHEMA).map_err(internal)?;
    vc_interfaces::source_file(path, Vec::new()).map_err(internal)
}

fn checked_name(name: &str) -> Result<(), EngineError> {
    let mut chars = name.chars();
    let first = chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    if first && name.len() <= NAME_LIMIT && chars.all(|rest| rest.is_ascii_alphanumeric() || rest == '_') {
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
