//! The run settings from the config layers above the project's files (D129): `.env`, the
//! `VC_*` variables, the run's flags and `--set`, later layers winning.

use std::sync::Arc;
use std::time::Duration as StdDuration;

use vc_adapter_system::DOT_ENV;
use vc_interfaces::{ConfigEntry, ConfigSource, ConfigSourceError};
use vc_model::{Duration, Pos, Program, Retry, SourceFileId, SourceSpan};

use crate::EngineError;

/// A setting written as a list, and the layer that set it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    pub names: Vec<String>,
    pub origin: String,
}

/// A setting's text, and the layer that set it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sourced {
    pub value: String,
    pub origin: String,
}

/// What the layers set; `None` leaves the project's config in force.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// `profiles`: the active profiles, in order.
    pub profiles: Option<Named>,
    /// `limits.concurrency`.
    pub concurrency: Option<u32>,
    /// `limits.connectionsPerHost`.
    pub per_host: Option<u32>,
    /// `defaults.timeout`.
    pub timeout: Option<Duration>,
    /// `defaults.retry.max`: further attempts of a failed test instance.
    pub retry_max: Option<u32>,
    /// `defaults.retry.delay`: the pause between them.
    pub retry_delay: Option<Duration>,
    /// `reports.dir`, absolute or relative to the root.
    pub reports_dir: Option<Sourced>,
    /// `reports.formats`.
    pub formats: Option<Named>,
    /// `reports.html.layout`: whether the HTML report is one file (`single`) or a folder.
    pub html_single_file: Option<bool>,
    /// `vars.<name>`, in the order set.
    pub vars: Vec<(String, String)>,
    /// `var.<name>`, from `--var name=value`: closer than any file's own vars.
    pub overrides: Vec<(String, String)>,
    /// `--repeat`, which `${iteration.count}` reads; set by the plan, not by a layer.
    pub repeat: Option<u32>,
    /// `ai.budget.calls`: the most judge and embedding calls a run makes (D1246).
    pub budget_calls: Option<u32>,
    /// `ai.budget.cost`: the most they may cost, in picodollars.
    pub budget_cost: Option<u64>,
    /// `ai.budget.users.calls`: the most simulated-user calls a run makes (D1372).
    pub users_calls: Option<u32>,
    /// `ai.budget.users.cost`: the most they may cost, in picodollars.
    pub users_cost: Option<u64>,
    /// `ai.budget.paraphrase.calls`: the most rewrites a run's `paraphrase` pipes ask for (D1465).
    pub paraphrase_calls: Option<u32>,
    /// `ai.budget.paraphrase.cost`: the most they may cost, in picodollars.
    pub paraphrase_cost: Option<u64>,
    /// `tui.theme`: the palette `vc tui` paints in, `dark` or `light` (D1593).
    pub tui_theme: Option<String>,
}

/// How one key changes the settings, or why its value does not fit.
type Apply = fn(&mut Settings, &ConfigEntry) -> Result<(), String>;

/// Every key a layer may set, but the `vars.` ones.
pub const KEYS: &[(&str, Apply)] = &[
    ("profiles", profile),
    ("limits.concurrency", concurrency),
    ("limits.connectionsPerHost", per_host),
    ("defaults.timeout", timeout),
    ("defaults.retry.max", retry_max),
    ("defaults.retry.delay", retry_delay),
    ("reports.dir", reports_dir),
    ("reports.formats", formats),
    ("reports.html.layout", html_layout),
    ("ai.budget.calls", budget_calls),
    ("ai.budget.cost", budget_cost),
    ("ai.budget.users.calls", users_calls),
    ("ai.budget.users.cost", users_cost),
    ("ai.budget.paraphrase.calls", paraphrase_calls),
    ("ai.budget.paraphrase.cost", paraphrase_cost),
    ("tui.theme", tui_theme),
];

/// Every key a layer may set, but the `vars.` ones, as `--set` takes them.
pub fn setting_keys() -> impl Iterator<Item = &'static str> {
    KEYS.iter().map(|(key, _)| *key)
}

/// The keys a setting was called before, and what it is called now (D877, D878): a layer that
/// still writes the old one is read as the new.
pub const OLD_KEYS: &[(&str, &str)] = &[
    ("profile", "profiles"),
    ("defaults.concurrency", "limits.concurrency"),
    ("defaults.perHost", "limits.connectionsPerHost"),
    ("defaults.retry.attempts", "defaults.retry.max"),
];

/// The keys written shorter, as the config's YAML takes `retry: 2` for `retry: {max: 2}`: read as
/// the full key, with no notice.
pub const ALIAS_KEYS: &[(&str, &str)] = &[("defaults.retry", "defaults.retry.max")];

