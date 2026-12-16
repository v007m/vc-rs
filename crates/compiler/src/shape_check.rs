//! The shape-check stage: walks a parsed file against its [`Shape`] and reports unknown keys
//! (V1004), missing keys (V1005, V1003), wrong value types and numbers below a key's least
//! (V2302), and one-of groups (V2201).
//! Values the next stage compiles (templates, units, matchers, CEL) are collected as leaves.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::Date;
use vc_parser::{Entry, Node, ScalarKind, Value};

use crate::shapes::{Key, Scope, Shape, Ty, Unit, article, mismatch, takes};
use crate::suggest::{self, Misspelling};

/// What a leaf compiles to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeafTy {
    /// A template.
    Template,
    /// A duration, written out (a template is V2301).
    Duration,
    /// A size, written out (a template is V2301).
    Size,
    /// A status, a list of them, or a matcher.
    Status,
    /// A literal or a matcher, comparing in a unit.
    Matcher(Unit),
    /// A CEL expression.
    Cel,
    /// Any value.
    Value,
}

/// A value for the compile-parts stage: where it is in the tree and what it compiles to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    /// What it compiles to.
    pub ty: LeafTy,
    /// Child indexes from the root: list items, or map entries in written order.
    pub path: Vec<usize>,
    /// The roots its templates may read (D125).
    pub scope: Scope,
}

/// What the walk found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Walk {
    /// The values to compile, in written order.
    pub leaves: Vec<Leaf>,
    /// The `id` of every action, so CEL can read the steps of the file (the linker checks order).
    pub steps: Vec<String>,
    /// Every problem found.
    pub diagnostics: Diagnostics,
}

/// The top-level key editors read the schema's URL from (`"$schema": "…"`, common in JSON): it
/// is allowed in every kind of file and ignored.
const EDITOR_SCHEMA: &str = "$schema";

/// The shape whose `id`s name steps.
const STEP_SHAPE: &str = "action";

/// Walks `root` against `shape`.
pub fn check(root: &Node, shape: &'static Shape) -> Walk {
    let file_type = root.get("type").and_then(Node::as_str).map(str::to_owned);
    let mut walker = Walker { walk: Walk::default(), path: Vec::new(), file_type };
    walker.map(root, shape, Scope::NONE);
    walker.walk
}

/// The node at `path` under `root`, as a [`Leaf`] records it.
pub fn at<'n>(root: &'n Node, path: &[usize]) -> Option<&'n Node> {
    path.iter().try_fold(root, |node, &index| match &node.value {
        Value::Seq(items) => items.get(index),
        Value::Map(entries) => entries.get(index).map(|entry| &entry.value),
        Value::Scalar(_) => None,
    })
}

struct Walker {
    walk: Walk,
    path: Vec<usize>,
    /// The file's `type`, which its items speak unless they set their own.
    file_type: Option<String>,
}

impl Walker {
    fn push(&mut self, diagnostic: Diagnostic) {
        self.walk.diagnostics.push(diagnostic);
    }

    fn value(&mut self, node: &Node, ty: Ty, scope: Scope) {
        if !accepts(ty, node) {
            self.push(mismatch(node, ty));
            return;
        }
        match ty {
            Ty::Obj(shape) => self.map(node, shape(), scope),
            Ty::List(item) | Ty::MapOf(item) => self.children(node, *item, scope),
            Ty::Either(alternatives) => self.either(node, alternatives, scope),
            Ty::TypeName(_) if node.as_str().is_some_and(|text| crate::is_lower_word(text, false)) => {}
            Ty::Enum(words) | Ty::TypeName(words) => self.word(node, words),
            other => self.leaf(other, row_source(node, scope)),
        }
    }

    fn children(&mut self, node: &Node, ty: Ty, scope: Scope) {
        let children: Vec<&Node> = match &node.value {
            Value::Seq(items) => items.iter().collect(),
            Value::Map(entries) => entries.iter().map(|entry| &entry.value).collect(),
            Value::Scalar(_) => Vec::new(),
        };
        for (index, child) in children.into_iter().enumerate() {
            self.path.push(index);
            self.value(child, ty, scope);
            self.path.pop();
        }
    }

    fn either(&mut self, node: &Node, alternatives: &[Ty], scope: Scope) {
        let Some(ty) = alternatives.iter().find(|ty| accepts(**ty, node)) else { return };
        match (ty, node.as_str()) {
            (Ty::Enum(words), Some(text)) if !words.contains(&text) => self.push(other_word(node, text, alternatives)),
            _ => self.value(node, *ty, scope),
        }
    }

