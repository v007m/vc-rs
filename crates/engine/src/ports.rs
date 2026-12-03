//! The ports a run needs beyond the builder's: the config layers around the project's files, the
//! environment, the transport, the auth types, the hook runner, the secrets and the random
//! source. Each is the injected one when the builder was given it, else the system, HTTP, auth
//! or secrets adapter.

use std::collections::BTreeSet;
use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::path::PathBuf;
use std::sync::Arc;

use vc_adapter_auth::{AuthPorts, AuthTypes, PluginAuth};
use vc_adapter_hooks::QuickJsHooks;
use vc_adapter_notifiers::NotifierRegistry;
use vc_adapter_secrets::{SecretProviders, VarlockSecrets};
use vc_adapter_system::{
    DotEnv, EnvVars, SetFlags, SystemBrowser, SystemEnvironment, UserConfig, old_names, read_vc_names, successor,
    unread_vc_names,
};
use vc_diagnostics::Code;
use vc_executor::MAX_FRESH_SEED;
use vc_interfaces::{
    AuthProvider, ConfigEntry, Environment, HookRunner, NotifierFactory, PluginKind, Random, SecretError, SecretQuery,
    Secrets, TlsSpec, Transport,
};
use vc_model::{ProfileId, Program, SecretsConfig};

use crate::plan::Prepared;
use crate::plugin_hosts::Hosts;
use crate::project::Valid;
use crate::settings::{self, Settings};
use crate::user::UnderProject;
use crate::{Engine, EngineError, FileChange};

/// The compiled program, the settings of a run and the environment its `${env.X}` reads.
pub struct Layered {
    pub program: Arc<Program>,
    pub notices: Vec<String>,
    pub settings: Settings,
    pub environment: Arc<dyn Environment>,
    /// The `.env` variables the process environment does not set, for a `command:`'s child.
    pub dot_env: Vec<(String, String)>,
    /// Every entry the layers set, lowest first: what `vc config explain` shows.
    pub entries: Vec<ConfigEntry>,
}

impl Engine {
    /// Compiles the project, then reads the settings the user config, `.env`, the `VIB_*`
    /// variables, `flags` and `--set` give (D129), in that order, and the run's environment:
    /// the process environment (or the injected one) over the `.env` file.
    ///
    /// # Errors
    ///
    /// [`EngineError::Invalid`] when the project has errors, and [`EngineError::Setting`] when a
    /// layer cannot be read or sets something unknown.
    pub(crate) fn layered(&self, sets: &[String], flags: &[ConfigEntry]) -> Result<Layered, EngineError> {
        self.layered_with(sets, flags, &[])
    }

    /// As [`Engine::layered`], over the program compiled with `changes` in place of the files
    /// they change.
    pub(crate) fn layered_with(
        &self,
        sets: &[String],
        flags: &[ConfigEntry],
        changes: &[FileChange],
    ) -> Result<Layered, EngineError> {
        self.layered_over(self.program_with(changes)?, (sets, flags))
    }

    /// The settings and environment of [`Engine::layered`] around `valid`, a program compiled
    /// already.
    pub(crate) fn layered_over(
        &self,
        (program, notices): Valid,
        (sets, flags): (&[String], &[ConfigEntry]),
    ) -> Result<Layered, EngineError> {
        let dot_env = DotEnv::read(self.root()).map_err(|error| settings::source_error(&error))?;
        let process = self.environment.clone().unwrap_or_else(|| Arc::new(SystemEnvironment::capture()));
        let user = self.user_layer(process.as_ref())?;
        let vib = EnvVars::new(Arc::clone(&process));
        let set = SetFlags::new(sets.to_vec());
        let entries = settings::ordered(&[&UnderProject::new(&user, &program), &dot_env, &vib, &set], flags)?;
        let settings = Settings::applied(&entries)?;
        let mut notices = notices;
        notices.extend(env_notices(process.as_ref(), &dot_env));
        notices.extend(old_key_notices(&entries));
        let unset = |(name, _): &&(String, String)| process.var(name).is_none();
        let dot_env: Vec<(String, String)> = dot_env.vars().iter().filter(unset).cloned().collect();
        let environment = SystemEnvironment::snapshot(process.as_ref()).with_fallback(dot_env.clone());
        Ok(Layered { program, notices, settings, environment: Arc::new(environment), dot_env, entries })
    }

