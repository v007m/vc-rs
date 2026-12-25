//! The config layers above the project's files (D129): `.env`, the `VC_*` variables, `--set`.

use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use vc_interfaces::{ConfigEntry, ConfigSource, ConfigSourceError, Environment};

/// The `VC_*` variables a run reads, and the setting each one sets: the `--set` key upper-snaked
/// (D182, D876).
const VC_VARS: &[(&str, &str)] = &[
    ("VC_PROFILES", "profiles"),
    ("VC_LIMITS_CONCURRENCY", "limits.concurrency"),
    ("VC_LIMITS_CONNECTIONS_PER_HOST", "limits.connectionsPerHost"),
    ("VC_DEFAULTS_TIMEOUT", "defaults.timeout"),
    ("VC_DEFAULTS_RETRY", "defaults.retry"),
    ("VC_DEFAULTS_RETRY_MAX", "defaults.retry.max"),
    ("VC_DEFAULTS_RETRY_DELAY", "defaults.retry.delay"),
    ("VC_REPORTS_DIR", "reports.dir"),
    ("VC_REPORTS_FORMATS", "reports.formats"),
    ("VC_REPORTS_HTML_LAYOUT", "reports.html.layout"),
    ("VC_AI_BUDGET_CALLS", "ai.budget.calls"),
    ("VC_AI_BUDGET_COST", "ai.budget.cost"),
    ("VC_AI_BUDGET_USERS_CALLS", "ai.budget.users.calls"),
    ("VC_AI_BUDGET_USERS_COST", "ai.budget.users.cost"),
    ("VC_AI_BUDGET_PARAPHRASE_CALLS", "ai.budget.paraphrase.calls"),
    ("VC_AI_BUDGET_PARAPHRASE_COST", "ai.budget.paraphrase.cost"),
    ("VC_TUI_THEME", "tui.theme"),
];

/// The old `VIB_*` names, still read below the `VC_*` ones (D876).
const VIB_VARS: &[(&str, &str)] = &[
    ("VIB_PROFILE", "profiles"),
    ("VIB_DEFAULTS_CONCURRENCY", "limits.concurrency"),
    ("VIB_DEFAULTS_PER_HOST", "limits.connectionsPerHost"),
    ("VIB_DEFAULTS_TIMEOUT", "defaults.timeout"),
    ("VIB_DEFAULTS_RETRY_ATTEMPTS", "defaults.retry.max"),
    ("VIB_DEFAULTS_RETRY_DELAY", "defaults.retry.delay"),
    ("VIB_REPORTS_DIR", "reports.dir"),
    ("VIB_REPORTS_FORMATS", "reports.formats"),
];

/// The other `VC_*` names vc reads or sets itself: not settings, so not in [`VC_VARS`].
const OTHER_VC: &[&str] = &[
    "VC_CACHE_KEY",
    "VC_CAPTURE",
    "VC_PLUGINS_ALLOW_UNCONFINED",
    "VC_PLUGINS_INITIALIZE_TIMEOUT",
    "VC_PLUGIN_DATA",
    "VC_LINK_BUILD_ID",
];

/// The prefixes of the variables that set config vars, each named exactly as written:
/// `VC_VAR_userId` sets `vars.userId` (D182); the old `VIB_VAR_` one is read below it.
const VAR_PREFIXES: [&str; 2] = [VIB_VAR_PREFIX, VC_VAR_PREFIX];

/// The old and the current prefix of the variables that set config vars.
const VIB_VAR_PREFIX: &str = "VIB_VAR_";
const VC_VAR_PREFIX: &str = "VC_VAR_";

/// The prefix of the old variables, which V4018 names.
const OLD_PREFIX: &str = "VIB_";

/// The file at the project root that holds the `.env` layer.
pub const DOT_ENV: &str = ".env";

/// The origin `--set` entries carry.
const SET_FLAG: &str = "--set";

/// The project's `.env` file.
///
/// It holds `NAME=value` lines, `#` comments, an optional `export ` and optional quotes. Its
/// `VC_*` lines are settings; every line is also an environment variable for `${env.NAME}`,
/// under the process environment ([`DotEnv::vars`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DotEnv {
    vars: Vec<(String, String)>,
}

impl DotEnv {
    /// Reads `<root>/.env`; a project without one has an empty layer.
    ///
    /// # Errors
    ///
    /// [`ConfigSourceError::Unreadable`] when the file is a link or cannot be read, and
    /// [`ConfigSourceError::Malformed`] when a line is not `NAME=value`.
    pub fn read(root: &Path) -> Result<Self, ConfigSourceError> {
        let path = root.join(DOT_ENV);
        let unreadable = |reason: String| ConfigSourceError::Unreadable { origin: DOT_ENV.to_owned(), reason };
        match std::fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(unreadable(error.to_string())),
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(unreadable("it is a link, which is not followed".to_owned()));
            }
            Ok(_) => {}
        }
        let text = std::fs::read_to_string(&path).map_err(|error| unreadable(error.to_string()))?;
        Self::parse(&text)
    }

    /// The layer written as `text`.
    ///
    /// # Errors
    ///
    /// [`ConfigSourceError::Malformed`] when a line is not `NAME=value`.
    pub fn parse(text: &str) -> Result<Self, ConfigSourceError> {
        let lines = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
        let vars = lines.map(|line| assignment(line, DOT_ENV)).collect::<Result<_, _>>()?;
        Ok(Self { vars })
    }

    /// Every variable the file sets, in the order written.
    #[must_use]
    pub fn vars(&self) -> &[(String, String)] {
        &self.vars
    }
}

