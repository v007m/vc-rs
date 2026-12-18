//! `tools` entries (D1357, D1367): each answers one tool the model calls, on a looped call, its
//! api or its api file. An entry is one of `result`, `results`, `call` and `error` (or the
//! shorthand: a string, a list or `{$file: …}`); `call` may have `vars` and `result` beside it.
//! None or two forms, `vars` without `call`, a name that is not `^[A-Za-z0-9_-]{1,64}$`, more
//! than 64 entries and a literal result over 256 KiB are V2224. A `call:` names a project api
//! literally (a template is V2302, an unknown api V2003); naming the looped api, an api a model
//! score names or a stream api is V2224, and so is a var it sets from `tool` that the api reads
//! in its `baseUrl`, the part of its `path` before the first `/`, or its auth (the host rule).

use std::collections::BTreeMap;

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FILE_KEY, FileKind, LoopLimits, Namespace, Protocol, Segment, is_tool_name};
use vc_parser::{Entry, Node, Value};

use super::data::Data;
use super::model_scores::{self, Asker};
use super::project::{self, Item, Project, Source};
use super::uses::piece_refs;
use super::{protocol_keys, refs};
use crate::schema;

/// The keys that say how an entry answers; `result` goes beside `call` too.
const FORMS: [&str; 5] = ["result", "results", "call", "error", FILE_KEY];

/// What one check of an entry is told: the project, its data, and the model apis.
struct Cx<'c, 'a> {
    project: &'c Project<'a>,
    data: &'c Data<'a>,
    models: BTreeMap<String, Asker>,
}

/// One `tools` map, where it is written, and the api it answers for, when it is one api's.
struct Holder<'n> {
    source: &'n Source<'n>,
    entry: &'n Entry,
    looped: Option<String>,
}

pub fn check(project: &Project<'_>, data: &Data<'_>) -> Diagnostics {
    let cx = Cx { project, data, models: model_scores::model_apis(project) };
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        for holder in holders(project, source) {
            diagnostics.extend(cx.map(&holder));
        }
    }
    diagnostics
}

/// Every `tools` map of `source`: its api file's and its apis', and those of its calls.
fn holders<'n>(project: &Project<'n>, source: &'n Source<'n>) -> Vec<Holder<'n>> {
    let root = source.root;
    let mut found: Vec<Holder<'n>> = Vec::new();
    if source.kind == FileKind::Api {
        found.extend(root.entry("tools").map(|entry| Holder { source, entry, looped: None }));
        for api in project::list(root, "apis") {
            let looped = project::text(api, "id").map(|id| source.full(id));
            found.extend(api.entry("tools").map(|entry| Holder { source, entry, looped }));
        }
    }
    for (call, _) in protocol_keys::calls(project, source) {
        let looped = project::text(call, "call").map(|written| source.resolve(written));
        found.extend(call.entry("tools").map(|entry| Holder { source, entry, looped }));
    }
    found
}

/// Every `{$file: …}` result of a `tools` entry in `source`, which the engine reads for the
/// compile (D1357).
pub fn files<'n>(source: &Source<'n>) -> Vec<&'n Node> {
    let root = source.root;
    let tests = project::list(root, "tests").iter().filter(|_| source.kind == FileKind::Test);
    let holders = project::list(root, "apis").iter().chain(tests).chain(project::actions(source));
    let maps = root.get("tools").into_iter().chain(holders.filter_map(|node| node.get("tools")));
    let results = maps.flat_map(Node::entries).flat_map(|entry| results(&entry.value));
    results.filter(|node| is_file(node)).collect()
}

/// The results an entry writes: itself as shorthand, its `result`, or its `results`.
fn results(entry: &Node) -> Vec<&Node> {
    if !matches!(entry.value, Value::Map(_)) || is_file(entry) {
        return vec![entry];
    }
    let mut found: Vec<&Node> = entry.get("result").into_iter().collect();
    found.extend(project::list(entry, "results"));
    found
}

/// Whether `node` is a `{$file: …}` map.
pub fn is_file(node: &Node) -> bool {
    matches!(node.entries(), [only] if only.key == FILE_KEY)
}

impl Cx<'_, '_> {
    fn map(&self, holder: &Holder<'_>) -> Vec<Diagnostic> {
        let entries = holder.entry.value.entries();
        let mut found = Vec::new();
        if entries.len() > LoopLimits::TOOLS {
            let message = format!("{} tools are written; a loop answers at most {}", entries.len(), LoopLimits::TOOLS);
            found.push(unfit(holder.entry.key_span, message, "split the conversation, or drop tools it never calls"));
        }
        for entry in entries {
            found.extend(name(entry));
            found.extend(forms(entry));
            found.extend(results(&entry.value).into_iter().filter_map(|result| self.size(holder.source, result)));
            found.extend(self.call(holder, entry));
        }
        found
    }

    /// V2224 for a result over [`LoopLimits::RESULT_BYTES`]: as written, or the file it names.
    fn size(&self, source: &Source<'_>, result: &Node) -> Option<Diagnostic> {
        let written = result.span.byte_range().len();
        let size = if is_file(result) {
            serde_json::to_string(&schema::to_json(self.data.file_at(source, result)?)).map_or(0, |text| text.len())
        } else {
            written
        };
        (size > LoopLimits::RESULT_BYTES).then(|| {
            let message =
                format!("the result is {size} bytes; a tool's result is at most {}", LoopLimits::RESULT_BYTES);
            unfit(result.span, message, "send the model what it needs: a smaller file, or a `call:` to an api")
        })
    }