    /// V4018 and V4020 for the names the process environment and the project's `.env` set, which
    /// `vc check` reports as a run does; none when `.env` cannot be read (a run says why).
    pub(crate) fn environment_notices(&self) -> Vec<String> {
        let Ok(dot_env) = DotEnv::read(self.root()) else { return Vec::new() };
        let process = self.environment.clone().unwrap_or_else(|| Arc::new(SystemEnvironment::capture()));
        env_notices(process.as_ref(), &dot_env)
    }

    /// Where the user config is: the builder's path, else the default one `environment` names;
    /// `None` when it names no home folder. Never a path a client gave (D711).
    pub(crate) fn user_config_path(&self, environment: &dyn Environment) -> Option<PathBuf> {
        self.user_config.clone().or_else(|| UserConfig::default_path(environment))
    }

    /// The user config: the builder's path, else the default one `environment` names.
    pub(crate) fn user_layer(&self, environment: &dyn Environment) -> Result<UserConfig, EngineError> {
        let path = self.user_config_path(environment);
        path.map_or_else(|| Ok(UserConfig::default()), |path| UserConfig::read(&path))
            .map_err(|error| settings::source_error(&error))
    }

    /// The transport requests go through when no `http.tls` applies (alert samples and spec
    /// imports): the transport factory's for an empty [`TlsSpec`], over HTTP through the proxy
    /// `environment` names, built on a blocking thread ([`Engine::built`]).
    ///
    /// # Errors
    ///
    /// [`EngineError::Internal`] when the factory refuses: with no `http.tls` read, no setting is
    /// to blame.
    pub(crate) async fn transport(&self, environment: Arc<dyn Environment>) -> Result<Arc<dyn Transport>, EngineError> {
        Ok(self.built(TlsSpec::default(), (environment, false)).await?.0.transport)
    }

    /// The auth types a run obtains credentials through (D106): the builder's, else the
    /// standard registry, its token endpoints reached through `transport`, a sign-in opened in
    /// the system browser, refresh tokens kept in the keychain, `jwt` minting at the engine's
    /// time with a `jti` from a fresh random source, never the run's seed (D795), and `plugin`
    /// calling the auth plugins of `plugins`, or failing with the reason one cannot be used.
    pub(crate) fn auth(&self, transport: Arc<dyn Transport>, plugins: &Hosts) -> Arc<dyn AuthProvider> {
        if let Some(auth) = &self.auth {
            return Arc::clone(auth);
        }
        let browser = self.browser.clone().unwrap_or_else(|| Arc::new(SystemBrowser::new(Arc::clone(&self.commands))));
        let plugin = plugins.of(PluginKind::Auth).fold(PluginAuth::new(), PluginAuth::with);
        let plugin = plugins.unusable().fold(plugin, PluginAuth::unusable);
        let (clock, random) = (Arc::clone(&self.clock), random(None).1);
        let ports = AuthPorts { transport, browser, keychain: self.keychain.clone(), clock, random };
        Arc::new(AuthTypes::standard(ports).with("plugin", Arc::new(plugin)))
    }

    /// The alert channels (D106): the builder's, else the standard ones, posting through
    /// `transport`.
    pub(crate) fn notifiers(&self, transport: Arc<dyn Transport>) -> Arc<dyn NotifierFactory> {
        self.notifiers.clone().unwrap_or_else(|| Arc::new(NotifierRegistry::standard(transport)))
    }

    /// The alert channel kinds a run can send to, for `vc check`: the builder's, else the
    /// standard ones.
    pub(crate) fn channels(&self) -> Vec<String> {
        self.notifiers.as_ref().map_or_else(NotifierRegistry::standard_channels, |notifiers| notifiers.channels())
    }

