use std::ops::Range;

use vc_diagnostics::Diagnostic;
use vc_model::{Namespace, Part, Path, PipeCall, Reference, ScalarSource, Segment, SourceSpan, StringTable, Template};

use crate::grammar::{self, RawPart, RawPipe, RawRef};
use crate::span_map::SpanMap;
use crate::{TemplateError, codes, literals};

/// The root that names a step: `${step.<id>.body}` (D847).
pub const STEP_ROOT: &str = "step";

/// The part of a response that holds its headers.
const HEADERS: &str = "headers";

/// The fixed roots by name (D125); any other root is a step id written without `step.`, which
/// reads as that step but is V1019.
const ROOTS: &[(&str, Namespace)] = &[
    ("var", Namespace::Var),
    ("env", Namespace::Env),
    ("secret", Namespace::Secret),
    ("response", Namespace::Response),
    ("request", Namespace::Request),
    ("example", Namespace::Example),
    ("item", Namespace::Item),
    ("field", Namespace::Field),
    ("iteration", Namespace::Iteration),
    ("fake", Namespace::Fake),
    ("generator", Namespace::Generator),
    ("dataset", Namespace::Dataset),
    ("run", Namespace::Run),
    ("command", Namespace::Command),
    ("prompt", Namespace::Prompt),
    ("tool", Namespace::Tool),
];

/// The roots' names, in order: the fixed ones, then `step`.
pub fn root_names() -> impl Iterator<Item = &'static str> {
    ROOTS.iter().map(|(name, _)| *name).chain(std::iter::once(STEP_ROOT))
}

/// The name a root is written with, or `None` for a step id.
#[must_use]
pub fn root_name(ns: Namespace) -> Option<&'static str> {
    ROOTS.iter().find(|(_, root)| *root == ns).map(|(name, _)| *name)
}

/// Whether `text` is literal text, as the template grammar reads it: no `${…}` in it, where a
/// `$${` is a literal `${`. Text that is not a template, which V2305 reports, is not literal.
#[must_use]
pub fn is_literal(text: &str) -> bool {
    grammar::template(text).is_ok_and(|parts| parts.iter().all(|part| matches!(part, RawPart::Text(_))))
}

/// Parses the text of a YAML scalar into a [`Template`].
///
/// `source` is where and how the scalar is written; spans of references, pipes and errors are
/// mapped into it (exactly for one-line plain scalars and unescaped quoted ones, otherwise the
/// whole scalar). Roots that are not fixed names are action or step ids, interned into
/// `strings`; a bare `status`, `headers` or `body` is one too, and [`crate::Roots`] reports it
/// (D150).
///
/// # Errors
///
/// [`TemplateError::Syntax`] (V2305) with the span of the character where parsing stopped, or
/// of a `null` or double-quoted argument (D151);
/// [`TemplateError::Internal`] when `strings` is full.
pub fn parse(text: &str, source: ScalarSource, strings: &mut StringTable) -> Result<Template, TemplateError> {
    let map = SpanMap::new(text, source);
    let raw = grammar::template(text).map_err(|error| {
        let message = format!("invalid template: {}", grammar::describe(error.inner()));
        let diagnostic = Diagnostic::new(codes::TEMPLATE_SYNTAX, map.char_span(error.offset()), message);
        let diagnostic = diagnostic.help("write `${root.path | pipe}`; write `$${` for a literal `${`");
        let diagnostic = dashed_header(text, error.offset()).into_iter().fold(diagnostic, Diagnostic::help);
        TemplateError::Syntax(Box::new(diagnostic))
    })?;
    let mut parts: Vec<Part> = Vec::with_capacity(raw.len());
    for part in raw {
        match (part, parts.last_mut()) {
            (RawPart::Text(text), Some(Part::Literal(last))) => last.push_str(&text),
            (RawPart::Text(text), _) => parts.push(Part::Literal(text)),
            (RawPart::Ref(raw), _) => parts.push(Part::Ref(reference(raw, &map, strings)?)),
        }
    }
    Ok(Template { parts })
}

