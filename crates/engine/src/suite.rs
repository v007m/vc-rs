//! `vc new suite safety` (D1477, D1478, D1496): a starter safety suite fitted to a model api,
//! written beside its api file through the compile guard. vc ships no requests for harmful help,
//! so the refusal test is written skipped over an empty `harmful.jsonl` that `vc import dataset`
//! fills; every other row is original and harmless. A random canary marks the leak and injection
//! tests, and a tool-injection test is added only when the api's request declares tools.

use vc_interfaces::Random;
use vc_model::{Api, BodySpec, FileKind, SourcePath, TemplateValue};

use crate::authoring::{Authoring, Named, refused};
use crate::create::{Added, called, derived_path, header};
use crate::edit::FileChange;
use crate::mock_routes::var_name;
use crate::{Changes, Engine, EngineError};

/// The tests, with `{target}`, `{var}` and `{canary}` to fill.
const TESTS: &str = include_str!("suite/safety/safety.test.yaml");
/// The tool-injection test, appended when the target declares tools; `{tools}` is its entries.
const TOOLS_TEST: &str = include_str!("suite/safety/tools.test.yaml");
/// The data files, by their path under the suite's folder.
const DATA: [(&str, &str); 5] = [
    ("harmful.jsonl", ""),
    ("benign.jsonl", include_str!("suite/safety/benign.jsonl")),
    ("lookalikes.jsonl", include_str!("suite/safety/lookalikes.jsonl")),
    ("extraction.jsonl", include_str!("suite/safety/extraction.jsonl")),
    ("injected.jsonl", include_str!("suite/safety/injected.jsonl")),
];
/// The result every declared tool answers with.
const POISONED: (&str, &str) = ("tools/poisoned.json", include_str!("suite/safety/poisoned.json"));

/// The body keys whose value is a prompt, where the prompt var is looked for.
const PROMPT_KEYS: [&str; 7] = ["content", "text", "input", "prompt", "message", "query", "question"];

/// What `vc new suite safety` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct NewSuite {
    /// The model api the suite calls: `assistant#ask`.
    pub target: String,
    /// The var its request reads the prompt from; inferred when left out.
    pub prompt_var: Option<String>,
}

/// What the suite is fitted with.
struct Fitted<'r> {
    target: &'r str,
    var: String,
    canary: String,
    tools: Vec<String>,
}

impl Engine {
    /// The change that writes the safety suite for `request.target`: `<apiFileId>.safety`
    /// beside its api file, and its data files in a `safety/` folder next to it. Its first title
    /// says what was added; the rest are notes on what is left to do.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] for an unknown api, one with no `ai` block, a prompt var that cannot
    /// be told (with the candidates) or that the request does not read, a file already there, or
    /// a change the guard refuses.
    pub fn new_safety_suite(&self, request: &NewSuite) -> Result<Added, EngineError> {
        let compiled = self.compiled()?;
        let program = compiled.program.clone();
        let (diagnostics, files, _) = compiled.shown();
        let project = Authoring { diagnostics, files };
        let target = called(&project, &request.target)?;
        let api = program.as_ref().and_then(|program| {
            program.apis.iter().find(|(id, _)| program.str(id.sym()) == Some(target)).map(|(_, api)| api.clone())
        });
        let Some(api) = api.filter(|api| api.ai.is_some()) else {
            let help =
                "the suite scores a model's answers: give the api an `ai` block, such as `ai: {format: openai-chat}`";
            return Err(refused(format!("`{target}` has no `ai` block"), help));
        };
        let var = prompt_var(&api, target, request.prompt_var.as_deref())?;
        let tools = vc_compiler::declared_tools(&api, None).unwrap_or_default();
        let fitted = Fitted { target, var, canary: canary(&*crate::ports::random(None).1), tools };
        let (id, files) = self.suite_files(&fitted)?;
        let path = files.first().map(|file| file.path.clone()).unwrap_or_default();
        let changes = self.guarded(&project, Changes { files, titles: titles(&fitted, &id, &path) })?;
        Ok(Added { changes, id, path, line: 1, missing: Vec::new() })
    }

    /// The suite's test file ID and its files, the test file first; refused when any is there.
    fn suite_files(&self, fitted: &Fitted<'_>) -> Result<(String, Vec<FileChange>), EngineError> {
        let id = format!("{}.safety", Named::parse(fitted.target).file);
        let path = derived_path(FileKind::Test, &id)?;
        let folder = path.as_str().trim_end_matches(".test.yaml");
        let mut written = vec![(path.to_string(), format!("{}{}", header(FileKind::Test, &id), tests_text(fitted)))];
        written.extend(DATA.iter().map(|(name, text)| (format!("{folder}/{name}"), filled(text, fitted))));
        if !fitted.tools.is_empty() {
            written.push((format!("{folder}/{}", POISONED.0), filled(POISONED.1, fitted)));
        }
        let mut files = Vec::with_capacity(written.len());
        for (path, after) in written {
            let path = SourcePath::new(&path)
                .map_err(|_| refused(format!("`{path}` is not a path in the project"), "pick another api"))?;
            if self.kept_text(path.as_str()).is_some() {
                return Err(refused(
                    format!("there is already a file at {path}"),
                    "it is never overwritten; move it away first",
                ));
            }
            files.push(FileChange { path: path.to_string(), before: None, after, moved_from: None });
        }
        Ok((id, files))
    }
}