    /// The secrets `.env.schema` declares, each of those `read` names with a value unless it is
    /// `# @optional`: a run, call or load that reads one without stops here, before any request
    /// (V5114). A secret nothing it runs reads may be unset (D280).
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] when the provider fails or a required name it reads has no value.
    pub(crate) async fn secrets(
        &self,
        source: SecretSource<'_>,
        read: &BTreeSet<String>,
    ) -> Result<Secrets, EngineError> {
        let loaded = self.loaded_secrets(&source).await?;
        let config = source.config;
        let wanted = |name: &&String| read.contains(*name) && config.requires(name);
        let unset = |name: &&String| loaded.get(name).is_none();
        let unset: Vec<&str> = config.declared.iter().filter(wanted).filter(unset).map(String::as_str).collect();
        if unset.is_empty() { Ok(loaded) } else { Err(unset_error(&unset)) }
    }

    /// The secrets `.env.schema` declares, from the provider `secrets.provider` names (D163):
    /// `env` reads them from the run's environment, `varlock` runs through the command runner,
    /// given the run's profile (D306). Nothing is loaded when nothing is declared, and a name
    /// without a value, or with a blank one, is left out: a blank secret is unset everywhere, so
    /// reading it fails (V5114, D302).
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] when the provider is unknown or cannot load them.
    pub(crate) async fn loaded_secrets(&self, source: &SecretSource<'_>) -> Result<Secrets, EngineError> {
        let config = source.config;
        if config.declared.is_empty() {
            return Ok(Secrets::new());
        }
        let profile = source.profile.map(str::to_owned);
        let varlock = VarlockSecrets::new(Arc::clone(&self.commands), self.root().to_path_buf()).for_profile(profile);
        let providers = SecretProviders::standard(Arc::clone(source.environment), varlock);
        let provider = providers.get(&config.provider).map_err(|error| secret_error(&error))?;
        let loaded = provider.load(&SecretQuery::new(config.declared.iter().cloned())).await;
        Ok(without_blanks(&loaded.map_err(|error| secret_error(&error))?))
    }
}

/// V4018 and V4020 for the names the process environment and `.env` set: never a value.
fn env_notices(process: &dyn Environment, dot_env: &DotEnv) -> Vec<String> {
    let process_names = process.names();
    let dotted = dot_env.vars().iter().map(|(name, _)| name.as_str());
    let names: Vec<&str> = process_names.iter().map(String::as_str).chain(dotted).collect();
    let mut notices = old_prefix_notices(&names);
    notices.extend(unread_vc_notices(&names));
    notices
}

/// V4018 for each old `VIB_*` variable the process environment or `.env` sets: its name only, never
/// its value, and the `VC_` name to write instead, when vc reads one.
fn old_prefix_notices(names: &[&str]) -> Vec<String> {
    old_names(names.iter().copied())
        .into_iter()
        .map(|name| {
            let advice = successor(&name)
                .map_or_else(|| "and vc reads no `VC_` name for it".to_owned(), |new| format!("rename it `{new}`"));
            format!("V4018: `{name}` is set; the prefix is now `VC_`: {advice}")
        })
        .collect()
}

/// V4020 for each `VC_*` variable the process environment or `.env` sets that vc does not read:
/// its name only, never its value.
fn unread_vc_notices(names: &[&str]) -> Vec<String> {
    let known: Vec<&str> = read_vc_names().collect();
    let notice = |name: String| {
        let help = unread_help(&name, &known);
        format!("V4020: `{name}` is set, but vc does not read a variable of that name; {help}")
    };
    unread_vc_names(names.iter().copied()).into_iter().map(notice).collect()
}

/// What to write instead of the unread `name`: `VC_PROFILES` for `VC_PROFILE`, which is vc's output
/// to Varlock, else the closest name vc reads.
fn unread_help(name: &str, known: &[&str]) -> String {
    if name == vc_model::PROFILE_VARIABLE {
        return "it is what vc gives Varlock; to choose a profile set `VC_PROFILES`".to_owned();
    }
    if let Some(new) = renamed_name(name) {
        return format!("did you mean `{new}`?");
    }
    let near = vc_planner::closest(name, known.iter().copied());
    near.first().map_or_else(
        || "see the vc-variables page for the names it reads".to_owned(),
        |near| format!("did you mean `{near}`?"),
    )
}

/// The `VC_` name of the setting that the old key `name` spells was renamed to (D877, D878):
/// `VC_DEFAULTS_RETRY_MAX` for `VC_DEFAULTS_RETRY_ATTEMPTS`.
fn renamed_name(name: &str) -> Option<String> {
    let (_, new) = settings::OLD_KEYS.iter().find(|(old, _)| settings::vc_spelling(old) == name)?;
    Some(settings::vc_spelling(new))
}

/// A notice, with no code (D913), for each setting a layer writes by its old key (D877, D878),
/// naming the layer and never the value.
fn old_key_notices(entries: &[ConfigEntry]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for entry in entries {
        let new = settings::renamed_key(&entry.key);
        let notice = format!("{} '{}' is now '{new}'; read as that", entry.origin, entry.key);
        if new != entry.key && !found.contains(&notice) {
            found.push(notice);
        }
    }
    found
}