    fn word(&mut self, node: &Node, words: &'static [&'static str]) {
        let Some(text) = node.as_str().filter(|text| !words.contains(text)) else { return };
        self.push(unknown_word(node, text, words));
    }

    fn leaf(&mut self, ty: Ty, scope: Scope) {
        if let Some(ty) = leaf_ty(ty) {
            self.walk.leaves.push(Leaf { ty, path: self.path.clone(), scope });
        }
    }

    fn map(&mut self, node: &Node, shape: &'static Shape, scope: Scope) {
        let Value::Map(entries) = &node.value else {
            let message = format!("expected {} map, found {}", noun_of(shape.title), found(node));
            return self.push(Diagnostic::new(Code::V2302, node.span, message));
        };
        for (index, entry) in entries.iter().enumerate() {
            if self.path.is_empty() && entry.key == EDITOR_SCHEMA {
                continue;
            }
            let Some(key) = shape.find(&entry.key) else {
                self.unknown((node, shape), index, scope);
                continue;
            };
            self.path.push(index);
            let scope = scope.with(key.scope).with(sibling_scope(shape, entries, key));
            match crate::shapes::one_for_list(entry, key) {
                Some(found) => self.push(found),
                None if !accepts(key.ty, &entry.value) => self.push(takes(key, &entry.value)),
                None => self.value(&entry.value, key.ty, scope),
            }
            self.path.pop();
            self.least(&entry.value, key);
            self.most(&entry.value, key);
        }
        self.required(node, shape);
        self.one_of(node, shape);
        self.step(node, shape);
    }

    /// A key `shape` does not take: V1004, unless it is a plugin type's block (D1163), the key
    /// named after the type in force; any value is taken here, and the plugin's schema checks it.
    fn unknown(&mut self, (node, shape): (&Node, &'static Shape), index: usize, scope: Scope) {
        let entries = node.entries();
        let Some(entry) = entries.get(index) else { return };
        if !self.is_plugin_block(node, shape, &entry.key) {
            return self.push(unknown_key(entry, (entries, shape)));
        }
        self.path.push(index);
        self.leaf(Ty::Value, scope);
        self.path.pop();
    }

    /// Whether `key` is the block of the type `node` speaks (its own, else its file's), when
    /// `shape` takes a plugin's type and that type is none of the built-in ones.
    fn is_plugin_block(&self, node: &Node, shape: &Shape, key: &str) -> bool {
        let Some(Ty::TypeName(built_in)) = shape.find("type").map(|found| found.ty) else { return false };
        let in_force = node.get("type").and_then(Node::as_str).or(self.file_type.as_deref());
        in_force.is_some_and(|name| name == key && !built_in.contains(&name) && crate::is_lower_word(name, false))
    }

    /// V2302 for a whole number below the least `key` takes: `repeat: 0`.
    fn least(&mut self, node: &Node, key: &Key) {
        let Some(min) = key.min else { return };
        let Some(number) = whole(node).filter(|number| *number < min) else { return };
        let message = format!("`{}` takes a whole number of at least {min}, found {number}", key.name);
        let help = key.example.map_or_else(
            || format!("write {min} or more"),
            |example| format!("write {min} or more: `{}: {example}`", key.name),
        );
        let diagnostic = Diagnostic::new(Code::V2302, node.span, message).label(format!("below {min}"));
        self.push(diagnostic.help(help));
    }

    /// V2302 for a whole number above the most `key` takes: `threads: 65`.
    fn most(&mut self, node: &Node, key: &Key) {
        let Some(max) = key.max else { return };
        let Some(number) = whole(node).filter(|number| *number > max) else { return };
        let message = format!("`{}` takes a whole number of at most {max}, found {number}", key.name);
        let diagnostic = Diagnostic::new(Code::V2302, node.span, message).label(format!("above {max}"));
        self.push(diagnostic.help(format!("write {max} or less")));
    }

    fn required(&mut self, node: &Node, shape: &'static Shape) {
        for key in shape.all_keys().filter(|key| key.required && node.get(key.name).is_none()) {
            self.push(missing_key(node, shape, (key.name, None)));
        }
    }

    fn one_of(&mut self, node: &Node, shape: &'static Shape) {
        let Some(group) = shape.one_of else { return };
        let written: Vec<&Entry> = node.entries().iter().filter(|e| group.keys.contains(&e.key.as_str())).collect();
        let keys = suggest::quoted_or(group.keys);
        let diagnostic = match written.as_slice() {
            [_] => return,
            [] => {
                let at = node.entries().first().map_or(node.span, |entry| entry.key_span);
                Diagnostic::new(group.code, at, format!("{} needs {keys}", noun_of(shape.title)))
            }
            [first, second, ..] => Diagnostic::new(group.code, second.key_span, format!("write only one of {keys}"))
                .label(format!("`{}` is also written", second.key))
                .secondary(first.key_span, format!("`{}` is written here", first.key)),
        };
        self.push(diagnostic);
    }

    fn step(&mut self, node: &Node, shape: &'static Shape) {
        if shape.title == STEP_SHAPE
            && let Some(id) = node.get("id").and_then(Node::as_str)
        {
            self.walk.steps.push(id.to_owned());
        }
    }
}

