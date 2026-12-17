//! The compile-parts stage: compiles each leaf the shape-check found into a [`Piece`].
//!
//! Templates are parsed, their roots checked for the spot (D125) and their pipe chains checked
//! (D145); durations, sizes and statuses are parsed; matchers are validated (V2306); CEL is
//! checked with [`CelCompiler::check`]. Which step ids a template may read is the linker's work,
//! so a step root is left alone here unless it is a bare `status`, `headers` or `body` (D150).
//! CEL is checked whole, so it may read the `id` of any action in the same file.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{
    CelProgram, CelSource, Duration, Matcher, Namespace, Part, Reference, ScalarSource, ScalarStyle, Size, SourceSpan,
    StringTable, Sym, Template, TemplateValue,
};
use vc_parser::{Node, Value};
use vc_template::{CelCompiler, PipeRegistry, ROW_HELP, ROW_ROOTS, Roots, TemplateError, ValueType};

use crate::link::ProtocolRulesRegistry;
use crate::shape_check;
use crate::shape_check::{Leaf, LeafTy, Walk};
use crate::shapes::Scope;
use crate::{matchers, value};

/// One compiled value, keyed by its node's span in a [`FileUnit`](crate::stage::FileUnit).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Piece {
    /// Text with templates.
    Template(Template),
    /// A duration.
    Duration(Duration),
    /// A size.
    Size(Size),
    /// A status check or another matcher.
    Matcher(Matcher),
    /// A checked CEL expression.
    Cel(CelProgram),
    /// Any value.
    Value(TemplateValue),
}

/// What compiling parts needs besides the file: built once per compile.
pub struct Tools {
    cel: CelCompiler,
    pipes: PipeRegistry,
    rules: ProtocolRulesRegistry,
}

impl Tools {
    /// The CEL compiler, the built-in pipes and the compile rules of every api type.
    pub fn new() -> Self {
        Self { cel: CelCompiler::new(), pipes: PipeRegistry::builtin(), rules: ProtocolRulesRegistry::builtin() }
    }

    /// What of `node`, the leaf at `path`, compiles: of an api's `body`, the parts its type's
    /// rules name as templates; of anything else, all of it.
    fn lowered<'n>(&self, root: &'n Node, (path, node): (&[usize], &'n Node)) -> Vec<&'n Node> {
        let Some(api) = body_owner(root, path) else { return vec![node] };
        let Ok(rules) = self.rules.get(crate::link::protocol(root, api)) else { return vec![node] };
        let Some(keys) = rules.templated_body_keys() else { return vec![node] };
        keys.iter().filter_map(|key| node.get(key)).collect()
    }
}

/// The state of compiling one file's parts.
pub struct Cx<'a> {
    /// The file's text, to tell how each scalar is quoted.
    pub text: &'a str,
    /// Interned names.
    pub strings: &'a mut StringTable,
    /// The CEL compiler and pipes.
    pub tools: &'a Tools,
    /// The `id` of every action in the file.
    pub steps: Vec<Sym>,
    /// Every problem found.
    pub diagnostics: Diagnostics,
}

/// A node and the roots available at it.
#[derive(Clone, Copy)]
pub struct At<'n> {
    /// The node.
    pub node: &'n Node,
    /// The roots its templates may read.
    pub scope: Scope,
}

impl At<'_> {
    /// The node itself with another scope.
    pub const fn child<'c>(&self, node: &'c Node) -> At<'c> {
        At { node, scope: self.scope }
    }
}

/// Compiles every leaf of `walk` under `root`.
pub fn compile(root: &Node, walk: &Walk, cx: &mut Cx<'_>) -> IndexMap<SourceSpan, Piece> {
    let tools = cx.tools;
    let mut pieces = IndexMap::new();
    for leaf in &walk.leaves {
        let Some(node) = shape_check::at(root, &leaf.path) else { continue };
        for node in tools.lowered(root, (&leaf.path, node)) {
            if let Some(piece) = lower(cx, (root, leaf), node) {
                pieces.insert(node.span, piece);
            }
        }
    }
    pieces
}

