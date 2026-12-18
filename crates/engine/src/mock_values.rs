//! Values `vc mock` makes from an api's own shapes (D996): a `body.equals` literal, each
//! `body.match` path (a literal as written, a matcher made into a value that passes it) and a
//! `body.schema` schema. Each matcher name takes a step from a table, not a `match`.

use serde_json::{Map, Number, Value, json};
use vc_model::{CheckKind, Expect, Matcher, MatcherArg, MatcherCall, Part, Program, Segment, Template, TemplateValue};
use vc_template::{FakeCx, sample_of_name, sample_of_schema};

/// Makes values from a program's shapes with one request's draws.
pub struct Maker<'a> {
    pub program: &'a Program,
    pub cx: &'a FakeCx<'a>,
}

/// What a matcher's calls ask of the value, gathered before it is made.
#[derive(Default)]
struct Shape {
    schema: Map<String, Value>,
    value: Option<Value>,
    prefix: String,
    suffix: String,
    length: Option<usize>,
    empty: bool,
}

/// What a matcher call adds to the shape.
type Step = fn(&mut Shape, &MatcherArg, &Maker<'_>);

/// The step each matcher takes; `ne`, `notIn`, `not`, `none` and `exists` take none.
const STEPS: &[(&str, Step)] = &[
    ("eq", |shape, arg, maker| shape.value = Some(maker.arg(arg))),
    ("in", |shape, arg, maker| shape.value = maker.arg(arg).as_array().and_then(|list| list.first()).cloned()),
    ("type", |shape, arg, maker| keyed(shape, "type", maker.arg(arg))),
    ("format", |shape, arg, maker| keyed(shape, "format", maker.arg(arg))),
    ("regex", |shape, arg, maker| keyed(shape, "pattern", maker.arg(arg))),
    ("gt", |shape, arg, maker| bound(shape, ("minimum", 1), &maker.arg(arg))),
    ("gte", |shape, arg, maker| bound(shape, ("minimum", 0), &maker.arg(arg))),
    ("lt", |shape, arg, maker| bound(shape, ("maximum", -1), &maker.arg(arg))),
    ("lte", |shape, arg, maker| bound(shape, ("maximum", 0), &maker.arg(arg))),
    ("between", between),
    ("every", |shape, arg, maker| shape.value = Some(Value::Array(vec![maker.nested(arg, None)]))),
    ("some", |shape, arg, maker| shape.value = Some(Value::Array(vec![maker.nested(arg, None)]))),
    ("allOf", all_of),
    ("anyOf", |shape, arg, maker| shape.value = maker.each(arg).into_iter().next()),
    ("fields", fields),
    ("paths", paths),
    ("startsWith", |shape, arg, maker| shape.prefix = text(&maker.arg(arg))),
    ("endsWith", |shape, arg, maker| shape.suffix = text(&maker.arg(arg))),
    ("contains", |shape, arg, maker| shape.prefix.push_str(&text(&maker.arg(arg)))),
    ("length", length),
    ("empty", |shape, arg, maker| shape.empty = maker.arg(arg) == Value::Bool(true)),
];

impl Maker<'_> {
    /// The body `expect` describes: the `body.equals` literal, else the `body.schema` schema's
    /// value, with each `body.match` path set over it; `None` when it describes no body.
    pub fn body_of(&self, expect: &Expect) -> Option<Value> {
        let checks = |kind: CheckKind| expect.checks.iter().filter(move |check| check.kind == kind);
        let equals = checks(CheckKind::Equals).find_map(|check| match &check.matcher {
            Matcher::Equals(value) => Some(self.literal(value, None)),
            _ => None,
        });
        let mut body = equals.or_else(|| checks(CheckKind::Schema).find_map(|check| self.schema(&check.matcher)));
        for check in checks(CheckKind::Match) {
            let segments = check.target.as_ref().map_or(&[][..], |path| path.segments.as_slice());
            let value = self.matcher(&check.matcher, last_key(segments));
            body = Some(put(body.unwrap_or(Value::Null), segments, value));
        }
        body
    }

    /// `value` as written, each reference given a value made from its last key.
    pub fn literal(&self, value: &TemplateValue, field: Option<&str>) -> Value {
        match value {
            TemplateValue::Bool(flag) => Value::Bool(*flag),
            TemplateValue::Number(number) => Value::Number(number.clone()),
            TemplateValue::String(template) => self.template(template, field),
            TemplateValue::List(items) => Value::Array(items.iter().map(|item| self.literal(item, field)).collect()),
            TemplateValue::Map(entries) => Value::Object(
                entries.iter().map(|(name, inner)| (name.clone(), self.literal(inner, Some(name)))).collect(),
            ),
            TemplateValue::Null | TemplateValue::Cel(_) | TemplateValue::Extend { .. } => Value::Null,
        }
    }

    /// A value for the field `name`: a string its name implies, else a word.
    pub fn named(&self, name: Option<&str>) -> Value {
        let named = name.and_then(|name| sample_of_name(name, self.cx));
        named.unwrap_or_else(|| sample_of_schema(&json!({"type": "string"}), &Value::Null, self.cx))
    }

    fn template(&self, template: &Template, field: Option<&str>) -> Value {
        if let Some(text) = template.as_literal() {
            return Value::from(text);
        }
        let mut written = String::new();
        for part in &template.parts {
            match part {
                Part::Literal(text) => written.push_str(text),
                Part::Ref(reference) => {
                    let name = last_key(&reference.path.segments).or(field);
                    written.push_str(&text(&self.named(name)));
                }
            }
        }
        Value::String(written)
    }

    /// A value that passes `matcher`, for the field `field`.
    fn matcher(&self, matcher: &Matcher, field: Option<&str>) -> Value {
        match matcher {
            Matcher::Equals(value) => self.literal(value, field),
            Matcher::All(calls) => self.calls(calls, field),
            Matcher::Status(_) | Matcher::StatusOf(_) | Matcher::Score(_) => Value::Null,
        }
    }

    fn calls(&self, calls: &[MatcherCall], field: Option<&str>) -> Value {
        let mut shape = Shape::default();
        for call in calls {
            self.step(&mut shape, call);
        }
        shape.finish(self, field)
    }

    /// What `call` adds to `shape`, by its matcher's step.
    fn step(&self, shape: &mut Shape, call: &MatcherCall) {
        if let Some((_, step)) = STEPS.iter().find(|(name, _)| *name == call.name) {
            step(shape, &call.arg, self);
        }
    }

    /// The value of a schema check's schema, its `#/pointer` resolved in its file.
    fn schema(&self, matcher: &Matcher) -> Option<Value> {
        let Matcher::Equals(TemplateValue::String(template)) = matcher else { return None };
        let key = template.as_literal()?;
        let (file, pointer) = key.split_once('#').unwrap_or((key, ""));
        let root = self.program.schemas.get(key).or_else(|| self.program.schemas.get(file))?;
        let schema = if pointer.is_empty() { root } else { root.pointer(pointer)? };
        Some(sample_of_schema(schema, root, self.cx))
    }

    /// A value made from `arg` as a plain value: a literal, a range's two ends, a list.
    fn arg(&self, arg: &MatcherArg) -> Value {
        match arg {
            MatcherArg::Value(value) => self.literal(value, None),
            MatcherArg::Range(ends) => Value::Array(ends.iter().map(|end| self.arg(end)).collect()),
            MatcherArg::Matcher(inner) => self.matcher(inner, None),
            _ => Value::Null,
        }
    }

    /// A value that passes the matcher `arg` holds.
    fn nested(&self, arg: &MatcherArg, field: Option<&str>) -> Value {
        match arg {
            MatcherArg::Matcher(inner) => self.matcher(inner, field),
            other => self.arg(other),
        }
    }

    /// A value for each matcher a list argument holds.
    fn each(&self, arg: &MatcherArg) -> Vec<Value> {
        let MatcherArg::Matchers(list) = arg else { return Vec::new() };
        list.iter().map(|matcher| self.matcher(matcher, None)).collect()
    }

    /// A value made from `schema` for the field `field`, which picks a string by its name.
    fn sample(&self, schema: &Value, field: Option<&str>) -> Value {
        let Some(name) = field else { return sample_of_schema(schema, &Value::Null, self.cx) };
        let wrapped = json!({"type": "object", "properties": {name: schema}});
        sample_of_schema(&wrapped, &Value::Null, self.cx).get(name).cloned().unwrap_or(Value::Null)
    }
}

