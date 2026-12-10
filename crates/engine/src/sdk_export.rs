//! What `vc sdk serve`'s `Export` gives (D335, D1075): each overlay file of a compiled program in
//! the house style, less what only the SDK's test runner can run. A test that reaches a
//! `callback:` (in its own tree, its file's lifecycle, the hooks of an api it or its lifecycle
//! calls, or a test it reuses that reaches one) is cut; an api file holding one, a load file
//! holding or mixing one, and a test file left with no test, is left out whole.

use std::collections::BTreeMap;

use vc_model::{ActionId, ActionKind, CALLBACK_PREFIX, FileKind, Program, SourceFileId, SourcePath};
use vc_parser::{Document, Node, Syntax};

use crate::compilation::exported;
use crate::edit::internal;
use crate::{CompiledProgram, Engine, EngineError};

/// A compiled program's overlay, exported.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Export {
    /// Each file exported, by project path, in the house style: the YAML `vc build` writes.
    pub files: BTreeMap<String, String>,
    /// What was cut or left out because only the SDK's runner can run it, in path order.
    pub runner_only: Vec<RunnerOnly>,
}

/// A test cut from an exported file, or a file left out whole.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RunnerOnly {
    /// The overlay file's project path.
    pub path: String,
    /// The cut test's full ID; empty when the whole file was left out.
    pub test: String,
    /// The ids of the callbacks it reaches, bare (`cb1`), in the order written.
    pub callbacks: Vec<String>,
}

/// The callbacks of each api file left out, by file ID.
type LeftOut = BTreeMap<String, Vec<String>>;

/// The callbacks each test reaches, by full ID, and each test file's lifecycle, by file ID.
#[derive(Default)]
struct Reach {
    tests: BTreeMap<String, Vec<String>>,
    files: BTreeMap<String, Vec<String>>,
}

/// One overlay file, formatted and parsed.
struct Formatted<'a> {
    path: &'a str,
    kind: Option<FileKind>,
    document: Document,
}

impl Engine {
    /// Each overlay file of `program` in the house style, as `vc fmt` writes it, by path, with
    /// what only the SDK's runner can run cut or left out and listed (D335, D1075). JSON text
    /// comes out as block YAML.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] when an overlay cannot be formatted, or a test cut from it, without
    /// changing what the rest says.
    pub fn export(&self, program: &CompiledProgram) -> Result<Export, EngineError> {
        let files = program.overlay().iter().map(|(path, text)| formatted(path, text));
        let files = files.collect::<Result<Vec<_>, _>>()?;
        let reach = reach(program.program(), &files, &left_out_apis(&files));
        let mut export = Export::default();
        for file in &files {
            match file.kind {
                Some(FileKind::Test) => cut_tests(&mut export, file, &reach)?,
                Some(FileKind::Load) => kept_unless(&mut export, file, mixed(program.program(), file, &reach)),
                _ => kept_unless(&mut export, file, callbacks(file.document.root())),
            }
        }
        Ok(export)
    }
}

fn formatted<'a>(path: &'a str, text: &str) -> Result<Formatted<'a>, EngineError> {
    let source = SourcePath::new(path).map_err(internal)?;
    let document = Document::parse(SourceFileId::new(0), Syntax::Yaml, exported(path, text)?).map_err(internal)?;
    Ok(Formatted { path, kind: FileKind::from_path(&source), document })
}