/// The piece `node`, a part of `leaf`, compiles to.
fn lower(cx: &mut Cx<'_>, (root, leaf): (&Node, &Leaf), node: &Node) -> Option<Piece> {
    let at = At { node, scope: leaf.scope };
    if leaf.ty == LeafTy::Status && is_empty_list(node) && is_refresh_on(root, &leaf.path) {
        return Some(Piece::Matcher(Matcher::Status(Vec::new())));
    }
    let timeout = leaf.ty == LeafTy::Duration && is_timeout(root, &leaf.path);
    let piece = if timeout { unit(cx, at, &TIMEOUT) } else { piece(cx, at, leaf) }?;
    if let (Piece::Matcher(matcher), Some(key)) = (&piece, list_key(root, leaf)) {
        matchers::on_list(cx, matcher, key);
    }
    Some(piece)
}

/// The api whose `body` is the leaf at `path`, when it is one.
fn body_owner<'n>(root: &'n Node, path: &[usize]) -> Option<&'n Node> {
    let [apis, item, key] = path else { return None };
    let Value::Map(entries) = &root.value else { return None };
    entries.get(*apis).filter(|entry| entry.key == "apis")?;
    let api = shape_check::at(root, &[*apis, *item])?;
    let Value::Map(fields) = &api.value else { return None };
    fields.get(*key).filter(|entry| entry.key == "body").map(|_| api)
}

/// The key a matcher leaf sits under when it holds `[*]`, so the matcher sees a list.
fn list_key<'n>(root: &'n Node, leaf: &Leaf) -> Option<&'n str> {
    let LeafTy::Matcher(_) = leaf.ty else { return None };
    let (last, parent) = leaf.path.split_last()?;
    let Value::Map(entries) = &shape_check::at(root, parent)?.value else { return None };
    entries.get(*last).map(|entry| entry.key.as_str()).filter(|key| key.contains("[*]"))
}

fn piece(cx: &mut Cx<'_>, at: At<'_>, leaf: &Leaf) -> Option<Piece> {
    match leaf.ty {
        LeafTy::Template => template(cx, at).map(Piece::Template),
        LeafTy::Duration => unit(cx, at, &DURATION),
        LeafTy::Size => unit(cx, at, &SIZE),
        LeafTy::Status => status(cx, at).map(Piece::Matcher),
        LeafTy::Matcher(unit) => matchers::matcher(cx, at, unit).map(Piece::Matcher),
        LeafTy::Cel => cel(cx, at).map(Piece::Cel),
        LeafTy::Value => value::lower(cx, at).map(Piece::Value),
    }
}

type UnitParser = fn(&str, SourceSpan) -> Result<Piece, Box<Diagnostic>>;

/// A kind of unit a leaf is written in: what it is called, how to write one, and its parser.
struct UnitKind {
    name: &'static str,
    help: &'static str,
    parse: UnitParser,
}

const DURATION: UnitKind = UnitKind {
    name: "duration",
    help: "write it out, such as `2s`",
    parse: |text, span| vc_template::parse_duration(text, span).map(Piece::Duration),
};

/// A request's `timeout:`: the one `defaults.timeout` sets per run.
const TIMEOUT: UnitKind = UnitKind {
    name: "duration",
    help: "write it out, such as `2s`; to change the default timeout per run, use `--set defaults.timeout=10s` or `VC_DEFAULTS_TIMEOUT`",
    parse: DURATION.parse,
};

const SIZE: UnitKind = UnitKind {
    name: "size",
    help: "write it out, such as `4kb`",
    parse: |text, span| vc_template::parse_size(text, span).map(Piece::Size),
};

/// A duration or size, written out. Nothing renders a template there at run time, so one is
/// V2301 rather than a value that is silently left out; `expiresIn`, which is rendered, is a
/// template key.
fn unit(cx: &mut Cx<'_>, at: At<'_>, kind: &UnitKind) -> Option<Piece> {
    let text = at.node.as_scalar()?.text.as_str();
    if text.contains("${") {
        cx.push(templated(at.node.span, text, kind));
        return None;
    }
    cx.check((kind.parse)(text, at.node.span))
}

/// Whether `node` is `[]`.
const fn is_empty_list(node: &Node) -> bool {
    matches!(&node.value, Value::Seq(items) if items.is_empty())
}

/// Whether the leaf at `path` is an auth's `refreshOn:`, where `[]` turns the retry off.
fn is_refresh_on(root: &Node, path: &[usize]) -> bool {
    path.split_last().is_some_and(|(&last, parent)| key(root, parent, last) == Some("refreshOn"))
}