impl Shape {
    fn finish(mut self, maker: &Maker<'_>, field: Option<&str>) -> Value {
        let texty = !self.prefix.is_empty() || !self.suffix.is_empty();
        let stringy = texty || self.schema.contains_key("format") || self.schema.contains_key("pattern");
        if stringy && !self.schema.contains_key("type") {
            self.schema.insert("type".to_owned(), Value::from("string"));
        }
        let mut value = match self.value.take() {
            Some(value) => value,
            None if self.schema.is_empty() => maker.named(field),
            None => maker.sample(&Value::Object(std::mem::take(&mut self.schema)), field),
        };
        if self.empty {
            value = emptied(&value);
        }
        if let Some(length) = self.length {
            value = sized(value, length);
        }
        if texty && let Value::String(text) = &value {
            return Value::String(format!("{}{text}{}", self.prefix, self.suffix));
        }
        value
    }
}

fn keyed(shape: &mut Shape, key: &str, value: Value) {
    shape.schema.insert(key.to_owned(), value);
}

/// Sets the bound `key`, moved by `step` for an exclusive one; an integer bound types the
/// value as an integer.
fn bound(shape: &mut Shape, (key, step): (&str, i64), limit: &Value) {
    let moved = limit.as_i64().map_or_else(
        || {
            let nudge = 0.01 * f64::from(i32::try_from(step).unwrap_or(0));
            limit.as_f64().and_then(|real| Number::from_f64(real + nudge)).map_or(Value::Null, Value::Number)
        },
        |whole| {
            shape.schema.entry("type").or_insert_with(|| Value::from("integer"));
            Value::from(whole.saturating_add(step))
        },
    );
    shape.schema.insert(key.to_owned(), moved);
}

