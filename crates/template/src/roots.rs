use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::{Namespace, Reference, Segment, StringTable, Sym};

use crate::codes;
use crate::parse;
use crate::root_parts;

/// Roots available everywhere (D125).
const EVERYWHERE: &[Namespace] = &[
    Namespace::Var,
    Namespace::Env,
    Namespace::Secret,
    Namespace::Fake,
    Namespace::Generator,
    Namespace::Dataset,
    Namespace::Run,
];

/// The code and the explanation for each root that is only sometimes available (D125, D137).
const LIMITED: &[(Namespace, Code, &str)] = &[
    (Namespace::Response, codes::ROOT_UNAVAILABLE, "once a call is made: in expect, save, poll and cleanup"),
    (Namespace::Request, codes::ROOT_UNAVAILABLE, "once a call is made: in expect, save, poll and cleanup"),
    (Namespace::Command, codes::ROOT_UNAVAILABLE, "once a command runs: in its expect and save"),
    (
        Namespace::Prompt,
        codes::PROMPT_ROOT,
        "only in the request of an api a `judge` or `embedding` score or a `loop.user` names",
    ),
    (Namespace::Tool, codes::ROOT_UNAVAILABLE, "only inside a `tools` entry, about the call it answers"),
    (Namespace::Item, codes::LOOP_ROOT, "only inside forEach"),
    (Namespace::Field, codes::LOOP_ROOT, "only in a redact `cel` rule"),
    (Namespace::Iteration, codes::LOOP_ROOT, "only inside repeat, forEach or a repeated test"),
    (Namespace::Example, codes::LOOP_ROOT, "only in a test with examples"),
];

/// `steps`, which is meant as the `step` root.
const PLURAL_STEP: &str = "steps";

/// A root written where another is meant: an old name (V1019) or a response part written without
/// `response.` (V2105). The fix is certain when the root's span is exact.
struct Close {
    /// The root as written.
    written: &'static str,
    /// What to write instead.
    right: &'static str,
    /// The root that must be available at the spot for `right` to be meant.
    when: Namespace,
    code: Code,
    why: &'static str,
}

/// The names that stand for a nearby root where that root is available.
const CLOSE_ROOTS: &[Close] = &[
    Close {
        written: "item",
        right: "field",
        when: Namespace::Field,
        code: Code::V1019,
        why: "a redact rule reads the matched value as `field`",
    },
    Close {
        written: "body",
        right: "response.body",
        when: Namespace::Response,
        code: codes::ROOT_UNAVAILABLE,
        why: "the call's reply is read under `response`",
    },
    Close {
        written: "status",
        right: "response.status",
        when: Namespace::Response,
        code: codes::ROOT_UNAVAILABLE,
        why: "the call's reply is read under `response`",
    },
    Close {
        written: "headers",
        right: "response.headers",
        when: Namespace::Response,
        code: codes::ROOT_UNAVAILABLE,
        why: "the call's reply is read under `response`",
    },
    Close {
        written: "timing",
        right: "response.timing",
        when: Namespace::Response,
        code: codes::ROOT_UNAVAILABLE,
        why: "the call's reply is read under `response`",
    },
];

/// Which template and CEL roots are available at one spot in a file (D125).
///
/// `var`, `env`, `secret`, `fake`, `generator`, `dataset` and `run` are available everywhere; the others
/// only where the builder methods add them. A spot read before the run starts takes only the
/// roots [`Roots::only`] names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roots {
    added: Vec<Namespace>,
    only: Option<(&'static [Namespace], &'static str)>,
}

impl Roots {
    /// Only the roots available everywhere.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// After a call: `response` and `request` (in `expect`, `save`, `poll`, an api's `cleanup`).
    #[must_use]
    pub fn with_call(self) -> Self {
        self.with(&[Namespace::Response, Namespace::Request])
    }

    /// After a `command:` step: `command`, in its `expect` and `save`, and neither `response` nor
    /// `request` (D1149).
    #[must_use]
    pub fn with_command(self) -> Self {
        self.with(&[Namespace::Command])
    }

    /// In the request of an api a model score names: `prompt` (D1234).
    #[must_use]
    pub fn with_prompt(self) -> Self {
        self.with(&[Namespace::Prompt])
    }

    /// Inside a `tools` entry: `tool`, the call it answers (D1358).
    #[must_use]
    pub fn in_tool(self) -> Self {
        self.with(&[Namespace::Tool])
    }

    /// Inside `forEach`: `item` and `iteration`.
    #[must_use]
    pub fn in_for_each(self) -> Self {
        self.with(&[Namespace::Item, Namespace::Iteration])
    }

