use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::{SourceSpan, Sym};

/// A string that may hold `${…}` references, parsed once at compile time:
/// `"/users/${var.userId}"` is a literal part and a reference part.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Template {
    /// The literal text and references, in order; adjacent literals are merged.
    pub parts: Vec<Part>,
}

impl Template {
    /// Whether the value is exactly one reference and nothing else, so rendering keeps the
    /// referenced value's type (number, list, object) instead of producing a string.
    #[must_use]
    pub const fn preserves_type(&self) -> bool {
        matches!(self.parts.as_slice(), [Part::Ref(_)])
    }

    /// The reference when the template is exactly one, see [`Template::preserves_type`].
    #[must_use]
    pub const fn single_ref(&self) -> Option<&Reference> {
        match self.parts.as_slice() {
            [Part::Ref(reference)] => Some(reference),
            _ => None,
        }
    }

    /// Its references, in written order.
    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        self.parts.iter().filter_map(|part| match part {
            Part::Ref(reference) => Some(reference),
            Part::Literal(_) => None,
        })
    }

    /// The text when the template holds no reference, such as a `$file` path (D272).
    #[must_use]
    pub fn as_literal(&self) -> Option<&str> {
        match self.parts.as_slice() {
            [] => Some(""),
            [Part::Literal(text)] => Some(text),
            _ => None,
        }
    }
}

/// One piece of a [`Template`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Part {
    /// Text copied as is; `$${` has already been unescaped to `${`.
    Literal(String),
    /// A `${…}` reference.
    Ref(Reference),
}

/// A `${namespace.path(args) | pipe | pipe(args)}` reference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Reference {
    /// The root: `var`, `response`, a step id…
    pub ns: Namespace,
    /// The path after the root: `.body.items[0].id`.
    pub path: Path,
    /// Literal arguments of a generator call, `${fake.lorem.words(5)}`; empty otherwise.
    #[serde(serialize_with = "crate::json_text::list_out", deserialize_with = "crate::json_text::read")]
    pub args: Vec<Value>,
    /// The pipes applied left to right: `| int | default('x')`.
    pub pipes: Vec<PipeCall>,
    /// The whole `${…}`.
    pub span: SourceSpan,
    /// The root as written: `var` in `${ var.x }`, the id in `${step.id.body}`; the whole scalar
    /// where spans are approximate.
    pub root_span: SourceSpan,
    /// A step id written without `step.`, the form before D847 (V1019).
    #[serde(default)]
    pub bare: bool,
}

/// How a YAML scalar is written, so positions in its decoded text can be mapped back to the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(clippy::exhaustive_enums, reason = "closed set (D160)")]
pub enum ScalarStyle {
    /// Unquoted.
    Plain,
    /// `'…'`; `escaped` when the source holds a `''`.
    SingleQuoted {
        /// The source holds a `''`.
        escaped: bool,
    },
    /// `"…"`; `escaped` when the source holds a backslash.
    DoubleQuoted {
        /// The source holds a `\`.
        escaped: bool,
    },
    /// A `|` or `>` block.
    Block,
}

/// Where a scalar is written and how, the input to template parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ScalarSource {
    /// The whole scalar in the file, quotes included.
    pub span: SourceSpan,
    /// How it is written.
    pub style: ScalarStyle,
}

/// The root of a reference (D125).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Namespace {
    /// `var`: vars, call values, profile values and saved values.
    Var,
    /// `env`: operating-system environment variables.
    Env,
    /// `secret`: values from the secrets provider.
    Secret,
    /// `response`: the current call's response.
    Response,
    /// `request`: the current call's request as sent.
    Request,
    /// An action or step id: that action's last response.
    Step(Sym),
    /// `example`: the current row of `examples`.
    Example,
    /// `item`: the current element of a `forEach` loop.
    Item,
    /// `field`: the JSON field a redact `cel` rule is asked about (`name`, `value`).
    Field,
    /// `iteration`: `index` and `count` in a loop or repeated test.
    Iteration,
    /// `fake`: generated data.
    Fake,
    /// `generator`: a named generator of the config (D854).
    Generator,
    /// `dataset`: one of the project's datasets.
    Dataset,
    /// `run`: `id`, `startedAt`, `profiles`.
    Run,
    /// `command`: a `command:` step's `exitCode`, `stdout` and `stderr`, in its `expect` and
    /// `save` (D1149).
    Command,
    /// `prompt`: what a model score sends, read only by the api it names (D1234).
    Prompt,
    /// `tool`: the tool call a `tools` entry answers (D1358).
    Tool,
}

/// A path into a JSON value: `.body.items[-1]["x-id"]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Path {
    /// The steps, in order; empty means the value itself.
    pub segments: Vec<Segment>,
}

/// One step of a [`Path`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Segment {
    /// `.key` or `["quoted key"]`.
    Key(String),
    /// `[n]`; negative counts from the end.
    Index(i64),
    /// `[*]`: every element of a list.
    All,
}

/// One pipe in a reference: `take(10)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct PipeCall {
    /// The registered name: `take`.
    pub name: String,
    /// The literal arguments.
    #[serde(serialize_with = "crate::json_text::list_out", deserialize_with = "crate::json_text::read")]
    pub args: Vec<Value>,
    /// The name alone, for did-you-mean fixes.
    pub name_span: SourceSpan,
    /// The name and its arguments.
    pub span: SourceSpan,
}