fn between(shape: &mut Shape, arg: &MatcherArg, maker: &Maker<'_>) {
    let ends = maker.arg(arg);
    if let Some([low, high]) = ends.as_array().map(Vec::as_slice) {
        bound(shape, ("minimum", 0), low);
        bound(shape, ("maximum", 0), high);
    }
}

/// Every matcher in the list adds to the one shape.
fn all_of(shape: &mut Shape, arg: &MatcherArg, maker: &Maker<'_>) {
    let MatcherArg::Matchers(list) = arg else { return };
    for matcher in list {
        match matcher {
            Matcher::All(calls) => calls.iter().for_each(|call| maker.step(shape, call)),
            other => shape.value = Some(maker.matcher(other, None)),
        }
    }
}

fn fields(shape: &mut Shape, arg: &MatcherArg, maker: &Maker<'_>) {
    let MatcherArg::Fields(list) = arg else { return };
    let made = list.iter().map(|(name, matcher)| (name.clone(), maker.matcher(matcher, Some(name))));
    shape.value = Some(Value::Object(made.collect()));
}

fn paths(shape: &mut Shape, arg: &MatcherArg, maker: &Maker<'_>) {
    let MatcherArg::Paths(list) = arg else { return };
    let mut value = Value::Object(Map::new());
    for (path, matcher) in list {
        let made = maker.matcher(matcher, last_key(&path.segments));
        value = put(value, &path.segments, made);
    }
    shape.value = Some(value);
}

fn length(shape: &mut Shape, arg: &MatcherArg, maker: &Maker<'_>) {
    let value = maker.arg(arg);
    let least = value.as_array().and_then(|ends| ends.first()).unwrap_or(&value).as_u64();
    shape.length = least.and_then(|least| usize::try_from(least).ok());
}

/// `value` with `length` characters or items.
fn sized(value: Value, length: usize) -> Value {
    match value {
        Value::Array(items) => {
            let filler = items.first().cloned().unwrap_or(Value::Null);
            Value::Array((0..length).map(|at| items.get(at).cloned().unwrap_or_else(|| filler.clone())).collect())
        }
        Value::String(text) => Value::String(text.chars().chain(std::iter::repeat('x')).take(length).collect()),
        other => other,
    }
}

/// The empty value of `value`'s type.
fn emptied(value: &Value) -> Value {
    match value {
        Value::Array(_) => Value::Array(Vec::new()),
        Value::Object(_) => Value::Object(Map::new()),
        _ => Value::from(""),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The last key of `segments`, which names the field it reaches.
fn last_key(segments: &[Segment]) -> Option<&str> {
    segments.iter().rev().find_map(|segment| if let Segment::Key(key) = segment { Some(key.as_str()) } else { None })
}

/// `into` with `value` at `segments`, making the objects and lists on the way.
pub fn put(into: Value, segments: &[Segment], value: Value) -> Value {
    let Some((first, rest)) = segments.split_first() else { return value };
    match first {
        Segment::Key(key) => {
            let mut map = if let Value::Object(map) = into { map } else { Map::new() };
            let slot = map.entry(key.clone()).or_insert(Value::Null);
            *slot = put(slot.take(), rest, value);
            Value::Object(map)
        }
        Segment::Index(at) => {
            let mut list = if let Value::Array(list) = into { list } else { Vec::new() };
            let at = usize::try_from(*at).unwrap_or(0);
            list.resize(list.len().max(at.saturating_add(1)), Value::Null);
            if let Some(slot) = list.get_mut(at) {
                *slot = put(slot.take(), rest, value);
            }
            Value::Array(list)
        }
        Segment::All => {
            let list = if let Value::Array(list) = into { list } else { vec![Value::Null] };
            let list = if list.is_empty() { vec![Value::Null] } else { list };
            Value::Array(list.into_iter().map(|item| put(item, rest, value.clone())).collect())
        }
    }
}

#[cfg(test)]
#[path = "mock_values_tests.rs"]
mod tests;