impl ConfigSource for DotEnv {
    fn entries(&self) -> Result<Vec<ConfigEntry>, ConfigSourceError> {
        let setting =
            |(name, value): &(String, String)| setting_key(name).map(|key| ConfigEntry::new(key, value.clone(), DOT_ENV));
        let (old, new): (Vec<_>, Vec<_>) = self.vars.iter().partition(|(name, _)| is_old(name));
        Ok(old.iter().chain(new.iter()).copied().filter_map(setting).collect())
    }
}

/// The `VC_*` variables of the process environment, such as `VC_PROFILES=staging` and
/// `VC_VAR_userId=7` (D182), and the old `VIB_*` ones below them; each entry's origin is the
/// variable's name.
#[derive(Clone)]
pub struct EnvVars {
    environment: Arc<dyn Environment>,
}

impl EnvVars {
    /// The `VC_*` layer read from `environment`.
    #[must_use]
    pub fn new(environment: Arc<dyn Environment>) -> Self {
        Self { environment }
    }
}

impl ConfigSource for EnvVars {
    fn entries(&self) -> Result<Vec<ConfigEntry>, ConfigSourceError> {
        let fixed = VIB_VARS.iter().chain(VC_VARS).map(|(name, _)| (*name).to_owned());
        let mut named = self.environment.names();
        named.sort_by_key(|name| !is_old(name));
        let vars = named.into_iter().filter(|name| VAR_PREFIXES.iter().any(|prefix| name.starts_with(prefix)));
        let set = |name: String| {
            let value = self.environment.var(&name)?;
            Some(ConfigEntry::new(setting_key(&name)?, value, name))
        };
        Ok(fixed.chain(vars).filter_map(set).collect())
    }
}

/// The names among `names` that are the old `VIB_*` variables, each once, sorted.
#[must_use]
pub fn old_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> = names.into_iter().filter(|name| name.starts_with(OLD_PREFIX)).map(str::to_owned).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The `VC_*` name that replaces the old `VIB_*` one `old`, if vc reads one: the setting the old
/// name set, spelled as its `VC_` variable, so `VIB_DEFAULTS_RETRY_ATTEMPTS` gives
/// `VC_DEFAULTS_RETRY_MAX`.
#[must_use]
pub fn successor(old: &str) -> Option<String> {
    if let Some(var) = old.strip_prefix(VIB_VAR_PREFIX).filter(|var| !var.is_empty()) {
        return Some(format!("{VC_VAR_PREFIX}{var}"));
    }
    if let Some((_, key)) = VIB_VARS.iter().find(|(name, _)| *name == old) {
        return VC_VARS.iter().find(|(_, setting)| setting == key).map(|(name, _)| (*name).to_owned());
    }
    let same = old.replacen(OLD_PREFIX, "VC_", 1);
    is_read(&same).then_some(same)
}

/// Whether vc reads `name`, a `VC_*` variable: a setting's, `VC_VAR_<name>` or another it knows.
fn is_read(name: &str) -> bool {
    VC_VARS.iter().any(|(var, _)| *var == name)
        || OTHER_VC.contains(&name)
        || name.strip_prefix(VC_VAR_PREFIX).is_some_and(|var| !var.is_empty())
}

/// The names among `names` that start with `VC_` and that vc does not read, each once, sorted.
/// `VC_PROFILE` is one: it is what vc gives Varlock, not a setting.
#[must_use]
pub fn unread_vc_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> =
        names.into_iter().filter(|name| name.starts_with("VC_") && !is_read(name)).map(str::to_owned).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Every `VC_*` name vc reads by its full name.
pub fn read_vc_names() -> impl Iterator<Item = &'static str> {
    VC_VARS.iter().map(|(name, _)| *name).chain(OTHER_VC.iter().copied())
}

/// The `--set key=value` flags, in the order given: the top config layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetFlags {
    flags: Vec<String>,
}

impl SetFlags {
    /// The layer the `flags` give, each one `key=value`.
    #[must_use]
    pub const fn new(flags: Vec<String>) -> Self {
        Self { flags }
    }
}

impl ConfigSource for SetFlags {
    fn entries(&self) -> Result<Vec<ConfigEntry>, ConfigSourceError> {
        let entry = |flag: &String| {
            let (key, value) = assignment(flag, SET_FLAG)?;
            Ok(ConfigEntry::new(key, value, SET_FLAG))
        };
        self.flags.iter().map(entry).collect()
    }
}

/// Whether `name` is one of the old `VIB_*` variables.
fn is_old(name: &str) -> bool {
    name.starts_with(OLD_PREFIX)
}

/// The setting a `VC_*` or `VIB_*` variable sets, if it is one.
fn setting_key(name: &str) -> Option<String> {
    let var = VAR_PREFIXES.iter().find_map(|prefix| name.strip_prefix(prefix)).filter(|var| !var.is_empty());
    if let Some(var) = var {
        return Some(format!("vars.{var}"));
    }
    VC_VARS.iter().chain(VIB_VARS).find(|(var, _)| *var == name).map(|(_, key)| (*key).to_owned())
}

/// `line` read as `NAME=value`, without an `export ` before it or quotes around the value.
fn assignment(line: &str, origin: &str) -> Result<(String, String), ConfigSourceError> {
    let malformed = || ConfigSourceError::Malformed { origin: origin.to_owned(), entry: line.to_owned() };
    let bare = line.strip_prefix("export ").unwrap_or(line);
    let (name, value) = bare.split_once('=').ok_or_else(malformed)?;
    let name = name.trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        return Err(malformed());
    }
    Ok((name.to_owned(), unquoted(value.trim()).to_owned()))
}

/// `value` without one pair of matching quotes around it.
fn unquoted(value: &str) -> &str {
    ['"', '\''].iter().find_map(|quote| value.strip_prefix(*quote)?.strip_suffix(*quote)).unwrap_or(value)
}

#[cfg(test)]
#[path = "config_sources_tests.rs"]
mod tests;
