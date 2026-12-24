//! The parts of a root a template or CEL expression can read: `response.<part>` and
//! `step.<id>.<part>` (D943), the parts of `request`, `run` and `iteration` (D958), and of
//! `command` (D1149), `prompt` (D1234) and `tool` (D1358).

use vc_diagnostics::{Diagnostic, Fix, TextEdit};
use vc_model::{Namespace, Pos, Reference, Segment, SourceSpan, StringTable};

use crate::{codes, select};

/// What a response exposes, whatever the api type: `statusMessage` and `trailers` come from
/// gRPC, `messages` and `exchange` from streams, `ai` from an `ai` api (D1173).
pub const RESPONSE_PARTS: &[&str] =
    &["status", "statusMessage", "headers", "trailers", "body", "timing", "messages", "exchange", "ai", "rate"];

/// What a request exposes: the request as sent. Below `headers` and `body` is free.
pub const REQUEST_PARTS: &[&str] = &["method", "url", "headers", "body"];

/// What `run` exposes.
pub const RUN_PARTS: &[&str] = &["id", "profiles", "startedAt"];

/// What `iteration` exposes.
pub const ITERATION_PARTS: &[&str] = &["index", "count"];

/// What a `command:` step's result exposes (D1149).
pub const COMMAND_PARTS: &[&str] = &["exitCode", "stdout", "stderr"];

/// What the `prompt` root holds: a judge's `system`, `user` and `messages`, an embedding's
/// `texts` (D1234), and a simulated user's `turns` (D1371).
pub const PROMPT_PARTS: &[&str] = &["system", "user", "messages", "texts", "turns"];

/// What the `tool` root holds: the call a `tools` entry answers (D1358).
pub const TOOL_PARTS: &[&str] = &["name", "id", "args", "turn", "index", "calls"];

/// A root with a fixed list of parts.
struct Parts {
    ns: Namespace,
    /// The root as written.
    name: &'static str,
    /// How to say what it is.
    phrase: &'static str,
    list: &'static [&'static str],
}

/// The roots with a fixed list of parts. A step is a response, so it reads the first row's.
const ROOT_PARTS: [Parts; 7] = [
    Parts { ns: Namespace::Response, name: "response", phrase: "a response", list: RESPONSE_PARTS },
    Parts { ns: Namespace::Request, name: "request", phrase: "a request", list: REQUEST_PARTS },
    Parts { ns: Namespace::Run, name: "run", phrase: "the run", list: RUN_PARTS },
    Parts { ns: Namespace::Iteration, name: "iteration", phrase: "an iteration", list: ITERATION_PARTS },
    Parts { ns: Namespace::Command, name: "command", phrase: "a command's result", list: COMMAND_PARTS },
    Parts {
        ns: Namespace::Prompt,
        name: "prompt",
        phrase: "a model score's or simulated user's prompt",
        list: PROMPT_PARTS,
    },
    Parts { ns: Namespace::Tool, name: "tool", phrase: "a tool call", list: TOOL_PARTS },
];

/// The part of a response that a step already is.
const RESPONSE: &str = "response";

/// How long `step.` is.
const STEP_PREFIX: usize = 5;

/// V2105 when the first key after `response`, `request`, `run`, `iteration`, `command`, `prompt`,
/// `tool` or `step.<id>` is not one of its parts.
///
/// The fix is certain only when the reference is written in its plain form, so the key's bytes
/// are known.
pub fn unknown(reference: &Reference, strings: &StringTable) -> Option<Diagnostic> {
    let Some(Segment::Key(part)) = reference.path.segments.first() else { return None };
    let (head, step) = match reference.ns {
        Namespace::Step(id) => {
            let name = strings.resolve(id)?;
            (if reference.bare { name.len() } else { STEP_PREFIX + name.len() }, Some(name))
        }
        ns => (ROOT_PARTS.iter().find(|root| root.ns == ns)?.name.len(), None),
    };
    let root = ROOT_PARTS.iter().find(|root| root.ns == reference.ns).unwrap_or(&ROOT_PARTS[0]);
    if root.list.contains(&part.as_str()) {
        return None;
    }
    let at = Written { reference, head, part, root };
    Some(match step {
        Some(name) if part == RESPONSE => already(&at, name),
        _ => not_a_part(&at, step),
    })
}

/// A reference's first key, where it is written when that is known, and the parts it may be.
struct Written<'r> {
    reference: &'r Reference,
    head: usize,
    part: &'r str,
    root: &'r Parts,
}

impl Written<'_> {
    /// Where `.key` starts, when the reference is written as `${head.key…}` or, in CEL,
    /// `head.key…`, with nothing else in it, or as `${head.key… | pipe}`.
    fn dot(&self) -> Option<Pos> {
        let path = select::path_text(&self.reference.path.segments).len();
        self.reference.pipes.first().map_or_else(|| self.plain_dot(path), |pipe| self.piped_dot(pipe.span, path))
    }

    /// The dot after the root when the root is written exactly and the path, written plainly,
    /// leaves one to three bytes (`|` and its spaces) before the first pipe at `pipe`.
    fn piped_dot(&self, pipe: SourceSpan, path: usize) -> Option<Pos> {
        let root = self.reference.root_span;
        let prefixed = matches!(self.reference.ns, Namespace::Step(_)) && !self.reference.bare;
        let written = if prefixed { self.head.checked_sub(STEP_PREFIX)? } else { self.head };
        let gap = pipe.start.offset.checked_sub(root.end.offset + path)?;
        (root.end.offset.checked_sub(root.start.offset)? == written && (1..=3).contains(&gap)).then_some(root.end)
    }

    fn plain_dot(&self, path: usize) -> Option<Pos> {
        let span = self.reference.span;
        let wanted = span.end.offset.checked_sub(span.start.offset)?;
        [(0, 0), (2, 1)].into_iter().find(|(lead, trail)| wanted == lead + self.head + path + trail).map(|(lead, _)| {
            let by = lead + self.head;
            Pos::new(span.start.line, span.start.column + u32::try_from(by).unwrap_or_default(), span.start.offset + by)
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
    let (part, root) = (at.part, at.root);
    let shown = match step {
        None => format!("{}.{part}", root.name),
        Some(name) if at.reference.bare => format!("{name}.{part}"),
        Some(name) => format!("step.{name}.{part}"),
    };
    let span = at.key().unwrap_or(at.reference.span);
    let message = format!("unknown part `{shown}`");
    let diagnostic =
        Diagnostic::new(codes::ROOT_UNAVAILABLE, span, message).label(format!("not a part of {}", root.phrase));
    let list = root.list.iter().map(|part| format!("`{part}`")).collect::<Vec<_>>().join(", ");
    let diagnostic = diagnostic.help(format!("{} has {list}", root.phrase));
    let limit = (part.chars().count() / 3).max(1);
    let close: Vec<&str> = root
        .list
        .iter()
        .copied()
        .filter(|known| strsim::damerau_levenshtein(&part.to_lowercase(), &known.to_lowercase()) <= limit)
        .collect();
    let [one] = close.as_slice() else { return diagnostic };
    let diagnostic = diagnostic.help(format!("did you mean `{one}`?"));
    let Some(key) = at.key() else { return diagnostic };
    let (title, edit) = (format!("Write `{one}`"), vec![TextEdit::replace(key, *one)]);
    diagnostic.fix(if one.eq_ignore_ascii_case(part) { Fix::certain(title, edit) } else { Fix::suggested(title, edit) })
}
