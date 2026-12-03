//! The parts of a response a template or CEL expression can read: `response.<part>` and
//! `step.<id>.<part>` (D943).

use vc_diagnostics::{Diagnostic, Fix, TextEdit};
use vc_model::{Namespace, Pos, Reference, Segment, SourceSpan, StringTable};

use crate::{codes, select};

/// What a response exposes, whatever the api type: `statusMessage` and `trailers` come from
/// gRPC, `messages` and `exchange` from streams.
pub const RESPONSE_PARTS: &[&str] =
    &["status", "statusMessage", "headers", "trailers", "body", "timing", "messages", "exchange"];

/// The part of a response that a step already is.
const RESPONSE: &str = "response";

/// How long `step.` is.
const STEP_PREFIX: usize = 5;

/// V2105 when the first key after `response` or `step.<id>` is not a part of a response.
///
/// The fix is certain only when the reference is written in its plain form, so the key's bytes
/// are known.
pub fn unknown(reference: &Reference, strings: &StringTable) -> Option<Diagnostic> {
    let Some(Segment::Key(part)) = reference.path.segments.first() else { return None };
    let (head, step) = match reference.ns {
        Namespace::Response => (RESPONSE.len(), None),
        Namespace::Step(id) => {
            let name = strings.resolve(id)?;
            (if reference.bare { name.len() } else { STEP_PREFIX + name.len() }, Some(name))
        }
        _ => return None,
    };
    if RESPONSE_PARTS.contains(&part.as_str()) {
        return None;
    }
    let at = Written { reference, head, part };
    Some(match step {
        Some(name) if part == RESPONSE => already(&at, name),
        _ => not_a_part(&at, step),
    })
}

/// A reference's first key, and where it is written when that is known.
struct Written<'r> {
    reference: &'r Reference,
    head: usize,
    part: &'r str,
}

impl Written<'_> {
    /// Where `.key` starts, when the reference is written as `${head.key…}` or, in CEL,
    /// `head.key…`, with nothing else in it.
    fn dot(&self) -> Option<Pos> {
        let span = self.reference.span;
        let path = select::path_text(&self.reference.path.segments).len();
        let wanted = span.end.offset.checked_sub(span.start.offset)?;
        [(0, 0), (2, 1)]
            .into_iter()
            .find(|(lead, trail)| wanted == lead + self.head + path + trail && self.reference.pipes.is_empty())
            .map(|(lead, _)| {
                let by = lead + self.head;
                Pos::new(
                    span.start.line,
                    span.start.column + u32::try_from(by).unwrap_or_default(),
                    span.start.offset + by,
                )
            })
    }

    /// The span of the key after the dot.
    fn key(&self) -> Option<SourceSpan> {
        let dot = self.dot()?;
        let start = Pos::new(dot.line, dot.column + 1, dot.offset + 1);
        let len = self.part.len();
        let end = Pos::new(dot.line, start.column + u32::try_from(len).unwrap_or_default(), start.offset + len);
        Some(SourceSpan::new(self.reference.span.file, start, end))
    }
}

/// `step.<id>.response…`: a step is the response already.
fn already(at: &Written<'_>, name: &str) -> Diagnostic {
    let message = format!("`step.{name}` is the response itself: it has no `response` part");
    let diagnostic = Diagnostic::new(codes::ROOT_UNAVAILABLE, at.reference.span, message).label("not a part");
    let diagnostic = diagnostic.help(format!("read its parts directly, such as `step.{name}.body`"));
    let Some(dot) = at.dot() else { return diagnostic };
    let range = dot.offset..dot.offset + 1 + RESPONSE.len();
    let edit = TextEdit { file: at.reference.span.file, range, new_text: String::new() };
    diagnostic.fix(Fix::certain("Drop `.response`", vec![edit]))
}

fn not_a_part(at: &Written<'_>, step: Option<&str>) -> Diagnostic {
    let part = at.part;
    let shown = match step {
        None => format!("response.{part}"),
        Some(name) if at.reference.bare => format!("{name}.{part}"),
        Some(name) => format!("step.{name}.{part}"),
    };
    let span = at.key().unwrap_or(at.reference.span);
    let diagnostic = Diagnostic::new(codes::ROOT_UNAVAILABLE, span, format!("`{shown}` is not a part of a response"));
    let diagnostic = diagnostic.label("unknown part");
    let diagnostic = diagnostic.help(format!("a response has {}", RESPONSE_PARTS.join(", ")));
    let limit = (part.chars().count() / 3).max(1);
    let close: Vec<&str> = RESPONSE_PARTS
        .iter()
        .copied()
        .filter(|known| strsim::damerau_levenshtein(&part.to_lowercase(), &known.to_lowercase()) <= limit)
        .collect();
    let [one] = close.as_slice() else { return diagnostic };
    let diagnostic = diagnostic.help(format!("did you mean `{one}`?"));
    let Some(key) = at.key() else { return diagnostic };
    let (title, edit) = (format!("Replace with {one}"), vec![TextEdit::replace(key, *one)]);
    diagnostic.fix(if one.eq_ignore_ascii_case(part) { Fix::certain(title, edit) } else { Fix::suggested(title, edit) })
}