/// `key` as it is called now: renamed or written shorter.
#[must_use]
pub fn current_key(key: &str) -> &str {
    ALIAS_KEYS.iter().find(|(short, _)| *short == key).map_or_else(|| renamed_key(key), |(_, full)| full)
}

/// `key` as it is called now when it was renamed (D877, D878): the keys a layer is told to rewrite.
#[must_use]
pub fn renamed_key(key: &str) -> &str {
    OLD_KEYS.iter().find(|(old, _)| *old == key).map_or(key, |(_, new)| new)
}

/// The `VC_*` variable that sets `key`, the key upper-snaked (D182, D876): `VC_LIMITS_CONNECTIONS_PER_HOST`
/// for `limits.connectionsPerHost`.
#[must_use]
pub fn vc_spelling(key: &str) -> String {
    let mut name = String::from("VC_");
    for ch in key.chars() {
        match ch {
            '.' => name.push('_'),
            upper if upper.is_ascii_uppercase() => {
                name.push('_');
                name.push(upper);
            }
            other => name.push(other.to_ascii_uppercase()),
        }
    }
    name
}

/// The prefix of the keys that set config vars.
const VARS: &str = "vars.";

/// The prefix of the keys `--var` sets: vars that win over every level of the run.
const OVERRIDES: &str = "var.";

impl Settings {
    /// The `reports.dir` a layer set.
    #[must_use]
    pub fn reports_folder(&self) -> Option<&str> {
        self.reports_dir.as_ref().map(|dir| dir.value.as_str())
    }

    /// Whether the report folder is the project's to keep inside it (D327): no layer set it, or
    /// the project's own `.env` did, a file a clone brings along like the config.
    #[must_use]
    pub fn project_reports_dir(&self) -> bool {
        self.reports_dir.as_ref().is_none_or(|dir| dir.origin == DOT_ENV)
    }

    /// `program` with the `defaults` these settings set in place of its config's: the timeout,
    /// and the retry's attempts and delay, each over the config's own; and the judge,
    /// simulated-user and paraphrase budgets' calls and cost, each over `ai.budget`'s.
    pub fn apply(&self, program: &mut Arc<Program>) {
        self.apply_defaults(program);
        self.apply_budget(program);
    }

    fn apply_defaults(&self, program: &mut Arc<Program>) {
        if self.timeout.is_none() && self.retry_max.is_none() && self.retry_delay.is_none() {
            return;
        }
        let defaults = &mut Arc::make_mut(program).config.defaults;
        defaults.timeout = self.timeout.or(defaults.timeout);
        if self.retry_max.is_some() || self.retry_delay.is_some() {
            let written = defaults.retry.unwrap_or(Retry { attempts: 0, delay: Duration::new(StdDuration::ZERO) });
            let attempts = self.retry_max.unwrap_or(written.attempts);
            defaults.retry = Some(Retry { attempts, delay: self.retry_delay.unwrap_or(written.delay) });
        }
    }

    /// The settings `layers` give, lowest first, with `flags` (the run's own flags, such as
    /// `--profile`) between the last two.
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] when a layer cannot be read, or sets an unknown key or a value
    /// that does not fit.
    #[cfg(test)]
    pub fn resolve(layers: &[&dyn ConfigSource], flags: &[ConfigEntry]) -> Result<Self, EngineError> {
        Self::applied(&ordered(layers, flags)?)
    }

    /// The settings `entries` give, in order, later ones winning.
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] for an unknown key or a value that does not fit.
    pub fn applied(entries: &[ConfigEntry]) -> Result<Self, EngineError> {
        let mut settings = Self::default();
        settings.apply_all(entries)?;
        Ok(settings)
    }

    fn apply_all(&mut self, entries: &[ConfigEntry]) -> Result<(), EngineError> {
        entries.iter().try_for_each(|entry| self.apply_entry(entry))
    }

    fn apply_entry(&mut self, entry: &ConfigEntry) -> Result<(), EngineError> {
        let entry = &ConfigEntry::new(current_key(&entry.key), entry.value.clone(), entry.origin.clone());
        let setting = |reason: String, help: Option<String>| EngineError::Setting {
            origin: entry.origin.clone(),
            reason: format!("`{}`: {reason}", entry.key),
            help,
        };
        if let Some(name) = entry.key.strip_prefix(VARS).filter(|name| !name.is_empty()) {
            self.vars.push((name.to_owned(), entry.value.clone()));
            return Ok(());
        }
        if let Some(name) = entry.key.strip_prefix(OVERRIDES).filter(|name| !name.is_empty()) {
            self.overrides.push((name.to_owned(), entry.value.clone()));
            return Ok(());
        }
        let Some((_, apply)) = KEYS.iter().find(|(key, _)| *key == entry.key) else {
            let known: Vec<&str> = KEYS.iter().map(|(key, _)| *key).collect();
            let help = format!("the settings are {} and vars.<name>", known.join(", "));
            return Err(setting("not a setting".to_owned(), Some(help)));
        };
        apply(self, entry).map_err(|reason| setting(reason, None))
    }
}