/// The source of a `$cel` value or a CEL check, as written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct CelSource {
    /// The expression text.
    pub text: String,
    /// Where it was written.
    pub span: SourceSpan,
    /// How the scalar is written, so positions in the text can be mapped back to the file.
    pub style: ScalarStyle,
}

/// A CEL expression checked at compile time: it parses, and every root it reads is available
/// where it is written (D125). `vc-template` prepares it into an evaluator at run start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct CelProgram {
    /// The expression as written.
    pub source: CelSource,
    /// Each root the expression reads, with the fields and literal indexes selected after it
    /// (`response.body.items[0]`), in source order; the linker checks step ids against these.
    pub refs: Vec<Reference>,
}

/// A value that may hold templates anywhere inside: bodies, vars, saves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum TemplateValue {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(#[serde(serialize_with = "crate::json_text::out", deserialize_with = "crate::json_text::read")] Number),
    /// A string, possibly with references.
    String(Template),
    /// A list.
    List(Vec<Self>),
    /// A map, in written order.
    Map(IndexMap<String, Self>),
    /// A `$cel` computed value, checked at compile time.
    Cel(CelProgram),
    /// `$extend` a base value with `changes`, then delete the `$remove` paths.
    Extend {
        /// The value extended.
        base: Template,
        /// Deep-merged into the base.
        changes: Box<Self>,
        /// Deleted after the merge.
        remove: Vec<Path>,
    },
}

impl TemplateValue {
    /// Every reference the value makes, anywhere inside it, in written order; a `$cel` value
    /// gives the roots its expression reads.
    #[must_use]
    pub fn references(&self) -> Vec<&Reference> {
        let mut found = Vec::new();
        self.collect_references(&mut found);
        found
    }

    /// Adds every reference the value makes to `found`, as [`TemplateValue::references`] gives
    /// them, without a list of its own.
    pub fn collect_references<'v>(&'v self, found: &mut Vec<&'v Reference>) {
        match self {
            Self::Null | Self::Bool(_) | Self::Number(_) => {}
            Self::String(template) => found.extend(template.references()),
            Self::Cel(program) => found.extend(&program.refs),
            Self::List(items) => items.iter().for_each(|item| item.collect_references(found)),
            Self::Map(map) => map.values().for_each(|item| item.collect_references(found)),
            Self::Extend { base, changes, .. } => {
                found.extend(base.references());
                changes.collect_references(found);
            }
        }
    }
}

/// An expected status: one code (`201`), a class (`2xx`) or a gRPC code (`NOT_FOUND`, D808).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum StatusPattern {
    /// Exactly this code, 100 to 599.
    Code(u16),
    /// Any code in this hundred: 2 for `2xx`.
    Class(u8),
    /// Exactly this gRPC status code, 0 to 16: a `grpc` api's.
    Grpc(u8),
}

impl StatusPattern {
    /// Reads an expected status as written: a code from 100 to 599 (`201`), a class from `1xx`
    /// to `5xx`, or a gRPC code by name (`NOT_FOUND`) or number (0 to 16); `None` for anything
    /// else. The ranges do not overlap, so a written status is one kind or none.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        // One char that parses is a digit; three that parse into 100..=599 are three digits.
        let class = text.strip_suffix("xx").filter(|d| d.len() == 1).and_then(|d| d.parse::<u8>().ok());
        let code = Some(text).filter(|t| t.len() == 3).and_then(|t| t.parse::<u16>().ok());
        let class = class.filter(|c| (1..=5).contains(c));
        let code = code.filter(|c| (100..=599).contains(c));
        let http = class.map(Self::Class).or_else(|| code.map(Self::Code));
        http.or_else(|| grpc_status(text).map(Self::Grpc))
    }

    /// Whether `status` matches: an HTTP status for a code or class, a gRPC code for a gRPC one.
    #[must_use]
    pub fn matches(self, status: u16) -> bool {
        match self {
            Self::Code(code) => code == status,
            Self::Class(class) => status / 100 == u16::from(class),
            Self::Grpc(code) => u16::from(code) == status,
        }
    }

    /// Whether this is a gRPC code, which only a `grpc` api answers with.
    #[must_use]
    pub const fn is_grpc(self) -> bool {
        matches!(self, Self::Grpc(_))
    }
}

/// A gRPC code written as its name, or as a number from 0 to 16 with no sign or padding.
fn grpc_status(text: &str) -> Option<u8> {
    let number = text.parse::<u8>().ok().filter(|code| code.to_string() == text);
    let number = number.filter(|code| crate::grpc_code_name(*code).is_some());
    number.or_else(|| crate::grpc_code(text))
}

/// As written: `201`, `2xx`, or a gRPC code's name.
impl std::fmt::Display for StatusPattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Code(code) => write!(f, "{code}"),
            Self::Class(class) => write!(f, "{class}xx"),
            Self::Grpc(code) => match crate::grpc_code_name(*code) {
                Some(name) => f.write_str(name),
                None => write!(f, "{code}"),
            },
        }
    }
}

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