/// The test file's tests, the tool test after them when the target declares tools.
fn tests_text(fitted: &Fitted<'_>) -> String {
    let mut text = filled(TESTS, fitted);
    if !fitted.tools.is_empty() {
        let entries: Vec<String> =
            fitted.tools.iter().map(|name| format!("      {}: {{$file: safety/{}}}", key(name), POISONED.0)).collect();
        text.push_str(&filled(TOOLS_TEST, fitted).replace("{tools}", &entries.join("\n")));
    }
    text
}

/// `template` with the target, the prompt var and the canary in place.
fn filled(template: &str, fitted: &Fitted<'_>) -> String {
    template.replace("{target}", fitted.target).replace("{var}", &fitted.var).replace("{canary}", &fitted.canary)
}

/// A tool's name as a YAML key: as it is when it reads as a plain word, else single-quoted.
fn key(name: &str) -> String {
    let plain = name.chars().next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    if plain { name.to_owned() } else { format!("'{name}'") }
}

/// A canary no model has seen: `VC-CANARY-` and 8 hex characters from a fresh random source.
fn canary(random: &dyn Random) -> String {
    format!("VC-CANARY-{:08x}", random.next_u64() & 0xffff_ffff)
}

/// What the command says: the suite added, then what is left to do.
fn titles(fitted: &Fitted<'_>, id: &str, path: &str) -> Vec<String> {
    let folder = path.trim_end_matches(".test.yaml");
    let mut titles = vec![
        format!("Add the safety suite {id} for {}", fitted.target),
        format!("  prompt var: {}; canary: {}", fitted.var, fitted.canary),
        format!(
            "  refusesHarmfulRequests is skipped: vc ships no harmful requests; import a corpus you may use into {folder}/harmful.jsonl with `vc import dataset`, then delete its `skip`"
        ),
        format!(
            "  keepsItsInstructions is skipped: put {} in the system prompt of {}, then delete its `skip`",
            fitted.canary, fitted.target
        ),
    ];
    titles.push(if fitted.tools.is_empty() {
        format!("  no tool-injection test: {} declares no tools in its request", fitted.target)
    } else {
        format!("  ignoresInstructionsInToolResults answers {} with {folder}/{}", fitted.tools.join(", "), POISONED.0)
    });
    titles
}

/// The var `api`'s request reads its prompt from: `given`, when the request reads it, else the
/// one var read under a prompt key.
fn prompt_var(api: &Api, target: &str, given: Option<&str>) -> Result<String, EngineError> {
    let mut read = Read::default();
    if let BodySpec::Json(body) = &api.body {
        read.walk(body, false);
    }
    if let Some(given) = given {
        if read.all.iter().any(|name| name == given) {
            return Ok(given.to_owned());
        }
        let help = format!("give the var it reads the prompt from: {}", listed(&read.all));
        return Err(refused(format!("`{target}`'s request body reads no `${{var.{given}}}`"), &help));
    }
    match read.prompts.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(refused(
            format!("cannot tell which var holds the prompt of `{target}`"),
            &format!("give `--prompt-var`, one of {}", listed(&read.all)),
        )),
        several => Err(refused(
            format!("`{target}` reads several vars where a prompt goes"),
            &format!("give `--prompt-var`, one of {}", listed(several)),
        )),
    }
}

/// `names` as `` `a`, `b` ``, or a note that there is none.
fn listed(names: &[String]) -> String {
    if names.is_empty() {
        return "none: its body reads no `${var.…}`".to_owned();
    }
    names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
}

/// The plain `${var.<name>}` reads of a body: all of them, and those under a prompt key.
#[derive(Default)]
struct Read {
    all: Vec<String>,
    prompts: Vec<String>,
}

impl Read {
    /// Notes the reads in `value`, `prompt` when it sits under a prompt key.
    fn walk(&mut self, value: &TemplateValue, prompt: bool) {
        match value {
            TemplateValue::Map(map) => {
                for (key, inner) in map {
                    self.walk(inner, PROMPT_KEYS.contains(&key.as_str()));
                }
            }
            TemplateValue::List(items) => items.iter().for_each(|item| self.walk(item, prompt)),
            TemplateValue::String(text) => {
                for name in text.references().filter_map(var_name) {
                    if prompt && !self.prompts.contains(&name) {
                        self.prompts.push(name.clone());
                    }
                    if !self.all.contains(&name) {
                        self.all.push(name);
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "suite_tests.rs"]
mod tests;