/// Whether the leaf at `path` is a request's `timeout:`, which `defaults.timeout` stands in for:
/// `defaults.timeout` itself, an api's and a `call` action's. A test's `timeout` limits the whole
/// test, a `poll`'s the polling, and a `test:`, `script:` or `command:` action's its own run,
/// so those get the plain help.
fn is_timeout(root: &Node, path: &[usize]) -> bool {
    let Some((&last, parent)) = path.split_last() else { return false };
    if key(root, parent, last) != Some("timeout") {
        return false;
    }
    match holder_key(root, parent) {
        Some("defaults" | "apis") => true,
        Some("tests") | None => false,
        Some(_) => shape_check::at(root, parent).is_some_and(|holder| holder.get("call").is_some()),
    }
}

/// The key the node at `path` is under: its own, or for a list item, its list's.
fn holder_key<'n>(root: &'n Node, path: &[usize]) -> Option<&'n str> {
    let (&at, above) = path.split_last()?;
    key(root, above, at).or_else(|| holder_key(root, above))
}

/// The key of entry `index` of the map at `path`.
fn key<'n>(root: &'n Node, path: &[usize], index: usize) -> Option<&'n str> {
    let Value::Map(entries) = &shape_check::at(root, path)?.value else { return None };
    entries.get(index).map(|entry| entry.key.as_str())
}

fn templated(span: SourceSpan, text: &str, kind: &UnitKind) -> Diagnostic {
    let message = format!("a {} cannot be a template: `{text}`", kind.name);
    Diagnostic::new(Code::V2301, span, message).help(kind.help)
}

/// A code, a class, a list of them, or a matcher; a template gives one of the first three at
/// run time, read as a written one is.
fn status(cx: &mut Cx<'_>, at: At<'_>) -> Option<Matcher> {
    let items: Vec<&Node> = match &at.node.value {
        Value::Map(_) => return matchers::status(cx, at),
        Value::Seq(items) if items.is_empty() => {
            return matchers::empty_status(cx, at, "a status list needs at least one code or class");
        }
        Value::Seq(items) => items.iter().collect(),
        Value::Scalar(scalar) if scalar.text.contains("${") => return value::lower(cx, at).map(Matcher::StatusOf),
        Value::Scalar(_) => vec![at.node],
    };
    let patterns: Vec<_> = items.into_iter().map(|item| status_pattern(cx, item)).collect();
    patterns.into_iter().collect::<Option<Vec<_>>>().map(Matcher::Status)
}

fn status_pattern(cx: &mut Cx<'_>, node: &Node) -> Option<vc_model::StatusPattern> {
    let Some(scalar) = node.as_scalar() else {
        let message = format!("expected a status code or class, found {}", node.kind_name());
        let diagnostic = Diagnostic::new(Code::V2302, node.span, message);
        let matcher =
            matches!(&node.value, Value::Map(entries) if entries.iter().any(|entry| entry.key.starts_with('$')));
        cx.push(if matcher { diagnostic.help("a matcher is written alone, not in a list") } else { diagnostic });
        return None;
    };
    cx.check(vc_template::parse_status(&scalar.text, node.span))
}

/// A template, with its roots and pipe chains checked.
pub fn template(cx: &mut Cx<'_>, at: At<'_>) -> Option<Template> {
    let source = cx.source(at.node)?;
    let text = at.node.as_scalar()?.text.as_str();
    let parsed = vc_template::parse(text, source, cx.strings);
    let template = cx.check_template(parsed, at.node.span)?;
    let roots = roots(at.scope);
    let mut kept = true;
    for reference in template.parts.iter().filter_map(reference) {
        kept &= cx.check_reference(reference, &roots);
    }
    kept.then_some(template)
}

const fn reference(part: &Part) -> Option<&Reference> {
    match part {
        Part::Ref(reference) => Some(reference),
        Part::Literal(_) => None,
    }
}

/// A CEL expression, checked against the roots of the spot and the file's action ids.
pub fn cel(cx: &mut Cx<'_>, at: At<'_>) -> Option<CelProgram> {
    let style = cx.source(at.node)?.style;
    let text = at.node.as_scalar()?.text.clone();
    let source = CelSource { text, span: at.node.span, style };
    let roots = cx.steps.iter().fold(roots(at.scope), |roots, step| roots.with_step(*step));
    let checked = cx.tools.cel.check(&source, &roots, cx.strings);
    cx.check_template(checked, at.node.span)
}

/// Adds a scope's roots.
type AddRoots = fn(Roots) -> Roots;

