use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use cel::common::ast::{IdedExpr, SourceInfo};
use cel::{Env, ParseError, ParseErrors};
use vc_diagnostics::Diagnostic;
use vc_model::{CelProgram, CelSource, Namespace, Path, Reference, ScalarSource, Segment, StringTable};

use crate::cel_eval::{self, Binding, CelExpr};
use crate::cel_lex::{self, VAR_ALIAS};
use crate::cel_refs::{self, Problem, Root};
use crate::cel_time;
use crate::expr::Expr;
use crate::parse;
use crate::span_map::SpanMap;
use crate::{Roots, TemplateError, codes};

/// Roots of `${…}` templates that CEL cannot read: a secret must not reach an expression a
/// report may show, and a fake is drawn once per use, so it is not repeatable in a check (D125, D873).
const TEMPLATE_ONLY: &[&str] = &["secret", "fake", "generator"];

/// Checks CEL expressions at compile time and prepares them for evaluation.
///
/// ```
/// use serde_json::json;
/// use vc_model::{CelSource, Namespace, Pos, ScalarStyle, SourceFileId, SourceSpan, StringTable};
/// use vc_template::{Activation, CelCompiler, Roots};
///
/// let text = "response.body.items.map(i, i.price).sum()";
/// let span = SourceSpan::new(SourceFileId::new(0), Pos::new(1, 7, 6), Pos::new(1, 48, 47));
/// let source = CelSource { text: text.into(), span, style: ScalarStyle::Plain };
/// let compiler = CelCompiler::new();
/// let program = compiler.check(&source, &Roots::new().with_call(), &mut StringTable::new())?;
/// let expr = compiler.prepare(&program)?;
/// let response = json!({"body": {"items": [{"price": 2}, {"price": 3}]}});
/// assert_eq!(expr.eval(&Activation::new().with(Namespace::Response, response)), Ok(json!(5)));
/// # Ok::<(), vc_template::TemplateError>(())
/// ```
pub struct CelCompiler {
    env: Arc<Env>,
}

impl CelCompiler {
    /// A compiler with CEL's standard library, plus `sum()`, `timestamp()` and `duration()`.
    #[must_use]
    pub fn new() -> Self {
        let mut env = Env::stdlib();
        // Built without the `chrono` feature, the standard library declares no time functions.
        drop(cel_time::register(&mut env));
        Self { env: Arc::new(env) }
    }

    /// Checks that `source` parses and that every root it reads is available where it is written.
    /// Pure: used by the compiler for `$cel` values and CEL checks.
    ///
    /// # Errors
    ///
    /// [`TemplateError::Syntax`] with V2305 when the expression does not parse or gives
    /// `timestamp()` or `duration()` a literal that is not a timestamp or a duration; V2306 for a literal regex
    /// given to `matches()` that does not compile; V2105 or V2102 for a root not available
    /// here, as for templates, and V2105 for `secret` and `fake`, which CEL
    /// cannot read. [`TemplateError::Internal`] when `strings` is full.
    pub fn check(
        &self,
        source: &CelSource,
        roots: &Roots,
        strings: &mut StringTable,
    ) -> Result<CelProgram, TemplateError> {
        self.check_seen(source, roots, (strings, &mut CelMemo::default()))
    }

    /// [`CelCompiler::check`], parsing each expression text once per `memo`: a compile keeps one
    /// memo for all its files, as the same expression is often written in many of them. Only an
    /// expression that parses is kept, so its problems are found again, at each place it is written.
    ///
    /// # Errors
    ///
    /// As [`CelCompiler::check`].
    pub fn check_seen(
        &self,
        source: &CelSource,
        roots: &Roots,
        (strings, memo): (&mut StringTable, &mut CelMemo),
    ) -> Result<CelProgram, TemplateError> {
        let map = SpanMap::new(&source.text, ScalarSource { span: source.span, style: source.style });
        let found = if let Some(found) = memo.parsed.get(&source.text) {
            found.clone()
        } else {
            let (expr, info, text) = self.parse(source, &map)?;
            let found = cel_refs::roots(&expr, &info, &text).map_err(|problem| reject(problem, &map))?;
            drop(memo.parsed.insert(source.text.clone(), found.clone()));
            found
        };
        let mut refs = Vec::with_capacity(found.len());
        let mut first: Option<Box<Diagnostic>> = None;
        for root in found {
            let reference = match reference(root, &map, strings) {
                Ok(reference) => reference,
                Err(error) => return Err(first.map_or(error, TemplateError::Syntax)),
            };
            match (roots.check(&reference, strings), first.as_mut()) {
                (Ok(()), _) => {}
                (Err(error), None) => first = Some(error),
                (Err(error), Some(first)) => join_fixes(first, *error),
            }
            refs.push(reference);
        }
        first.map_or_else(|| Ok(CelProgram { source: source.clone(), refs }), |first| Err(TemplateError::Syntax(first)))
    }

    /// Prepares a checked program for evaluation; the executor does this once per run.
    ///
    /// # Errors
    ///
    /// As [`CelCompiler::check`] for a program it did not produce.
    pub fn prepare(&self, program: &CelProgram) -> Result<Arc<dyn Expr>, TemplateError> {
        let source = &program.source;
        let map = SpanMap::new(&source.text, ScalarSource { span: source.span, style: source.style });
        let (expr, info, text) = self.parse(source, &map)?;
        let found = cel_refs::roots(&expr, &info, &text).map_err(|problem| reject(problem, &map))?;
        let mut bindings: Vec<_> = Vec::with_capacity(found.len());
        for (root, reference) in found.into_iter().zip(&program.refs) {
            let binding = binding(root, reference.ns);
            if !bindings.contains(&binding) {
                bindings.push(binding);
            }
        }
        let mut expr = expr;
        cel_eval::instrument(&mut expr);
        Ok(Arc::new(CelExpr { env: Arc::clone(&self.env), expr, bindings, text: source.text.clone() }))
    }

