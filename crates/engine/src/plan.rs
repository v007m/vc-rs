//! `vc plan`, and the part of `vc run` that decides what runs: settings, profiles, selection and
//! the planner.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use vc_executor::RunInputs;
use vc_interfaces::{ConfigEntry, Environment, TestRow, VcsError};
use vc_model::{Names, Plan, ProfileId, Program, SourcePath};
use vc_planner::{ActiveProfiles, PlanError, PlanOptions, Selection};

use crate::examples::{self, Draw};
use crate::failed;
use crate::ports::Layered;
use crate::project::{Valid, invalid};
use crate::run;
use crate::settings::{Named, Settings};
use crate::{Callbacks, CompiledProgram};
use crate::{Engine, EngineError, PlanRequest, SelectRequest};

/// What `--changed` compares against when no ref is given: the working tree's changes.
const DEFAULT_BASE: &str = "HEAD";
/// Files every test reads: a change to one selects every test.
const SHARED: &[&str] = &["vibranium.config.yaml", "vibranium.config.json", ".env.schema"];
/// What a save in `vc watch` selects every test for: the shared files and the local `.env`.
const SAVED_SHARED: &[&str] = &["vibranium.config.yaml", "vibranium.config.json", ".env.schema", ".env"];

/// What a run would do, without sending a request.
#[derive(Clone, Debug)]
pub struct PlanReport {
    program: Arc<Program>,
    plan: Arc<Plan>,
    profiles: Vec<String>,
    notices: Vec<String>,
}

impl PlanReport {
    /// The plan line, with the active profiles:
    /// `1 test in 1 file · beforeEach ×3 actions · profile staging`.
    #[must_use]
    pub fn line(&self) -> String {
        let line = vc_planner::plan_line(&self.program, &self.plan);
        match self.profiles.as_slice() {
            [] => line,
            [one] => format!("{line} · profile {one}"),
            many => format!("{line} · profiles {}", many.join(", ")),
        }
    }

    /// The plan as an indented tree, in run order.
    #[must_use]
    pub fn tree(&self) -> String {
        vc_planner::tree(&self.program, &self.plan)
    }

    /// The plan as JSON, for scripts and agents (D130).
    #[must_use]
    pub fn json(&self) -> Value {
        vc_planner::json(&self.program, &self.plan)
    }

    /// The plan as a Graphviz DOT graph.
    #[must_use]
    pub fn dot(&self) -> String {
        vc_planner::dot(&self.program, &self.plan)
    }

    /// How many test instances the plan runs.
    #[must_use]
    pub fn instance_count(&self) -> usize {
        self.plan.instance_count()
    }

    /// Problems that did not stop the plan, one line each.
    #[must_use]
    pub fn notices(&self) -> &[String] {
        &self.notices
    }

    /// The names of the plan's tests and instances, as a run of it reports them.
    #[must_use]
    pub fn names(&self) -> Names {
        Names::new(Arc::clone(&self.program), &self.plan)
    }
}

/// A planned run: the program with the settings applied, the plan, the active profiles, the
/// environment the run reads and the `.env` variables a `command:` adds to it.
pub struct Prepared {
    pub program: Arc<Program>,
    pub plan: Arc<Plan>,
    pub settings: Settings,
    pub profiles: Vec<ProfileId>,
    pub names: Vec<String>,
    pub notices: Vec<String>,
    pub environment: Arc<dyn Environment>,
    /// The `.env` variables the process environment does not set.
    pub dot_env: Vec<(String, String)>,
    /// The run's random source and the example rows drawn from it before planning.
    pub draw: Draw,
    /// Where a compiled program's `callback:` hooks go (D1072); `None` for the files on disk.
    pub callbacks: Option<Callbacks>,
}

/// What `vc run` adds to a plan request: its flags that are settings, the results `--failed`
/// runs again, `--seed`, which the example rows are drawn with too, and `--strict` (D248).
#[derive(Default)]
pub struct Extra {
    /// A program compiled already, from an SDK's overlays (D334), with its compile's notices,
    /// planned in place of the project on disk.
    pub program: Option<Valid>,
    /// The channel the program's callbacks go through, when it was compiled by an SDK.
    pub callbacks: Option<Callbacks>,
    pub flags: Vec<ConfigEntry>,
    pub rerun: Vec<TestRow>,
    pub seed: Option<u64>,
    pub strict: bool,
}