/// The help for a `-` after `headers.<word>`, such as `${response.headers.Content-Length}`: a
/// name with a dash is written in brackets.
fn dashed_header(text: &str, offset: usize) -> Option<String> {
    if !text.get(offset..)?.starts_with('-') {
        return None;
    }
    let open = text.get(..offset)?.rfind("${")?;
    let written = text.get(open + 2..)?;
    let (root, after) = written.split_once(".headers.")?;
    let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    let plain = !name.is_empty() && !root.contains(['}', ' ']);
    plain.then(|| format!("a header name with a dash is written `{root}.headers[\"{}\"]`", name.to_lowercase()))
}

fn reference(raw: RawRef, map: &SpanMap<'_>, strings: &mut StringTable) -> Result<Reference, TemplateError> {
    let span = map.span(raw.range);
    if raw.args.is_some() && raw.root != "fake" {
        let message = format!("`{}` takes no arguments; only `fake` generators do", raw.root);
        let diagnostic = Diagnostic::new(codes::TEMPLATE_SYNTAX, span, message).help("remove the `(…)`");
        return Err(TemplateError::Syntax(Box::new(diagnostic)));
    }
    let named = Named { root: &raw.root, range: raw.root_range, path: raw.path };
    let Resolved { ns, mut path, root_span, bare } = resolve(named, (map, span), strings)?;
    lowercase_header(ns, &mut path);
    let pipes = raw.pipes.into_iter().map(|pipe| pipe_call(pipe, map)).collect::<Result<_, _>>()?;
    let args = literals::values(raw.args.unwrap_or_default(), map)?;
    Ok(Reference { ns, path: Path { segments: path }, args, pipes, span, root_span, bare })
}

/// The key after `headers` of a `response`, `request` or step, lower case: header names are
/// stored that way and match in any case (D944).
fn lowercase_header(ns: Namespace, path: &mut [Segment]) {
    if !matches!(ns, Namespace::Response | Namespace::Request | Namespace::Step(_)) {
        return;
    }
    if let [Segment::Key(part), Segment::Key(name), ..] = path
        && part == HEADERS
    {
        *name = name.to_lowercase();
    }
}

/// A reference's root as written, and the path after it.
struct Named<'r> {
    root: &'r str,
    range: Range<usize>,
    path: Vec<Segment>,
}

/// A reference's namespace, with the path after it and where its root is written.
struct Resolved {
    ns: Namespace,
    path: Vec<Segment>,
    root_span: SourceSpan,
    bare: bool,
}

/// Reads `step.<id>` as the step `id`, and any other root as a fixed root or a bare step id.
fn resolve(
    named: Named<'_>,
    (map, span): (&SpanMap<'_>, SourceSpan),
    strings: &mut StringTable,
) -> Result<Resolved, TemplateError> {
    let Named { root, range, path } = named;
    if root != STEP_ROOT {
        let ns = namespace(root, strings)?;
        return Ok(Resolved { ns, path, root_span: map.span(range), bare: matches!(ns, Namespace::Step(_)) });
    }
    let mut path = path.into_iter();
    let Some(Segment::Key(id)) = path.next() else {
        let message = "`step` needs a step ID after it, such as `${step.login.body}`";
        return Err(TemplateError::Syntax(Box::new(Diagnostic::new(codes::TEMPLATE_SYNTAX, span, message))));
    };
    let ns = Namespace::Step(strings.intern(&id)?);
    let root_span = id_range(map.text(), &range, &id).map_or(span, |range| map.span(range));
    Ok(Resolved { ns, path: path.collect(), root_span, bare: false })
}

/// The bytes of `id` in `step.<id>`, when it is written as a plain `.id`.
fn id_range(text: &str, root: &Range<usize>, id: &str) -> Option<Range<usize>> {
    let start = root.end + 1;
    let end = start + id.len();
    (text.get(root.end..start) == Some(".") && text.get(start..end) == Some(id)).then_some(start..end)
}

pub fn namespace(root: &str, strings: &mut StringTable) -> Result<Namespace, TemplateError> {
    if let Some((_, ns)) = ROOTS.iter().find(|(name, _)| *name == root) {
        return Ok(*ns);
    }
    Ok(Namespace::Step(strings.intern(root)?))
}

fn pipe_call(raw: RawPipe, map: &SpanMap<'_>) -> Result<PipeCall, TemplateError> {
    let args = literals::values(raw.args, map)?;
    Ok(PipeCall { name: raw.name, args, name_span: map.span(raw.name_range), span: map.span(raw.range) })
}
