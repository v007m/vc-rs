//! Reads compiled pieces and plain scalars off a file's tree for the program build.

use indexmap::IndexMap;
use serde_json::Number;
use vc_model::{
    Access, AgentPolicy, AllowFailure, ApiSource, Background, BodySpec, CALLBACK_PREFIX, CallAccess, CommandLine,
    CommandStep, Duration, Effect, Examples, FILE_KEY, HookRef, Loop, Method, Part, Ready, Retry, Size, Skip, Tag,
    Template, TemplateValue,
};
use vc_parser::{Node, ScalarKind, Value};

use crate::link::assets;
use crate::link::project;
use crate::link::project::Source;
use crate::parts::Piece;
use crate::shapes::Shape;

/// Makes a body of one kind from its template.
type MakeBody = fn(Template) -> BodySpec;

/// The single-key body maps that name a body kind other than JSON.
const BODY_KINDS: [(&str, MakeBody); 2] = [(FILE_KEY, BodySpec::File), ("$base64", BodySpec::Base64)];

/// The value the compiler lowered at `node`.
pub fn value(source: &Source<'_>, node: &Node) -> Option<TemplateValue> {
    match source.piece(node)? {
        Piece::Value(value) => Some(value.clone()),
        _ => None,
    }
}

/// The value the compiler lowered at `node`, or the value as written where it lowered nothing.
pub fn setting(source: &Source<'_>, node: &Node) -> TemplateValue {
    match source.piece(node) {
        Some(Piece::Value(value)) => return value.clone(),
        Some(Piece::Template(template)) => return TemplateValue::String(template.clone()),
        _ => {}
    }
    match &node.value {
        Value::Scalar(scalar) => match scalar.kind {
            ScalarKind::Bool => TemplateValue::Bool(scalar.text.eq_ignore_ascii_case("true")),
            ScalarKind::Int => scalar.text.parse::<i64>().map_or_else(|_| text_value(&scalar.text), whole),
            ScalarKind::Null | ScalarKind::Float | ScalarKind::String => text_value(&scalar.text),
        },
        Value::Seq(items) => TemplateValue::List(items.iter().map(|item| setting(source, item)).collect()),
        Value::Map(entries) => {
            TemplateValue::Map(entries.iter().map(|entry| (entry.key.clone(), setting(source, &entry.value))).collect())
        }
    }
}

fn whole(value: i64) -> TemplateValue {
    TemplateValue::Number(Number::from(value))
}

fn text_value(written: &str) -> TemplateValue {
    TemplateValue::String(literal(written))
}

/// `written` as a template with no references.
pub fn literal(written: &str) -> Template {
    Template { parts: vec![Part::Literal(written.to_owned())] }
}

/// The template the compiler parsed at `node`.
pub fn template(source: &Source<'_>, node: &Node) -> Option<Template> {
    match source.piece(node)? {
        Piece::Template(template) => Some(template.clone()),
        _ => None,
    }
}

/// A `command:` step: the string form is `run` alone; the map names `run` or `args`, with `dir`,
/// `env` and `background` (D1149).
pub fn command(source: &Source<'_>, node: &Node) -> Option<CommandStep> {
    if node.as_scalar().is_some() {
        return template(source, node).map(CommandStep::shell);
    }
    let line = match node.get("args") {
        Some(_) => {
            CommandLine::Argv(project::list(node, "args").iter().filter_map(|arg| template(source, arg)).collect())
        }
        None => CommandLine::Shell(template(source, node.get("run")?)?),
    };
    let dir = node.get("dir").and_then(|dir| template(source, dir));
    let background = node.get("background").and_then(|background| self::background(source, background));
    Some(CommandStep { line, dir, env: templates(source, node, "env"), background })
}

/// How a `ready` value becomes its kind.
type ReadyKind = fn(Template) -> Ready;

/// `background:`: the one `ready` kind written and `within`, 60s when not written.
fn background(source: &Source<'_>, node: &Node) -> Option<Background> {
    let ready = node.get("ready")?;
    let kinds: [(&str, ReadyKind); 3] = [("port", Ready::Port), ("url", Ready::Url), ("log", Ready::Log)];
    let ready = kinds.iter().find_map(|(key, kind)| Some(kind(template(source, ready.get(key)?)?)))?;
    let within = duration(source, node, "within").unwrap_or(Duration::new(std::time::Duration::from_mins(1)));
    Some(Background { ready, within })
}