impl Prepared {
    /// The plan as `vc plan` shows it.
    pub fn report(&self) -> PlanReport {
        PlanReport {
            program: Arc::clone(&self.program),
            plan: Arc::clone(&self.plan),
            profiles: self.names.clone(),
            notices: self.notices.clone(),
        }
    }
}

impl Engine {
    /// Plans what `request` selects, as `vc run` would, without sending a request; its rows are
    /// labelled offline, by names written inline in the test files and masked by the config's
    /// rules alone; it never loads secrets and never shows a value drawn from the environment (D316).
    ///
    /// # Errors
    ///
    /// [`EngineError::Invalid`] when the project has errors, [`EngineError::Setting`] for a bad
    /// setting or an unknown profile, and [`EngineError::Selection`] when a selector cannot be
    /// read, matches nothing, or `--changed` or `--changed-since` cannot ask git.
    pub async fn plan(&self, request: &PlanRequest) -> Result<PlanReport, EngineError> {
        self.plan_with(request, Extra::default()).await
    }

    /// [`Engine::plan`] of `program`, an SDK's compile, in place of the files on disk: its plan
    /// is what a run of it runs (D1076).
    ///
    /// # Errors
    ///
    /// As [`Engine::plan`].
    pub async fn plan_compiled(
        &self,
        request: &PlanRequest,
        program: &CompiledProgram,
    ) -> Result<PlanReport, EngineError> {
        self.plan_with(request, Extra { program: Some(program.valid()), ..Extra::default() }).await
    }

    async fn plan_with(&self, request: &PlanRequest, extra: Extra) -> Result<PlanReport, EngineError> {
        let mut prepared = self.prepare(request, extra)?;
        examples::offline_labels(&prepared.program, Arc::make_mut(&mut prepared.plan)).await;
        Ok(prepared.report())
    }

    /// Reads the settings, compiles, applies the settings, picks the profiles and plans.
    pub(crate) fn prepare(&self, request: &PlanRequest, extra: Extra) -> Result<Prepared, EngineError> {
        let Extra { program, callbacks, mut flags, rerun, seed, strict } = extra;
        flags.splice(0..0, profile_flag(&request.profiles));
        let Layered { mut program, notices, mut settings, environment, dot_env, .. } =
            self.layered_for(program, (&request.sets, &flags))?;
        settings.apply(&mut program);
        settings.repeat = request.repeat;
        let (profiles, names) = profiles(&program, settings.profiles.as_ref())?;
        let mut selection = self.selection(&request.select)?;
        if !rerun.is_empty() {
            selection.ids = failed::selectors(&program, &rerun, request.repeat)?;
        }
        let mut draw = Draw::new(self.seed_or_captured(seed));
        let inputs = RunInputs::new(Arc::clone(&draw.random), Arc::clone(&environment));
        let inputs = inputs.with_profiles(profiles.clone()).with_vars(run::vars(&settings.vars));
        let inputs = inputs.with_overrides(run::vars(&settings.overrides)).with_repeat(settings.repeat);
        let today = Some(self.clock.today().to_string());
        let cells = settings.overrides.iter().cloned().collect();
        let options = PlanOptions { repeat: request.repeat, today, strict, cells, ..PlanOptions::default() };
        let plan = examples::planned(&program, &selection, (inputs, &mut draw, options))
            .map_err(|error| since(error, &request.select))?;
        if !rerun.is_empty() {
            failed::none_left(&plan)?;
        }
        let mut notices = notices;
        notices.extend(vc_planner::no_rows_notices(&program, &plan));
        notices.extend(crate::var_shadow::notices(&program, &settings));
        let plan = Arc::new(plan);
        Ok(Prepared { program, plan, settings, profiles, names, notices, environment, dot_env, draw, callbacks })
    }

    /// The planner's selection for `select`, with `--changed` or `--changed-since` asked of the
    /// vcs; `vc watch`'s saved files stand in for both.
    pub(crate) fn selection(&self, select: &SelectRequest) -> Result<Selection, EngineError> {
        let changed = match (&select.saved, select.changed.as_deref(), select.changed_since) {
            (Some(saved), _, _) => affected(saved, SAVED_SHARED),
            (None, Some(base), _) => self.changed(base)?,
            (None, None, Some(window)) => self.changed_within(window)?,
            (None, None, None) => None,
        };
        Ok(Selection {
            ids: select.ids.clone(),
            paths: select.paths.clone(),
            tags: select.tags.clone(),
            grep: select.grep.clone(),
            changed,
            include_skipped: select.include_skipped,
        })
    }