    fn parse(&self, source: &CelSource, map: &SpanMap<'_>) -> Result<(IdedExpr, SourceInfo, String), TemplateError> {
        let text = cel_lex::hide_var(&source.text).map_err(|range| {
            let message = format!("`{VAR_ALIAS}` is reserved in CEL expressions");
            syntax(Diagnostic::new(codes::TEMPLATE_SYNTAX, map.span(range), message).help("rename it"))
        })?;
        let (expr, info) =
            self.env.parser().parse_with_source_info(&text).map_err(|errors| parse_error(&errors, &text, map))?;
        Ok((expr, info, text))
    }
}

impl Default for CelCompiler {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for CelCompiler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CelCompiler").finish_non_exhaustive()
    }
}

/// The roots of each CEL expression a compile has parsed, by its text (#160).
#[derive(Debug, Default)]
pub struct CelMemo {
    parsed: HashMap<String, Vec<Root>>,
}

/// Adds the edits of `other`'s certain fix to `first`'s, so one `--fix` mends every root of an
/// expression that is written the old way, not only the first.
fn join_fixes(first: &mut Diagnostic, other: Diagnostic) {
    let Some(own) = first.fixes.iter_mut().find(|fix| fix.certain) else { return };
    let more = other.fixes.into_iter().filter(|fix| fix.certain).flat_map(|fix| fix.edits);
    own.edits.extend(more);
}

fn reference(root: Root, map: &SpanMap<'_>, strings: &mut StringTable) -> Result<Reference, TemplateError> {
    let span = map.span(root.range);
    if TEMPLATE_ONLY.contains(&root.name.as_str()) {
        let message = format!("`{}` is not available in CEL", root.name);
        let help = "CEL reads response, request, var, env, run, dataset, item, iteration, example and `step.<id>`; \
                    set a var from a `${…}` template and read it as `var.<name>`";
        return Err(syntax(Diagnostic::new(codes::ROOT_UNAVAILABLE, span, message).help(help)));
    }
    let root_span = map.span(root.ident);
    let (ns, path, bare) = if root.name == parse::STEP_ROOT {
        let mut path = root.path.into_iter();
        let Some(Segment::Key(id)) = path.next() else {
            let message = "`step` needs a step ID after it, such as `step.login.body`";
            return Err(syntax(Diagnostic::new(codes::ROOT_UNAVAILABLE, span, message)));
        };
        (Namespace::Step(strings.intern(&id)?), path.collect(), false)
    } else {
        let ns = parse::namespace(&root.name, strings)?;
        (ns, root.path, matches!(ns, Namespace::Step(_)))
    };
    Ok(Reference { ns, path: Path { segments: path }, args: Vec::new(), pipes: Vec::new(), span, root_span, bare })
}

/// What `root`, which the reference of namespace `ns` was made from, is bound to.
fn binding(root: Root, ns: Namespace) -> Binding {
    let step = match (root.name.as_str(), root.path.first()) {
        (parse::STEP_ROOT, Some(Segment::Key(id))) => Some(id.clone()),
        _ => None,
    };
    let name = if root.name == "var" { VAR_ALIAS.to_owned() } else { root.name };
    Binding { name, root: ns, step }
}

fn reject(problem: Problem, map: &SpanMap<'_>) -> TemplateError {
    match problem {
        Problem::BadTime(reason, range) => {
            let help = "write a timestamp as RFC 3339 (`2024-05-01T12:30:00Z`) and a duration as `1h30m` or `1.5s`";
            syntax(Diagnostic::new(codes::TEMPLATE_SYNTAX, map.span(range), reason).help(help))
        }
        Problem::BadRegex(reason, range) => {
            let message = format!("invalid regex in `matches()`: {reason}");
            let help = "fix the pattern; `matches()` uses the same regex syntax as the `regex` matcher";
            syntax(Diagnostic::new(codes::MATCHER_ARG, map.span(range), message).help(help))
        }
    }
}

fn parse_error(errors: &ParseErrors, text: &str, map: &SpanMap<'_>) -> TemplateError {
    let first =
        errors.errors.iter().find(|error| !error.msg.starts_with("Incomplete")).or_else(|| errors.errors.first());
    let (message, offset) = first.map_or_else(
        || (String::from("not an expression"), text.len()),
        |error| (describe(error), offset(text, error)),
    );
    let diagnostic = Diagnostic::new(codes::TEMPLATE_SYNTAX, map.char_span(offset), format!("invalid CEL: {message}"));
    syntax(diagnostic.help("for example `response.body.items.size() > 0`"))
}

fn describe(error: &ParseError) -> String {
    let message = error.msg.trim_start_matches("Syntax error: ");
    message
        .strip_prefix("reserved identifier: ")
        .map_or_else(|| message.to_owned(), |word| format!("`{word}` is a reserved word"))
}

/// The byte offset of a parse error's position: a 1-based line and a 1-based character column.
fn offset(text: &str, error: &ParseError) -> usize {
    let (line, column) = error.pos;
    let skip = usize::try_from(line.saturating_sub(1)).unwrap_or_default();
    let start: usize = text.split_inclusive('\n').take(skip).map(str::len).sum();
    let column = usize::try_from(column.saturating_sub(1)).unwrap_or_default();
    let rest = text.get(start..).unwrap_or_default();
    rest.char_indices().nth(column).map_or(text.len(), |(at, _)| start + at)
}

fn syntax(diagnostic: Diagnostic) -> TemplateError {
    TemplateError::Syntax(Box::new(diagnostic))
}