/// The duration under `key`.
pub fn duration(source: &Source<'_>, node: &Node, key: &str) -> Option<Duration> {
    duration_of(source, node.get(key)?)
}

/// The duration `node` is written as.
pub fn duration_of(source: &Source<'_>, node: &Node) -> Option<Duration> {
    match source.piece(node)? {
        Piece::Duration(duration) => Some(*duration),
        _ => None,
    }
}

/// The size under `key`.
pub fn size(source: &Source<'_>, node: &Node, key: &str) -> Option<Size> {
    match source.piece(node.get(key)?)? {
        Piece::Size(size) => Some(*size),
        _ => None,
    }
}

/// The templates of the map under `key`, by name.
pub fn templates(source: &Source<'_>, node: &Node, key: &str) -> IndexMap<String, Template> {
    let entries = node.get(key).map(Node::entries).unwrap_or_default();
    entries.iter().filter_map(|entry| Some((entry.key.clone(), template(source, &entry.value)?))).collect()
}

/// `key` as a whole number.
pub fn number(node: &Node, key: &str) -> Option<u32> {
    project::text(node, key)?.parse().ok()
}

/// Whether `key` is `true`, taking the default `shape` declares for it when it is not written.
pub fn flag(shape: &Shape, node: &Node, key: &str) -> bool {
    let written = project::text(node, key).or_else(|| shape.find(key)?.default);
    written.is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

/// `key` as owned text.
pub fn owned(node: &Node, key: &str) -> Option<String> {
    project::text(node, key).map(str::to_owned)
}

/// The texts under `key`: the list's, or the one text written alone.
pub fn texts(node: &Node, key: &str) -> Vec<String> {
    let items = project::one_or_more(node, key);
    items.iter().filter_map(|item| item.as_scalar()).map(|scalar| scalar.text.clone()).collect()
}

/// The tags under `tags`.
pub fn tags(node: &Node) -> Vec<Tag> {
    texts(node, "tags").into_iter().map(Tag).collect()
}

/// `method`, `GET` when it is left out.
pub fn method(node: &Node) -> Method {
    Method::named(project::text(node, "method").unwrap_or_default()).unwrap_or(Method::Get)
}

/// A profile's `agents` rules; reads only when there is no `agents` block (D195). A word that is
/// none of `allow`, `ask` and `deny` is `deny`: the shape check has reported it (D849).
pub fn agents(node: Option<&Node>) -> AgentPolicy {
    let Some(node) = node else { return AgentPolicy::default() };
    let access = |node: &Node, key: &str| {
        project::text(node, key).and_then(|word| Access::from_word(&word.to_ascii_lowercase())).unwrap_or_default()
    };
    let call = node.get("call");
    let by_effect = |effect: Effect| call.map_or(Access::Deny, |call| access(call, effect.key()));
    AgentPolicy {
        run: access(node, "run"),
        write: access(node, "write"),
        call: CallAccess {
            read: by_effect(Effect::Read),
            change: by_effect(Effect::Change),
            delete: by_effect(Effect::Delete),
        },
    }
}

/// An api file's `source`: the API spec it syncs from.
pub fn api_source(source: &Source<'_>, root: &Node) -> Option<ApiSource> {
    let node = root.get("source")?;
    Some(ApiSource {
        openapi: owned(node, "openapi")?,
        headers: templates(source, node, "headers"),
        include: texts(node, "include"),
        operations: texts(node, "operations"),
    })
}

/// `skip`: a reason, or a reason with an end date.
pub fn skip(node: &Node) -> Option<Skip> {
    let skip = node.get("skip")?;
    if let Some(reason) = skip.as_scalar() {
        return Some(Skip { reason: reason.text.clone(), until: None });
    }
    Some(Skip { reason: owned(skip, "reason")?, until: owned(skip, "until") })
}

/// `allowFailure`: a reason, or a reason with an end date (D248, D865); `false` is kept as off, so a
/// test's `false` wins over its file's. `true` has no reason: V3105 reports it.
pub fn allow_failure(node: &Node) -> Option<AllowFailure> {
    let allow = node.get("allowFailure")?;
    if let Some(scalar) = allow.as_scalar() {
        let text = scalar.text.as_str();
        let is = |word: &str| scalar.kind == ScalarKind::Bool && text.eq_ignore_ascii_case(word);
        let reason = (!is("true") && !is("false") && !text.trim().is_empty()).then(|| text.to_owned());
        return Some(AllowFailure { reason, off: is("false"), ..AllowFailure::default() });
    }
    Some(AllowFailure { reason: owned(allow, "reason"), until: owned(allow, "until"), off: false })
}

/// `retry`: a number of further attempts, or `max` and the pause between them (D862).
pub fn retry(source: &Source<'_>, node: &Node) -> Option<Retry> {
    let retry = node.get("retry")?;
    let no_pause = || Duration::new(std::time::Duration::ZERO);
    if let Some(count) = retry.as_scalar() {
        return Some(Retry { attempts: count.text.parse().ok()?, delay: no_pause() });
    }
    let delay = duration(source, retry, "delay").unwrap_or_else(no_pause);
    Some(Retry { attempts: number(retry, "max")?, delay })
}

/// `forEach` or `repeat` on an action, `parallel` iterations at a time (1 when not written);
/// `forEach` wins when both are written.
pub fn looping(source: &Source<'_>, node: &Node) -> Option<Loop> {
    let parallel = number(node, "parallel").unwrap_or(1);
    if let Some(items) = node.get("forEach") {
        return Some(Loop::ForEach { items: value(source, items)?, parallel });
    }
    Some(Loop::Repeat { times: number(node, "repeat")?, parallel })
}

/// A `path#export` function reference, with the path made project-relative (D172); a
/// `callback:<id>` is kept as written (D1070).
pub fn hook(source: &Source<'_>, written: &str) -> HookRef {
    if let Some(id) = written.strip_prefix(CALLBACK_PREFIX) {
        return HookRef::callback(id);
    }
    let (file, export) = written.split_once('#').unwrap_or((written, ""));
    let file = assets::resolve(&assets::folder(source.path), file).unwrap_or_else(|| file.to_owned());
    HookRef { file, export: export.to_owned() }
}

/// The functions listed under `key`.
pub fn hooks(source: &Source<'_>, node: &Node, key: &str) -> Vec<HookRef> {
    let written = project::list(node, key).iter().filter_map(|item| project::text(item, "script"));
    written.map(|written| hook(source, written)).collect()
}

/// The request body at `node`: text, `$file`, `$base64`, or JSON, as written; the engine reads
/// a literal `$file` before the run (D272).
pub fn body(source: &Source<'_>, node: &Node) -> Option<BodySpec> {
    let value = value(source, node)?;
    Some(match value {
        TemplateValue::String(template) => BodySpec::Text(template),
        TemplateValue::Extend { base, changes, remove } => BodySpec::Extend { base, changes: *changes, remove },
        TemplateValue::Map(map) => special(map),
        other => BodySpec::Json(other),
    })
}

/// `examples`: rows written inline, a single-key `$file` map, or a template that yields the rows.
/// The rows of a `$file` or a dataset are read by the engine and passed to the planner (D132).
pub fn examples(source: &Source<'_>, node: Option<&Node>) -> Option<Examples> {
    match value(source, node?)? {
        TemplateValue::List(rows) => Some(Examples::Rows(rows)),
        TemplateValue::String(template) => Some(Examples::Template(template)),
        TemplateValue::Map(map) => match special(map) {
            BodySpec::File(template) => Some(Examples::File(template)),
            _ => None,
        },
        _ => None,
    }
}

fn special(map: IndexMap<String, TemplateValue>) -> BodySpec {
    let kind = map.first().and_then(|(key, value)| {
        let TemplateValue::String(template) = value else { return None };
        let (_, make) = BODY_KINDS.iter().find(|(name, _)| name == key)?;
        Some(make(template.clone()))
    });
    match kind {
        Some(kind) if map.len() == 1 => kind,
        _ => BodySpec::Json(TemplateValue::Map(map)),
    }
}
