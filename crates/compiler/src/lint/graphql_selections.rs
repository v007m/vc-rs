//! V3209: a check reads a `data` path the operation of the `graphql` api it checks does not select,
//! so the response never holds it (D347, D1865). The `expect.body.match` and `poll.until` paths of
//! the api and of every test, step and action that calls it are walked through what the operation
//! selects ([`Selection`]): a list index steps into a list, and a level the document leaves open
//! (a scalar, a fragment it does not define) is not checked below.

use vc_diagnostics::{Code, Diagnostic};
use vc_model::Segment;
use vc_parser::{Entry, GraphqlOperation, Node, ScalarKind, Selection};

use super::graphql::{self, Document};
use super::{Lint, LintCx};
use crate::link;
use crate::link::Source;

/// Reports every checked `data` path the called operation does not select.
pub struct GraphqlSelections;

impl Lint for GraphqlSelections {
    fn code(&self) -> Code {
        Code::V3209
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let documents = graphql::documents(cx);
        let mut found: Vec<Diagnostic> =
            documents.iter().flat_map(|document| checked(document, document.api)).collect();
        for source in &cx.project.sources {
            let called =
                calls(source).into_iter().filter_map(|call| Some((called(cx, &documents, (source, call))?, call)));
            found.extend(called.flat_map(|(document, call)| checked(document, call)));
        }
        found
    }
}

/// The document of the `graphql` api `call` calls, if it is one.
fn called<'d, 'c>(
    cx: &LintCx<'_, '_>,
    documents: &'d [Document<'c>],
    (source, call): (&Source<'_>, &Node),
) -> Option<&'d Document<'c>> {
    let item = cx.project.apis.get(&source.resolve(link::text(call, "call")?))?;
    documents.iter().find(|document| std::ptr::eq(document.api, item.node))
}

/// Every node of `source` with a `call`: its actions, and its tests that call an api.
fn calls<'n>(source: &Source<'n>) -> Vec<&'n Node> {
    let mut nodes = link::actions(source);
    nodes.extend(link::list(source.root, "tests").iter().filter(|test| test.get("call").is_some()));
    nodes
}

/// V3209 for each path `holder`'s `expect` and `poll.until` match that `document`'s operation does
/// not select.
fn checked(document: &Document<'_>, holder: &Node) -> Vec<Diagnostic> {
    let Some(operation) = document.picked() else { return Vec::new() };
    let until = holder.get("poll").and_then(|poll| poll.get("until"));
    let checks = [holder.get("expect"), until].into_iter().flatten();
    let matched = checks
        .flat_map(|check| check.get("body").and_then(|body| body.get("match")).map(Node::entries).unwrap_or_default());
    let needs = matched.filter(|entry| needs_value(&entry.value, MAX_NESTING));
    needs.filter_map(|entry| unselected(document, operation, entry)).collect()
}

/// How deep matchers are read for whether they need a value; deeper ones are taken not to.
const MAX_NESTING: usize = 32;

/// Whether the check `value` surely fails on a path the response does not hold: a literal, and
/// each matcher but `$exists: false`, `$not` of one that surely passes there, and the
/// compositions of those. Unknown matchers are taken not to, so only a check that cannot pass is
/// reported.
fn needs_value(value: &Node, left: usize) -> bool {
    let Some(left) = left.checked_sub(1) else { return false };
    let matchers: Vec<&Entry> = value.entries().iter().filter(|entry| entry.key.starts_with('$')).collect();
    if matchers.is_empty() {
        return true;
    }
    matchers.into_iter().any(|entry| {
        let key = entry.key.as_str();
        rule(key).map_or_else(|| VALUED.contains(&key), |rule| (rule.needs)(&entry.value, left))
    })
}

/// Whether the check `value` surely passes on a path the response does not hold.
fn passes_missing(value: &Node, left: usize) -> bool {
    let Some(left) = left.checked_sub(1) else { return false };
    let entries = value.entries();
    !entries.is_empty()
        && entries.iter().all(|entry| rule(&entry.key).is_some_and(|rule| (rule.passes)(&entry.value, left)))
}

/// How a matcher whose argument decides it fares on a missing path: whether, given its
/// argument, it surely fails there (`needs`) and surely passes there (`passes`).
struct Presence {
    name: &'static str,
    needs: fn(&Node, usize) -> bool,
    passes: fn(&Node, usize) -> bool,
}