    /// In a redact `cel` rule: `field`; the older `item` is V1019 with a fix to `field`.
    #[must_use]
    pub fn in_redact_rule(self) -> Self {
        self.with(&[Namespace::Field])
    }

    /// Inside `repeat` or a repeated test: `iteration`.
    #[must_use]
    pub fn in_loop(self) -> Self {
        self.with(&[Namespace::Iteration])
    }

    /// In a test with `examples`: `example`.
    #[must_use]
    pub fn with_examples(self) -> Self {
        self.with(&[Namespace::Example])
    }

    /// After the action or step `id`, in the same test or block.
    #[must_use]
    pub fn with_step(self, id: Sym) -> Self {
        self.with(&[Namespace::Step(id)])
    }

    /// Only `roots`, whatever else is added; any other root is V2105 with `why` as its help, such
    /// as "`examples` is read before the run starts, so it reads only `var`, `env` and `dataset`".
    #[must_use]
    pub fn only(self, roots: &'static [Namespace], why: &'static str) -> Self {
        Self { only: Some((roots, why)), ..self }
    }

    fn with(mut self, roots: &[Namespace]) -> Self {
        self.added.extend_from_slice(roots);
        self
    }

    /// Checks that the reference's root is available here.
    ///
    /// # Errors
    ///
    /// V2102 for `item`, `example` or `iteration` outside its block, V2105 for any other root
    /// not available here. Whether a step id names a step at all is the linker's check.
    pub fn check(&self, reference: &Reference, strings: &StringTable) -> Result<(), Box<Diagnostic>> {
        let ns = reference.ns;
        if let Some((roots, why)) = self.only {
            return if roots.contains(&ns) { Ok(()) } else { Err(Box::new(outside(reference, strings, why))) };
        }
        if EVERYWHERE.contains(&ns) || self.added.contains(&ns) {
            return Self::unknown_part(reference, strings).map_or(Ok(()), |found| Err(Box::new(found)));
        }
        if let Some(close) = self.close(reference, strings) {
            return Err(Box::new(close));
        }
        let step = step_name(ns, strings);
        let (code, needs) = LIMITED
            .iter()
            .find(|(root, ..)| *root == ns)
            .map_or((codes::ROOT_UNAVAILABLE, "only after that action, in the same test or block"), |(_, c, n)| {
                (*c, *n)
            });
        let name = parse::root_name(ns).or(step).unwrap_or("step");
        let diagnostic = Diagnostic::new(code, reference.span, format!("`{name}` is not available here"));
        Err(Box::new(diagnostic.help(format!("`{name}` is available {needs}"))))
    }
}

impl Roots {
    /// V2105 when the first key after `response`, `request`, `run`, `iteration`, `command`, `prompt` or
    /// `step.<id>` is not one of its parts, with the close part as a suggested fix when the reference is written plainly.
    #[must_use]
    pub fn unknown_part(reference: &Reference, strings: &StringTable) -> Option<Diagnostic> {
        root_parts::unknown(reference, strings)
    }

    /// V2105 for a bare word that a template reads as a step ID but that stands for a part of the
    /// reply here, such as `${body.id}` in `save`: the same diagnostic and certain fix as a bare
    /// `body` in CEL. `None` for any other reference.
    #[must_use]
    pub fn close_root(&self, reference: &Reference, strings: &StringTable) -> Option<Diagnostic> {
        if !reference.bare || self.only.is_some() {
            return None;
        }
        self.close(reference, strings)
    }

    /// The diagnostic for a root of [`CLOSE_ROOTS`] written where the root it stands for is
    /// available, with a certain fix when the root's span is exact.
    fn close(&self, reference: &Reference, strings: &StringTable) -> Option<Diagnostic> {
        let name = parse::root_name(reference.ns).or_else(|| step_name(reference.ns, strings))?;
        let close = CLOSE_ROOTS.iter().find(|close| close.written == name && self.added.contains(&close.when))?;
        let message = if close.code == Code::V1019 {
            format!("`{name}` is now read as `{}`", close.right)
        } else {
            format!("`{name}` is not available here")
        };
        let label = if close.code == Code::V1019 { "old spelling" } else { "not a root" };
        let diagnostic = Diagnostic::new(close.code, reference.root_span, message).label(label).help(close.why);
        if reference.root_span.byte_range().len() != name.len() {
            return Some(diagnostic);
        }
        let edit = TextEdit::replace(reference.root_span, close.right);
        Some(diagnostic.fix(Fix::certain(format!("Write `{}`", close.right), vec![edit])))
    }
}

/// V2105 for a root a [`Roots::only`] spot does not read.
fn outside(reference: &Reference, strings: &StringTable, why: &str) -> Diagnostic {
    let name = parse::root_name(reference.ns).or_else(|| step_name(reference.ns, strings)).unwrap_or("step");
    Diagnostic::new(codes::ROOT_UNAVAILABLE, reference.span, format!("`{name}` is not available here")).help(why)
}