/// V2302 for `text`, the value of `node`, which is none of `words`, with the close word as its fix.
pub fn unknown_word(node: &Node, text: &str, words: &[&str]) -> Diagnostic {
    let message = format!("expected one of {}, found `{text}`", suggest::quoted(words));
    let diagnostic = Diagnostic::new(Code::V2302, node.span, message).label("not a known value");
    suggest::hint(diagnostic, &Misspelling { word: text, span: node.span, known: words })
}

/// The roots that sibling keys such as `examples` and `forEach` add for `key`.
/// Inline rows are rendered per instance, so they read every root a test may; only a row source
/// read before the run (one template, a `$file` map) keeps [`Scope::ROWS`].
const fn row_source(node: &Node, scope: Scope) -> Scope {
    if matches!(node.value, Value::Seq(_)) { scope.without(Scope::ROWS) } else { scope }
}

fn sibling_scope(shape: &Shape, entries: &[Entry], key: &Key) -> Scope {
    shape
        .scopes
        .iter()
        .filter(|(name, _)| *name != key.name && entries.iter().any(|entry| entry.key == *name))
        .fold(Scope::NONE, |scope, (_, added)| scope.with(*added))
}

/// Whether `node` has the kind `ty` takes; scalars are checked loosely where the next stage
/// parses them (durations, sizes, statuses).
pub fn accepts(ty: Ty, node: &Node) -> bool {
    match ty {
        Ty::Either(alternatives) => alternatives.iter().any(|ty| accepts(*ty, node)),
        Ty::Status | Ty::Value | Ty::Matcher(_) | Ty::Ordering(_) => true,
        Ty::Obj(_) | Ty::MapOf(_) => matches!(node.value, Value::Map(_)),
        Ty::List(_) => matches!(node.value, Value::Seq(_)),
        Ty::Schema => matches!(node.value, Value::Map(_)) || node.as_str().is_some(),
        Ty::Date => node.as_str().is_some_and(|text| Date::parse(text).is_some()),
        scalar => node.as_scalar().is_some_and(|value| scalar_accepts(scalar, value.kind)),
    }
}

fn scalar_accepts(ty: Ty, kind: ScalarKind) -> bool {
    match ty {
        Ty::Int => kind == ScalarKind::Int,
        Ty::Bool | Ty::False => kind == ScalarKind::Bool,
        Ty::Id | Ty::Ref | Ty::Cel | Ty::Enum(_) | Ty::TypeName(_) => kind == ScalarKind::String,
        _ => kind != ScalarKind::Null,
    }
}

const fn leaf_ty(ty: Ty) -> Option<LeafTy> {
    match ty {
        Ty::Template => Some(LeafTy::Template),
        Ty::Duration => Some(LeafTy::Duration),
        Ty::Size => Some(LeafTy::Size),
        Ty::Status => Some(LeafTy::Status),
        Ty::Matcher(unit) | Ty::Ordering(unit) => Some(LeafTy::Matcher(unit)),
        Ty::Cel => Some(LeafTy::Cel),
        Ty::Value => Some(LeafTy::Value),
        _ => None,
    }
}

/// What a written `node` is, in a message's words: "an integer", "a list".
pub const fn found(node: &Node) -> &'static str {
    match &node.value {
        Value::Scalar(scalar) => scalar.kind.name(),
        _ => node.kind_name(),
    }
}

/// V2302 for a word that is none of an `Either`'s, named with every alternative: `writeDefinitions`
/// takes `one of true, false, ask`, `http.retry.on` `an integer or one of connect, timeout`.
fn other_word(node: &Node, text: &str, alternatives: &[Ty]) -> Diagnostic {
    let words_of = |ty: &Ty| match ty {
        Ty::Bool => &["true", "false"][..],
        Ty::Enum(words) => *words,
        _ => &[],
    };
    let words: Vec<&str> = alternatives.iter().flat_map(words_of).copied().collect();
    let others = alternatives.iter().filter(|ty| words_of(ty).is_empty()).map(|ty| article(&ty.describe()));
    let expected: Vec<String> = others.chain([format!("one of {}", suggest::quoted(&words))]).collect();
    let message = format!("expected {}, found `{text}`", expected.join(" or "));
    let diagnostic = Diagnostic::new(Code::V2302, node.span, message).label("not a known value");
    if suggest::close(text, words.iter().copied()).is_empty() {
        return diagnostic;
    }
    suggest::hint(diagnostic, &Misspelling { word: text, span: node.span, known: &words })
}