/// `$exists`, `$not`, `$allOf` and `$anyOf`, the matchers that may pass on a missing path.
const PRESENCE: [Presence; 4] = [
    Presence { name: "$exists", needs: |arg, _| flag(arg) == Some(true), passes: |arg, _| flag(arg) == Some(false) },
    Presence { name: "$not", needs: passes_missing, passes: needs_value },
    Presence {
        name: "$allOf",
        needs: |arg, left| arg.items().iter().any(|item| needs_value(item, left)),
        passes: |arg, left| arg.items().iter().all(|item| passes_missing(item, left)),
    },
    Presence {
        name: "$anyOf",
        needs: |arg, left| arg.items().iter().all(|item| needs_value(item, left)),
        passes: |arg, left| arg.items().iter().any(|item| passes_missing(item, left)),
    },
];

/// The rule of the matcher `name`, when its argument decides how it fares on a missing path.
fn rule(name: &str) -> Option<&'static Presence> {
    PRESENCE.iter().find(|rule| rule.name == name)
}

/// The matchers that fail on a missing path whatever their argument.
const VALUED: [&str; 20] = [
    "$eq",
    "$ne",
    "$gt",
    "$gte",
    "$lt",
    "$lte",
    "$between",
    "$in",
    "$notIn",
    "$type",
    "$empty",
    "$length",
    "$contains",
    "$startsWith",
    "$endsWith",
    "$regex",
    "$format",
    "$every",
    "$some",
    "$none",
];

/// `value` as a `true` or `false` flag.
fn flag(value: &Node) -> Option<bool> {
    let scalar = value.as_scalar()?;
    (scalar.kind == ScalarKind::Bool).then(|| scalar.text.eq_ignore_ascii_case("true"))
}

/// V3209 at `entry` when its path reads into `data` past what `operation` selects.
fn unselected(document: &Document<'_>, operation: &GraphqlOperation, entry: &Entry) -> Option<Diagnostic> {
    let path = link::body_path(&entry.key);
    let (first, rest) = path.segments.split_first()?;
    if *first != Segment::Key("data".to_owned()) {
        return None;
    }
    let (at, level) = miss(&operation.selection, rest)?;
    let Segment::Key(key) = &rest[at] else { return None };
    let parent = dotted(&path.segments[..=at + 1]);
    let message = format!("the document does not select `{key}` under `{parent}`");
    let diagnostic = Diagnostic::new(Code::V3209, entry.key_span, message).label("not selected");
    let diagnostic = match document.spot(&operation.head) {
        Some(head) => diagnostic.secondary(head, "the operation"),
        None => diagnostic,
    };
    Some(diagnostic.help(help(operation, key, level)))
}

/// The index in `segments` of the first key `selection` does not select, with the level it is
/// missing from; `None` when every key is selected, or a level is open, or a key is no field name.
/// A list index, `[0]` or `.0`, steps into the list.
fn miss<'s>(selection: &'s Selection, segments: &[Segment]) -> Option<(usize, &'s Selection)> {
    let mut level = selection;
    for (at, segment) in segments.iter().enumerate() {
        let Segment::Key(key) = segment else { continue };
        if key.parse::<i64>().is_ok() {
            continue;
        }
        if level.open || !is_name(key) {
            return None;
        }
        match level.fields.get(key) {
            Some(inner) => level = inner,
            None => return Some((at, level)),
        }
    }
    None
}

/// Whether `key` may be a GraphQL response key: `[_A-Za-z][_0-9A-Za-z]*`.
fn is_name(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|rest| rest == '_' || rest.is_ascii_alphanumeric())
}

/// The path up to the key that is missing, without it: `data.user`, `data.users.0`.
fn dotted(segments: &[Segment]) -> String {
    let parts = segments.iter().take(segments.len().saturating_sub(1)).map(|segment| match segment {
        Segment::Key(key) => key.clone(),
        Segment::Index(index) => index.to_string(),
        Segment::All => "*".to_owned(),
    });
    parts.collect::<Vec<_>>().join(".")
}

/// What the operation selects where `key` is missing, and the close one when there is one.
fn help(operation: &GraphqlOperation, key: &str, level: &Selection) -> String {
    let named =
        operation.name.as_deref().map_or_else(|| "the operation".to_owned(), |name| format!("the operation `{name}`"));
    let selected: Vec<String> = level.fields.keys().map(|field| format!("`{field}`")).collect();
    let selects = format!("{named} selects {} there", selected.join(", "));
    let close = link::close_names(key, level.fields.keys().map(String::as_str)).first().copied();
    close.map_or_else(
        || format!("{selects}; add `{key}` to the document, or fix the path"),
        |close| format!("did you mean `{close}`? {selects}"),
    )
}

#[cfg(test)]
#[path = "graphql_selections_tests.rs"]
mod tests;