/// The secrets a run of `prepared` reads (D280): what it runs under its active profiles, the
/// api cleanups the cache's sweep can run when the program caches, and the alert channels its
/// end sends to.
pub fn run_reads(prepared: &Prepared) -> BTreeSet<String> {
    let program = prepared.program.as_ref();
    let mut read = vc_planner::secrets(program, &prepared.plan, &prepared.profiles);
    if crate::body_files::caches(program) {
        read.extend(cleanup_reads(program));
    }
    read.extend(vc_planner::alert_secrets(program));
    read
}

/// The secrets the api cleanups read, under any profile: the cache runs each stored cleanup
/// under the profiles its entry was made with.
pub fn cleanup_reads(program: &Program) -> BTreeSet<String> {
    let every: Vec<ProfileId> = program.profiles.keys().copied().collect();
    vc_planner::secrets_from(program, &crate::body_files::cleanups(program), &every)
}

/// `loaded` without the secrets whose value is blank (D302).
fn without_blanks(loaded: &Secrets) -> Secrets {
    let mut kept = Secrets::new();
    for (name, secret) in loaded.iter().filter(|(_, secret)| !secret.expose().trim().is_empty()) {
        kept.insert(name, secret.clone());
    }
    kept
}

/// Where a run's declared secrets come from: the config's `secrets`, the run's environment, and
/// its last active profile, which Varlock is given as `VC_PROFILE` (D306).
pub struct SecretSource<'a> {
    pub config: &'a SecretsConfig,
    pub environment: &'a Arc<dyn Environment>,
    pub profile: Option<&'a str>,
}

impl<'a> SecretSource<'a> {
    /// The secrets of `prepared`'s run, under the last of its active profiles.
    pub fn of(prepared: &'a Prepared) -> Self {
        let profile = prepared.names.last().map(String::as_str);
        Self { config: &prepared.program.config.secrets, environment: &prepared.environment, profile }
    }

    /// The secrets of `layered`, under the last of `profiles`, the ones its settings make active.
    pub fn layered(layered: &'a Layered, profiles: &'a [String]) -> Self {
        let profile = profiles.last().map(String::as_str);
        Self { config: &layered.program.config.secrets, environment: &layered.environment, profile }
    }
}

/// The declared secrets in `unset` have no value: named, never with any other secret.
fn unset_error(unset: &[&str]) -> EngineError {
    let names = unset.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
    let (noun, verb) = if unset.len() == 1 { ("secret", "has") } else { ("secrets", "have") };
    EngineError::Setting {
        origin: "secrets".to_owned(),
        reason: format!("{}: the declared {noun} {names} {verb} no value", Code::V5114),
        help: Some("set it in the environment or the project's `.env` (or in the `secrets.provider`), or remove it from `.env.schema`".to_owned()),
    }
}

/// A provider's failure, which never carries a secret value, as the `secrets` setting's.
fn secret_error(error: &SecretError) -> EngineError {
    EngineError::Setting { origin: "secrets".to_owned(), reason: error.to_string(), help: None }
}

impl Engine {
    /// The runner of `program`'s hooks: the injected one, else `QuickJS` on `hooks.threads`
    /// runtimes (D325); none when it has no hook files, so a run without hooks starts no hook
    /// thread.
    pub(crate) fn hook_runner(&self, program: &Program) -> Option<Arc<dyn HookRunner>> {
        if program.hooks.is_empty() {
            return None;
        }
        Some(self.hooks.clone().unwrap_or_else(|| Arc::new(QuickJsHooks::with_threads(program.config.hooks.threads))))
    }
}

/// The seed of the run's random source, `seed` or a fresh one up to [`MAX_FRESH_SEED`], and the
/// source.
pub fn random(seed: Option<u64>) -> (u64, Arc<dyn Random>) {
    let seed = seed.unwrap_or_else(|| RandomState::new().build_hasher().finish() & MAX_FRESH_SEED);
    (seed, Arc::new(vc_executor::SeededRandom::new(seed)))
}

/// The random source of one test's example rows, from the run's `seed` and the test's full
/// `id`: the rows a seed gives a test do not depend on what else the run renders, or in what order.
pub fn random_for(seed: u64, id: &str) -> Arc<dyn Random> {
    Arc::new(vc_executor::SeededRandom::new(vc_executor::row_seed(seed, id)))
}

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;