    /// The IDs of the definition files changed since `base` (`HEAD` when empty: the uncommitted
    /// and untracked changes); `None`, every file, when a file every test reads changed.
    fn changed(&self, base: &str) -> Result<Option<BTreeSet<String>>, EngineError> {
        let base = if base.is_empty() { DEFAULT_BASE } else { base };
        let paths = self.vcs.changed(base).map_err(|error| vcs_error(&error, "--changed"))?;
        Ok(affected(&paths, SHARED))
    }

    /// The IDs of the definition files changed in the last `window` (D249); `None`, every file,
    /// when a file every test reads changed.
    fn changed_within(&self, window: Duration) -> Result<Option<BTreeSet<String>>, EngineError> {
        let paths = self.vcs.changed_within(window).map_err(|error| vcs_error(&error, "--changed-since"))?;
        Ok(affected(&paths, SHARED))
    }
}

/// `error` with what `select` counts its changes from, when it is the refusal of a selection that
/// touches no test.
fn since(error: EngineError, select: &SelectRequest) -> EngineError {
    if !matches!(error, EngineError::NothingChanged { .. }) {
        return error;
    }
    let since = match (&select.saved, select.changed.as_deref(), select.changed_since) {
        (None, Some(base), _) => format!("`{}`", if base.is_empty() { DEFAULT_BASE } else { base }),
        (None, None, Some(window)) => format!("`{}`", window_text(window)),
        _ => "the last run".to_owned(),
    };
    EngineError::NothingChanged { since }
}

/// `window` as `--changed-since` takes it: whole days or hours.
fn window_text(window: Duration) -> String {
    let hours = window.as_secs() / 3600;
    match hours {
        0 => format!("{}s", window.as_secs()),
        h if h % 24 == 0 => format!("{}d", h / 24),
        h => format!("{h}h"),
    }
}

/// The IDs of the definition files among `paths`; `None`, every file, when one is `shared`.
fn affected(paths: &[SourcePath], shared: &[&str]) -> Option<BTreeSet<String>> {
    if paths.iter().any(|path| shared.contains(&path.as_str())) {
        return None;
    }
    Some(paths.iter().filter_map(SourcePath::file_id).collect())
}

/// `--profile`'s entry, when profiles are named: a comma list of them all, in order.
pub fn profile_flag(profiles: &[String]) -> Option<ConfigEntry> {
    (!profiles.is_empty()).then(|| ConfigEntry::new("profiles", profiles.join(","), "--profile"))
}

/// The active profiles, by ID and by name: those `named`, else the ones marked `default: true`
/// ([`vc_planner::active_profiles`]). An unknown name is a bad setting of the layer that set it.
pub fn profiles(program: &Program, named: Option<&Named>) -> Result<ActiveProfiles, EngineError> {
    let Some(named) = named.filter(|named| !named.names.is_empty()) else {
        return vc_planner::active_profiles(program, &[]).map_err(|error| plan_error(error, program));
    };
    vc_planner::active_profiles(program, &named.names).map_err(|error| EngineError::Setting {
        origin: named.origin.clone(),
        reason: error.to_string(),
        help: error.help(),
    })
}

/// The planner's refusal as the engine's: definition problems as a check report, selector
/// problems with their help.
pub fn plan_error(error: PlanError, program: &Program) -> EngineError {
    match error {
        PlanError::Diagnostics(found) => invalid(found.into_iter().collect(), program.files.clone(), Vec::new()),
        PlanError::NothingChanged => EngineError::NothingChanged { since: String::new() },
        nothing @ PlanError::NothingSelected { .. } => {
            EngineError::NothingSelected { reason: nothing.to_string(), help: nothing.help() }
        }
        other => EngineError::Selection { reason: other.to_string(), help: other.help() },
    }
}

/// `flag`, `--changed` or `--changed-since`, could not ask the vcs.
fn vcs_error(error: &VcsError, flag: &str) -> EngineError {
    let help = match error {
        VcsError::InvalidRef { .. } => Some("pass a branch, tag or commit, such as `--changed origin/main`".to_owned()),
        VcsError::Unavailable { .. } => Some(format!("install git, or run without `{flag}`")),
        _ => None,
    };
    EngineError::Selection { reason: format!("{flag}: {error}"), help }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
