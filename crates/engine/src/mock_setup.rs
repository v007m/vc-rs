//! What `Engine::mock` gathers before it listens: the apis a selection names, each selected
//! file's spec snapshot and recording, the route list, the `--set` hints and the recorder.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use vc_adapter_system::SystemEnvironment;
use vc_executor::Redactor;
use vc_interfaces::{SpecFetcher, TlsSpec};
use vc_model::{ApiId, Part, Program, Protocol, SourceFileId, SourcePath};
use vc_parser::Syntax;

use crate::Engine;
use crate::error::EngineError;
use crate::mock::MockRoute;
use crate::mock_answer::{Answers, Saved};
use crate::mock_record::{Files, Recorder, base, entries, mocks_path, shown};
use crate::mock_routes::{Routes, var_name};
use crate::mock_store::Plan;
use crate::snapshot_guard::snapshot_path;

/// The apis a selection names, in program order: the `http` ones served, the rest skipped.
pub struct Picked {
    pub served: Vec<ApiId>,
    /// Each api left out, as `<api id> (<type>)`.
    pub skipped: Vec<String>,
    /// The file IDs of the served apis, in order.
    pub files: Vec<String>,
}

/// The apis `selectors` name (every api when there are none): a file ID or a full api ID each.
///
/// # Errors
///
/// [`EngineError::Selection`] for a selector that names nothing, and
/// [`EngineError::NothingSelected`] when no `http` api is left.
pub fn pick(program: &Program, selectors: &[String]) -> Result<Picked, EngineError> {
    if let Some(unknown) = selectors.iter().find(|selector| !names_something(program, selector)) {
        return Err(EngineError::Selection {
            reason: format!("no api file or api is called `{unknown}`"),
            help: Some("`vc mock` takes file IDs such as `users` and api IDs such as `users#getUser`".to_owned()),
        });
    }
    let mut picked = Picked { served: Vec::new(), skipped: Vec::new(), files: Vec::new() };
    for api in program.apis.values() {
        let (id, file) = (word(program, api.id.sym()), word(program, api.group.sym()));
        let chosen = selectors.is_empty() || selectors.iter().any(|selector| selector == id || selector == file);
        if !chosen {
            continue;
        }
        if api.protocol != Protocol::Http {
            picked.skipped.push(format!("{id} ({})", api.protocol.key()));
            continue;
        }
        picked.served.push(api.id);
        if !picked.files.iter().any(|held| held == file) {
            picked.files.push(file.to_owned());
        }
    }
    if picked.served.is_empty() {
        return Err(EngineError::NothingSelected {
            reason: "no `http` api to serve".to_owned(),
            help: Some("`vc mock` serves `http` apis only; name a file or api that has one".to_owned()),
        });
    }
    Ok(picked)
}

fn word(program: &Program, sym: vc_model::Sym) -> &str {
    program.str(sym).unwrap_or_default()
}

fn names_something(program: &Program, selector: &str) -> bool {
    let api = || program.apis.values().any(|api| word(program, api.id.sym()) == selector);
    let file = || program.api_groups.keys().any(|id| word(program, id.sym()) == selector);
    if selector.contains('#') { api() } else { file() }
}

/// The routes as listed: in selection order, each with where its answers come from.
pub fn listed(answers: &Answers, routes: &Routes, plan: Option<&Plan>) -> Vec<MockRoute> {
    let program = &answers.program;
    let named = |id: ApiId| word(program, id.sym()).to_owned();
    let each = routes.all().iter().enumerate().filter_map(|(index, route)| {
        let api = program.apis.get(&route.api)?;
        let shadowed_by = routes.shadowed_by(index).map(named);
        Some(MockRoute {
            method: api.method.name().to_owned(),
            path: route.shape(),
            api: named(api.id),
            answer: answers.how(api).word().to_owned(),
            // A shadowed route is never reached, so the store never answers it.
            crud: shadowed_by.is_none() && plan.is_some_and(|plan| plan.ops.contains_key(&api.id)),
            shadowed_by,
        })
    });
    each.collect()
}

/// The var each served file's `baseUrl` is, when it is exactly one `${var.<name>}`; no repeats.
pub fn hints(program: &Program, files: &[String]) -> Vec<String> {
    let mut hints: Vec<String> = Vec::new();
    for group in
        program.api_groups.values().filter(|group| files.iter().any(|file| file == word(program, group.id.sym())))
    {
        let parts = group.base_url.as_ref().map(|url| url.parts.as_slice());
        let Some([Part::Ref(reference)]) = parts else { continue };
        if let Some(name) = var_name(reference).filter(|name| !hints.contains(name)) {
            hints.push(name);
        }
    }
    hints
}

impl Engine {
    /// The answers for `files`' apis: their spec snapshots and recordings, drawing from `seed`.
    pub(crate) fn mock_answers(&self, program: &Arc<Program>, files: &[String], seed: u64) -> Answers {
        Answers {
            program: Arc::clone(program),
            snapshots: self.mock_snapshots(files),
            saved: self.mock_recordings(files),
            seed,
            started_ms: self.clock.now_ms(),
        }
    }

    /// Each of `files`' spec snapshots that can be read, by file ID.
    fn mock_snapshots(&self, files: &[String]) -> HashMap<String, Value> {
        let read = |file: &String| {
            let path = snapshot_path(file);
            let bytes = self.sources.read_bytes(&SourcePath::new(&path).ok()?).ok()?;
            Some((file.clone(), self.pasted_fetcher().decode(&path, &bytes).ok()?))
        };
        files.iter().filter_map(read).collect()
    }

    /// Each of `files`' recordings, by file ID; a file that is missing or not YAML holds none.
    fn mock_recordings(&self, files: &[String]) -> HashMap<String, Vec<Saved>> {
        let read = |file: &String| {
            let bytes = self.sources.read_bytes(&SourcePath::new(&mocks_path(file)).ok()?).ok()?;
            let text = String::from_utf8(bytes).ok()?;
            let (node, _) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, &text);
            Some((file.clone(), entries(&vc_compiler::to_json(&node?))))
        };
        files.iter().filter_map(read).collect()
    }

    /// The recorder for `--record <url>`, masking with the program's redactor and holding the
    /// recordings `answers` read.
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] for `--record` when the URL is not one, the engine cannot write
    /// files, or the HTTP client cannot be built.
    pub(crate) fn mock_recorder(&self, answers: &Answers, url: &str) -> Result<Recorder, EngineError> {
        let target = base(url)?;
        let setting = |reason: String| EngineError::Setting { origin: "--record".to_owned(), reason, help: None };
        let writer = self.writer.clone().ok_or_else(|| setting("this engine cannot write project files".to_owned()))?;
        let environment = self.environment.clone().unwrap_or_else(|| Arc::new(SystemEnvironment::capture()));
        let ports = self
            .transports
            .build(&TlsSpec::default(), environment.as_ref())
            .map_err(|error| setting(error.to_string()))?;
        let redactor = Arc::new(Redactor::for_config(&answers.program.config));
        let files = Files::spawn(writer, shown(&target), answers.saved.clone());
        Ok(Recorder::new(target, (ports.transport, redactor), files))
    }
}