/// Every entry `layers` set, lowest first, with `flags` between the last two layers: the order
/// later entries win in.
///
/// # Errors
///
/// [`EngineError::Setting`] when a layer cannot be read.
pub fn ordered(layers: &[&dyn ConfigSource], flags: &[ConfigEntry]) -> Result<Vec<ConfigEntry>, EngineError> {
    let (top, below) = layers.split_last().map_or((None, layers), |(top, below)| (Some(*top), below));
    let mut ordered = Vec::new();
    for layer in below {
        ordered.extend(entries(*layer)?);
    }
    ordered.extend_from_slice(flags);
    if let Some(top) = top {
        ordered.extend(entries(top)?);
    }
    Ok(ordered)
}

fn entries(layer: &dyn ConfigSource) -> Result<Vec<ConfigEntry>, EngineError> {
    layer.entries().map_err(|error| source_error(&error))
}

/// The error for a config layer that cannot be read, naming the layer.
pub fn source_error(error: &ConfigSourceError) -> EngineError {
    let (origin, reason) = match error {
        ConfigSourceError::Unreadable { origin, reason } => (origin.clone(), format!("cannot read it: {reason}")),
        ConfigSourceError::Malformed { origin, entry } => (origin.clone(), format!("`{entry}` is not key=value")),
        _ => ("config".to_owned(), error.to_string()),
    };
    EngineError::Setting { origin, reason, help: None }
}

#[expect(clippy::unnecessary_wraps, reason = "every key has the `Apply` signature")]
fn profile(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.profiles = Some(named(entry));
    Ok(())
}

fn concurrency(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.concurrency = Some(count(&entry.value)?);
    Ok(())
}

fn per_host(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.per_host = Some(count(&entry.value)?);
    Ok(())
}

fn timeout(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.timeout = Some(duration(&entry.value)?);
    Ok(())
}

fn retry_max(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.retry_max = Some(whole(&entry.value)?);
    Ok(())
}

fn retry_delay(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.retry_delay = Some(duration(&entry.value)?);
    Ok(())
}

fn reports_dir(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    if entry.value.trim().is_empty() {
        return Err("the folder is empty".to_owned());
    }
    settings.reports_dir = Some(Sourced { value: entry.value.trim().to_owned(), origin: entry.origin.clone() });
    Ok(())
}

#[expect(clippy::unnecessary_wraps, reason = "every key has the `Apply` signature")]
fn formats(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    settings.formats = Some(named(entry));
    Ok(())
}

fn html_layout(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    let single = match entry.value.trim() {
        "single" => true,
        "folder" => false,
        other => return Err(format!("`{other}` is not `folder` or `single`")),
    };
    settings.html_single_file = Some(single);
    Ok(())
}

fn tui_theme(settings: &mut Settings, entry: &ConfigEntry) -> Result<(), String> {
    match entry.value.trim() {
        theme @ ("dark" | "light") => settings.tui_theme = Some(theme.to_owned()),
        other => return Err(format!("`{other}` is not `dark` or `light`")),
    }
    Ok(())
}

/// The comma list `entry` sets, blanks dropped.
fn named(entry: &ConfigEntry) -> Named {
    let names = entry.value.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
    Named { names, origin: entry.origin.clone() }
}

fn duration(value: &str) -> Result<Duration, String> {
    let nowhere = SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::START);
    vc_template::parse_duration(value.trim(), nowhere)
        .map_err(|_| format!("`{value}` is not a duration such as `250ms`, `2s` or `1m`"))
}

fn whole(value: &str) -> Result<u32, String> {
    value.trim().parse::<u32>().map_err(|_| format!("`{value}` is not a whole number"))
}

fn count(value: &str) -> Result<u32, String> {
    value
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|count| *count > 0)
        .ok_or_else(|| format!("`{value}` is not a whole number above 0"))
}

#[path = "settings_budget.rs"]
mod budget;

use budget::{budget_calls, budget_cost, paraphrase_calls, paraphrase_cost, users_calls, users_cost};

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