/// The whole number `node` is written as, if it is one.
fn whole(node: &Node) -> Option<i64> {
    node.as_scalar().filter(|scalar| scalar.kind == ScalarKind::Int).and_then(|scalar| scalar.text.parse().ok())
}

/// V1004 for `entry`, a key of `shape` that is not known. A key the map already writes is never
/// the target of a fix: renaming into it would write it twice (D908).
fn unknown_key(entry: &Entry, (siblings, shape): (&[Entry], &'static Shape)) -> Diagnostic {
    let message = format!("unknown key `{}` in {}", entry.key, noun_of(shape.title));
    let diagnostic = Diagnostic::new(Code::V1004, entry.key_span, message).label("not a known key");
    let known: Vec<&str> = shape.all_keys().map(|key| key.name).collect();
    let mut hinted = suggest::hint(diagnostic, &Misspelling { word: &entry.key, span: entry.key_span, known: &known });
    let writes_a_sibling = |fix: &vc_diagnostics::Fix| {
        fix.edits.iter().any(|edit| siblings.iter().any(|sibling| sibling.key == edit.new_text))
    };
    let plural = shape.all_keys().find_map(|key| crate::shapes::plural_fix(entry, key));
    hinted.fixes = plural.map_or(hinted.fixes, |fix| vec![fix]);
    hinted.fixes.retain(|fix| !writes_a_sibling(fix));
    let far = suggest::close(&entry.key, known.iter().copied()).is_empty();
    if let Some(nested) = nested_help(shape, &entry.key).filter(|_| far) {
        hinted.help = vec![nested];
    }
    match crate::shapes::unknown_key_help(shape.title, &entry.key) {
        Some(help) => hinted.help(help),
        None => hinted,
    }
}

/// "`match` belongs under `body`", in place of the list of keys, when `key` is not close to a key
/// of `shape` but is a key of exactly one map that `shape` holds (`expect.match` for
/// `expect.body.match`).
fn nested_help(shape: &Shape, key: &str) -> Option<String> {
    let mut under = shape.all_keys().filter(|own| matches!(own.ty, Ty::Obj(inner) if inner().find(key).is_some()));
    let (Some(parent), None) = (under.next(), under.next()) else { return None };
    Some(format!("`{key}` belongs under `{0}`: write `{0}: {{{key}: …}}`", parent.name))
}

/// The key `name` missing from `node`, at its first key: V1005, or the code `shape` gives the
/// key. `subject` names what needs it, else `shape`'s title does; a key `shape` does not declare
/// gets a plain help.
pub fn missing_key(node: &Node, shape: &'static Shape, (name, subject): (&str, Option<&str>)) -> Diagnostic {
    let at = node.entries().first().map_or(node.span, |entry| entry.key_span);
    let key = shape.find(name);
    let subject = subject.map_or_else(|| noun_of(shape.title), str::to_owned);
    let help = key.map_or_else(|| format!("add `{name}`: {subject} cannot be sent without it"), add_key);
    let code = key.map_or(Code::V1005, |key| key.missing);
    Diagnostic::new(code, at, format!("{subject} needs `{name}`")).label(format!("`{name}` is missing")).help(help)
}

fn add_key(key: &Key) -> String {
    let written = key.example.map_or_else(|| key.name.to_owned(), |example| format!("{}: {example}", key.name));
    format!("add `{written}`: {}", lowered(key.doc))
}

/// `doc` read on after a colon: its first letter in lower case, unless it starts a word in capitals
/// (`JSON`).
fn lowered(doc: &str) -> String {
    let mut chars = doc.chars();
    let Some(first) = chars.next() else { return String::new() };
    if chars.next().is_some_and(char::is_uppercase) {
        return doc.to_owned();
    }
    first.to_lowercase().chain(doc.chars().skip(1)).collect()
}

/// "an api", "`expect.body`": the shape's noun (D941); a shape without one is a bug a test finds.
fn noun_of(title: &str) -> String {
    crate::shapes::noun(title).map_or_else(|| article(title), str::to_owned)
}

#[cfg(test)]
mod tests;