/// The api files that hold a callback, by file ID, with their callbacks.
fn left_out_apis(files: &[Formatted<'_>]) -> LeftOut {
    let apis = files.iter().filter(|file| file.kind == Some(FileKind::Api));
    let called_back = apis.map(|file| (file_id(file.path), callbacks(file.document.root())));
    called_back.filter(|(_, found)| !found.is_empty()).collect()
}

/// `file` whole, or listed and left out when it reaches the callbacks `found`.
fn kept_unless(export: &mut Export, file: &Formatted<'_>, found: Vec<String>) {
    if found.is_empty() {
        export.files.insert(file.path.to_owned(), file.document.text().to_owned());
    } else {
        export.runner_only.push(RunnerOnly { path: file.path.to_owned(), test: String::new(), callbacks: found });
    }
}

/// `file` with each test that reaches a callback cut and listed; left out whole when its
/// lifecycle reaches one (listing those) or no test is left (listing what its tests reach).
fn cut_tests(export: &mut Export, file: &Formatted<'_>, reach: &Reach) -> Result<(), EngineError> {
    let id = file_id(file.path);
    let lifecycle = reach.files.get(&id).cloned().unwrap_or_default();
    let items = file.document.root().get("tests").map(Node::items).unwrap_or_default();
    let (mut cut, mut reached) = (Vec::new(), Vec::new());
    for item in items {
        let test = format!("{id}#{}", item.get("id").and_then(Node::as_str).unwrap_or_default());
        let found = reach.tests.get(&test).cloned().unwrap_or_default();
        if !found.is_empty() {
            cut.push(file.document.remove(item).map_err(internal)?);
            add_new(&mut reached, found.clone());
            export.runner_only.push(RunnerOnly { path: file.path.to_owned(), test, callbacks: found });
        }
    }
    if !lifecycle.is_empty() || (!items.is_empty() && cut.len() == items.len()) {
        let callbacks = if lifecycle.is_empty() { reached } else { lifecycle };
        export.runner_only.push(RunnerOnly { path: file.path.to_owned(), test: String::new(), callbacks });
    } else {
        let text = file.document.apply(&cut).map_err(internal)?.text().to_owned();
        export.files.insert(file.path.to_owned(), text);
    }
    Ok(())
}

/// The callbacks a load file holds, then those its mix's tests reach.
fn mixed(program: &Program, file: &Formatted<'_>, reach: &Reach) -> Vec<String> {
    let id = file_id(file.path);
    let mut found = callbacks(file.document.root());
    let scenario = program.loads.values().find(|load| program.str(load.id.sym()) == Some(id.as_str()));
    for entry in scenario.iter().flat_map(|load| &load.mix) {
        let test = program.str(entry.test.sym()).unwrap_or_default();
        add_new(&mut found, reach.tests.get(test).cloned().unwrap_or_default());
    }
    found
}

/// What each test and test file reaches: what its text holds, then, until nothing changes, the
/// callbacks of the left-out api files and of the tests its file's lifecycle and its own actions
/// call or reuse.
fn reach(program: &Program, files: &[Formatted<'_>], left_out: &LeftOut) -> Reach {
    let mut reach = written(files);
    loop {
        let mut grew = false;
        for file in program.test_files.values() {
            let blocks = &file.lifecycle;
            let actions = blocks.before_all.iter().chain(&blocks.after_all).chain(&blocks.before_each);
            let found = through(program, actions.chain(&blocks.after_each), (left_out, &reach));
            grew |= add_to(&mut reach.files, program.str(file.id.sym()).unwrap_or_default(), found);
        }
        for test in program.tests.values() {
            let mut found =
                reach.files.get(program.str(test.file.sym()).unwrap_or_default()).cloned().unwrap_or_default();
            let actions = test.before.iter().chain(crate::list_detail::body(test)).chain(&test.after);
            add_new(&mut found, through(program, actions, (left_out, &reach)));
            grew |= add_to(&mut reach.tests, program.str(test.id.sym()).unwrap_or_default(), found);
        }
        if !grew {
            return reach;
        }
    }
}

/// The callbacks the overlay's test files hold: each file's outside `tests`, and each test's
/// those plus its own.
fn written(files: &[Formatted<'_>]) -> Reach {
    let mut reach = Reach::default();
    for file in files.iter().filter(|file| file.kind == Some(FileKind::Test)) {
        let (id, root) = (file_id(file.path), file.document.root());
        let lifecycle: Vec<String> = root
            .entries()
            .iter()
            .filter(|entry| entry.key != "tests")
            .flat_map(|entry| callbacks(&entry.value))
            .collect();
        for item in root.get("tests").map(Node::items).unwrap_or_default() {
            let test = format!("{id}#{}", item.get("id").and_then(Node::as_str).unwrap_or_default());
            let mut found = lifecycle.clone();
            add_new(&mut found, callbacks(item));
            reach.tests.insert(test, found);
        }
        reach.files.insert(id, lifecycle);
    }
    reach
}

/// The callbacks `actions` reach: those of each left-out api file they call and of each test
/// they reuse.
fn through<'a>(
    program: &Program,
    actions: impl Iterator<Item = &'a ActionId>,
    (left_out, reach): (&LeftOut, &Reach),
) -> Vec<String> {
    let mut found = Vec::new();
    for action in actions.filter_map(|action| program.actions.get(usize::try_from(action.index()).ok()?)) {
        let reached = match &action.kind {
            ActionKind::Call(api) => {
                let api = program.str(api.sym()).unwrap_or_default();
                left_out.get(api.split_once('#').map_or(api, |(file, _)| file))
            }
            ActionKind::Test(test) => reach.tests.get(program.str(test.sym()).unwrap_or_default()),
            _ => None,
        };
        add_new(&mut found, reached.cloned().unwrap_or_default());
    }
    found
}

/// Adds `found` to `key`'s entry in `map`; whether that entry grew.
fn add_to(map: &mut BTreeMap<String, Vec<String>>, key: &str, found: Vec<String>) -> bool {
    let entry = map.entry(key.to_owned()).or_default();
    let before = entry.len();
    add_new(entry, found);
    entry.len() > before
}

/// The ID of the file at `path`.
fn file_id(path: &str) -> String {
    SourcePath::new(path).ok().and_then(|path| path.file_id()).unwrap_or_default()
}

/// The ids of the callbacks `node` holds as a `function:`, in the order written, each once.
fn callbacks(node: &Node) -> Vec<String> {
    let mut found = Vec::new();
    walk(node, &mut found);
    found
}

fn walk(node: &Node, found: &mut Vec<String>) {
    for entry in node.entries() {
        match entry.value.as_str().and_then(|text| text.strip_prefix(CALLBACK_PREFIX)) {
            Some(id) if entry.key == "function" => add_new(found, [id.to_owned()]),
            _ => walk(&entry.value, found),
        }
    }
    for item in node.items() {
        walk(item, found);
    }
}

/// Adds each of `ids` that `found` does not hold yet.
fn add_new(found: &mut Vec<String>, ids: impl IntoIterator<Item = String>) {
    for id in ids {
        if !found.contains(&id) {
            found.push(id);
        }
    }
}

#[cfg(test)]
#[path = "sdk_export_tests.rs"]
mod tests;