    /// The problems of a `call:` entry: its api, and the vars it sets from `tool`.
    fn call(&self, holder: &Holder<'_>, entry: &Entry) -> Vec<Diagnostic> {
        let Some(written) = entry.value.get("call") else { return Vec::new() };
        let Some(text) = written.as_str() else { return Vec::new() };
        if text.contains("${") {
            let diagnostic = Diagnostic::new(Code::V2302, written.span, "a `call:` tool names its api literally");
            return vec![diagnostic.label("a template").help("write the api's ID, such as `orders#cancel`")];
        }
        if let Some(unknown) = refs::api(self.project, (holder.source, written)) {
            return vec![unknown];
        }
        let full = holder.source.resolve(text);
        let Some(item) = self.project.apis.get(&full).copied() else { return Vec::new() };
        let mut found: Vec<Diagnostic> = self.callee(holder, (written, &full), item).into_iter().collect();
        found.extend(super::tool_reach::check(self.project, (holder.source, &entry.value), (item, &full)));
        found
    }

    /// V2224 when the called api is the looped one, a model score's or a stream's.
    fn callee(&self, holder: &Holder<'_>, (written, full): (&Node, &str), item: Item<'_>) -> Option<Diagnostic> {
        let source = self.project.source(item);
        let protocol = self.project.protocol(source.root, item.node);
        let why = if holder.looped.as_deref() == Some(full) {
            "it is the api the loop talks with".to_owned()
        } else if let Some(asker) = self.models.get(full) {
            format!("{} calls it, and its call is not an action", asker.who())
        } else if matches!(protocol, Protocol::Sse | Protocol::Websocket) {
            "it opens a stream, which has no single result".to_owned()
        } else {
            return None;
        };
        let message = format!("a tool cannot call `{full}`: {why}");
        Some(unfit(written.span, message, "call an api of the service the model acts on"))
    }
}

/// V2224 for a tool name that is not `^[A-Za-z0-9_-]{1,64}$`.
fn name(entry: &Entry) -> Option<Diagnostic> {
    (!is_tool_name(&entry.key)).then(|| {
        let message = format!("`{}` is not a tool name a model can call", entry.key);
        let help = "a tool's name is 1 to 64 letters, digits, `_` or `-`, as the model's api declares it";
        unfit(entry.key_span, message, help)
    })
}

/// V2224 for an entry with none or two forms, or `vars` without `call`; a key of no form is the
/// shape check's V1004.
fn forms(entry: &Entry) -> Vec<Diagnostic> {
    let node = &entry.value;
    if !matches!(node.value, Value::Map(_)) || is_file(node) {
        return Vec::new();
    }
    if node.entries().iter().any(|e| !FORMS.contains(&e.key.as_str()) && e.key != "vars") {
        return Vec::new();
    }
    let written: Vec<&Entry> = node.entries().iter().filter(|e| FORMS.contains(&e.key.as_str())).collect();
    let call = node.get("call").is_some();
    let mut found = Vec::new();
    match written.as_slice() {
        [] => found.push(unfit(entry.key_span, format!("the tool `{}` has no answer", entry.key), FORMS_HELP)),
        [_] => {}
        [_, _] if call && node.get("result").is_some() => {}
        [_, second, ..] => {
            let message =
                format!("write only one of `result`, `results`, `call` and `error`; `{}` is also written", second.key);
            found.push(unfit(second.key_span, message, FORMS_HELP));
        }
    }
    if let Some(vars) = node.entry("vars").filter(|_| !call) {
        found.push(unfit(
            vars.key_span,
            "`vars` goes beside `call`".to_owned(),
            "vars are for the api a `call:` tool runs",
        ));
    }
    found
}

const FORMS_HELP: &str = "answer with `result`, `results` (one per call), `call` (with `vars` and `result`) or `error`";

/// A V2224 at `span`.
pub fn unfit(span: vc_model::SourceSpan, message: String, help: &str) -> Diagnostic {
    Diagnostic::new(Code::V2224, span, message).label("does not fit a loop").help(help.to_owned())
}

/// Whether a reference reads `var.<name>` for one of `names`.
pub fn reads_var(reference: &vc_model::Reference, names: &[&str]) -> bool {
    reference.ns == Namespace::Var
        && matches!(reference.path.segments.first(), Some(Segment::Key(key)) if names.contains(&key.as_str()))
}

/// The names of `vars` in `entry` set from the `tool` root.
pub fn from_tool<'n>(source: &Source<'_>, entry: &'n Node) -> Vec<&'n str> {
    let reads_tool = |value: &Node| {
        let mut references = Vec::new();
        source.pieces(value.span, &[]).for_each(|piece| piece_refs(piece, &mut references));
        references.iter().any(|reference| reference.ns == Namespace::Tool)
    };
    let vars = entry.get("vars").map(Node::entries).unwrap_or_default();
    vars.iter().filter(|var| reads_tool(&var.value)).map(|var| var.key.as_str()).collect()
}