/// The roots a scope adds (D125).
const SCOPE_ROOTS: &[(Scope, AddRoots)] = &[
    (Scope::CALL, Roots::with_call),
    (Scope::EXAMPLES, Roots::with_examples),
    (Scope::LOOP, Roots::in_loop),
    (Scope::FOR_EACH, Roots::in_for_each),
    (Scope::FIELD, Roots::in_redact_rule),
    (Scope::PROMPT, Roots::with_prompt),
];

/// The roots a setting rendered once when the run starts reads (D350).
pub const RUN_START_ROOTS: &[Namespace] = &[Namespace::Var, Namespace::Secret, Namespace::Env];

/// Why a run-start setting reads only [`RUN_START_ROOTS`].
const RUN_START_HELP: &str = "`http.tls` is read once when the run starts, so it reads only `var`, `secret` and `env`";

/// The roots a spot's templates read; a row source reads only [`ROW_ROOTS`], since the engine
/// renders it before the run starts, when nothing else has a value, and `http.tls` only
/// [`RUN_START_ROOTS`]. A `command:` step's results read `command` for `response` (D1149).
fn roots(scope: Scope) -> Roots {
    let command = scope.has(Scope::CALL.with(Scope::COMMAND));
    let start = if command { Roots::new().with_command() } else { Roots::new() };
    let scope = if command { scope.without(Scope::CALL) } else { scope };
    let roots = SCOPE_ROOTS.iter().filter(|(added, _)| scope.has(*added)).fold(start, |roots, (_, add)| add(roots));
    if scope.has(Scope::ROWS) {
        return roots.only(ROW_ROOTS, ROW_HELP);
    }
    if scope.has(Scope::RUN_START) { roots.only(RUN_START_ROOTS, RUN_START_HELP) } else { roots }
}

impl Cx<'_> {
    /// Records a problem.
    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// The value, or `None` after recording why there is none.
    pub fn check<T>(&mut self, result: Result<T, Box<Diagnostic>>) -> Option<T> {
        result.map_err(|diagnostic| self.push(*diagnostic)).ok()
    }

    fn check_template<T>(&mut self, result: Result<T, TemplateError>, span: SourceSpan) -> Option<T> {
        result
            .map_err(|error| match error {
                TemplateError::Syntax(diagnostic) => self.push(*diagnostic),
                other => self.push(Diagnostic::new(Code::V2305, span, other.to_string())),
            })
            .ok()
    }

    /// Checks one reference; `false` when it is a bare reply part such as `${body.id}`, whose
    /// template is then dropped so the linker does not report it again as an unknown step.
    fn check_reference(&mut self, reference: &Reference, roots: &Roots) -> bool {
        reference.pipes.iter().filter_map(PipeRegistry::old_spelling).for_each(|found| self.push(found));
        let chain = self.tools.pipes.check_chain(&reference.pipes, ValueType::Any);
        self.check(chain);
        if let Namespace::Step(id) = reference.ns {
            if self.steps.contains(&id) {
                self.part(reference);
                return true;
            }
            let close = roots.close_root(reference, self.strings);
            return close.map(|found| self.push(found)).is_none();
        }
        if let Err(diagnostic) = roots.check(reference, self.strings) {
            self.push(*diagnostic);
        }
        true
    }

    /// V2105 for a step read whose first key is not a part of a response.
    fn part(&mut self, reference: &Reference) {
        if let Some(found) = Roots::unknown_part(reference, self.strings) {
            self.push(found);
        }
    }

    /// How the scalar at `node` is written, for exact spans.
    pub fn source(&self, node: &Node) -> Option<ScalarSource> {
        let scalar = node.as_scalar()?;
        let written = self.text.get(node.span.byte_range()).unwrap_or_default();
        Some(ScalarSource { span: node.span, style: style(scalar.style, written) })
    }
}

/// The model's style for a parser style; `written` is the scalar's source, quotes included.
fn style(style: vc_parser::ScalarStyle, written: &str) -> ScalarStyle {
    match style {
        vc_parser::ScalarStyle::Plain => ScalarStyle::Plain,
        vc_parser::ScalarStyle::SingleQuoted => ScalarStyle::SingleQuoted { escaped: inner(written).contains("''") },
        vc_parser::ScalarStyle::DoubleQuoted => ScalarStyle::DoubleQuoted { escaped: written.contains('\\') },
        vc_parser::ScalarStyle::Literal | vc_parser::ScalarStyle::Folded => ScalarStyle::Block,
    }
}

/// The text between a quoted scalar's quotes.
fn inner(written: &str) -> &str {
    written.get(1..written.len().saturating_sub(1)).unwrap_or_default()
}

#[cfg(test)]
mod tests;