fn step_name(ns: Namespace, strings: &StringTable) -> Option<&str> {
    match ns {
        Namespace::Step(id) => strings.resolve(id),
        _ => None,
    }
}

impl Roots {
    /// V2105 for a step id that no action in reach declares, where [`Roots::check`] says only
    /// that it is not available. A bare word lists the roots a template can start with, and the
    /// `steps` that ran earlier; a `step.<id>` lists only those ids (D943).
    #[must_use]
    pub fn undeclared(reference: &Reference, name: &str, steps: &[&str]) -> Diagnostic {
        let message = if reference.bare {
            format!("`{name}` is not a root or a step ID")
        } else {
            format!("`step.{name}` is not the ID of a step")
        };
        let help = if reference.bare { roots_help() } else { ids_help(steps) };
        let label = if reference.bare { "unknown root" } else { "unknown step" };
        let diagnostic = Diagnostic::new(codes::ROOT_UNAVAILABLE, reference.span, message).label(label).help(help);
        let diagnostic = match steps {
            [] => diagnostic,
            some => diagnostic.note(format!("ran earlier here: {}", some.join(", "))),
        };
        closest(diagnostic, (reference, name), steps)
    }
}

/// The roots a template starts with. `field`, `prompt` and `tool` are left out: they are read only
/// in a redact rule, a model score's api and a `tools` entry.
fn roots_help() -> String {
    let rare = [Namespace::Field, Namespace::Prompt, Namespace::Tool].map(parse::root_name);
    let roots = parse::root_names().filter(|root| !rare.contains(&Some(*root))).collect::<Vec<_>>().join(", ");
    format!("start it with a root ({roots}); `step.<id>` reads the action that ran earlier with that ID")
}

fn ids_help(steps: &[&str]) -> String {
    if steps.is_empty() {
        "no action with an `id` ran earlier in this test or block; `step.<id>` reads one that did".to_owned()
    } else {
        "`step.<id>` reads the action that ran earlier with that ID".to_owned()
    }
}

/// `diagnostic` with the roots and `steps` close to `name`: as help, and as a fix when exactly one
/// is and the root's span is exact. The fix is certain only for the same word in another case, or
/// `steps` for `step` (D952); a near root or step ID is a suggestion.
fn closest(diagnostic: Diagnostic, (reference, name): (&Reference, &str), steps: &[&str]) -> Diagnostic {
    let limit = (name.chars().count() / 3).max(1);
    let distance = |known: &str| strsim::damerau_levenshtein(&name.to_lowercase(), &known.to_lowercase());
    let roots =
        parse::root_names().filter(|root| reference.bare && *root != parse::STEP_ROOT).map(|root| -> &str { root });
    let close: Vec<&str> = roots.chain(steps.iter().copied()).filter(|known| distance(known) <= limit).collect();
    let (one, certain) = match close.as_slice() {
        [] if reference.bare && is_step_root(name) => (parse::STEP_ROOT, true),
        [] => return diagnostic,
        [one] => (*one, one.eq_ignore_ascii_case(name)),
        several => return diagnostic.help(format!("did you mean one of {}?", quoted(several))),
    };
    let diagnostic = diagnostic.help(format!("did you mean `{one}`?"));
    if reference.root_span.byte_range().len() != name.len() {
        return diagnostic;
    }
    let (title, written) = if reference.bare && steps.contains(&one) {
        (format!("Write `step.{one}{}`", rest(reference)), format!("step.{one}"))
    } else {
        (format!("Write `{one}`"), one.to_owned())
    };
    let edit = vec![TextEdit::replace(reference.root_span, written)];
    diagnostic.fix(if certain { Fix::certain(title, edit) } else { Fix::suggested(title, edit) })
}

/// Whether `name` is `step` or `steps` in any case: `Step`, `steps`.
fn is_step_root(name: &str) -> bool {
    [parse::STEP_ROOT, PLURAL_STEP].iter().any(|root| name.eq_ignore_ascii_case(root))
}

/// `words` in backticks, joined with commas: "`make`, `fetch`".
fn quoted(words: &[&str]) -> String {
    words.iter().map(|word| format!("`{word}`")).collect::<Vec<_>>().join(", ")
}

/// The path after the root, as written: `.body.id`, `[0]`.
fn rest(reference: &Reference) -> String {
    let segments = reference.path.segments.iter();
    segments
        .map(|segment| match segment {
            Segment::Key(key) => format!(".{key}"),
            Segment::Index(at) => format!("[{at}]"),
            Segment::All => "[*]".to_owned(),
        })
        .collect()
}
