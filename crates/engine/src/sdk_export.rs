//! What `vc sdk serve`'s `Export` gives (D335, D1075): each overlay file of a compiled program in
//! the house style, less what only the SDK's test runner can run. A test that reaches a
//! `callback:` (in its own tree, its file's lifecycle, or the hooks of an api it calls) is cut;
//! an api or load file holding one, and a test file left with no test, is left out whole.

use std::collections::BTreeMap;

use vc_model::{ActionKind, CALLBACK_PREFIX, FileKind, Program, SourceFileId, SourcePath};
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
        let left_out = left_out_apis(&files);
        let mut export = Export::default();
        for file in &files {
            match file.kind {
                Some(FileKind::Test) => cut_tests(&mut export, file, (program.program(), &left_out))?,
                _ => kept_unless_called_back(&mut export, file),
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

/// `file` whole, or listed and left out when it holds a callback.
fn kept_unless_called_back(export: &mut Export, file: &Formatted<'_>) {
    let found = callbacks(file.document.root());
    if found.is_empty() {
        export.files.insert(file.path.to_owned(), file.document.text().to_owned());
    } else {
        export.runner_only.push(RunnerOnly { path: file.path.to_owned(), test: String::new(), callbacks: found });
    }
}

/// `file` with each test that reaches a callback cut and listed; left out whole when no test is
/// left.
fn cut_tests(
    export: &mut Export,
    file: &Formatted<'_>,
    (program, left_out): (&Program, &LeftOut),
) -> Result<(), EngineError> {
    let root = file.document.root();
    let lifecycle: Vec<String> =
        root.entries().iter().filter(|entry| entry.key != "tests").flat_map(|entry| callbacks(&entry.value)).collect();
    let items = root.get("tests").map(Node::items).unwrap_or_default();
    let mut cut = Vec::new();
    for item in items {
        let test = format!("{}#{}", file_id(file.path), item.get("id").and_then(Node::as_str).unwrap_or_default());
        let mut found = lifecycle.clone();
        add_new(&mut found, callbacks(item));
        add_new(&mut found, called(program, &test, left_out));
        if !found.is_empty() {
            cut.push(file.document.remove(item).map_err(internal)?);
            export.runner_only.push(RunnerOnly { path: file.path.to_owned(), test, callbacks: found });
        }
    }
    if !lifecycle.is_empty() || (!items.is_empty() && cut.len() == items.len()) {
        export.runner_only.push(RunnerOnly { path: file.path.to_owned(), test: String::new(), callbacks: lifecycle });
    } else {
        let text = file.document.apply(&cut).map_err(internal)?.text().to_owned();
        export.files.insert(file.path.to_owned(), text);
    }
    Ok(())
}

/// The callbacks of the left-out api files whose apis `test` calls.
fn called(program: &Program, test: &str, left_out: &LeftOut) -> Vec<String> {
    let found = program.tests.values().find(|found| program.str(found.id.sym()) == Some(test));
    let actions = found.map(|found| found.before.iter().chain(crate::list_detail::body(found)).chain(&found.after));
    let kinds =
        actions.into_iter().flatten().filter_map(|action| program.actions.get(usize::try_from(action.index()).ok()?));
    let apis =
        kinds.filter_map(|action| if let ActionKind::Call(api) = &action.kind { program.str(api.sym()) } else { None });
    let files = apis.filter_map(|api| left_out.get(api.split_once('#').map_or(api, |(file, _)| file)));
    let mut ids = Vec::new();
    for found in files {
        add_new(&mut ids, found.clone());
    }
    ids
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
