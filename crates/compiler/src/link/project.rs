//! Every file the linker sees, with its file ID, its tree and its pieces in source order.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use vc_diagnostics::TextEdit;
use vc_model::{FileKind, Protocol, SourceFile, SourceFileId, SourceSpan, StringTable};
use vc_parser::{Entry, Node};

use super::protocol_keys::nested;
use crate::parts::Piece;
use crate::stage::FileUnit;
use crate::{PluginFormats, PluginScorers, PluginTypes};

/// The lifecycle blocks of a test file, in run order.
pub const FILE_BLOCKS: [&str; 4] = ["beforeAll", "beforeEach", "afterEach", "afterAll"];
/// The lifecycle blocks of the config.
pub const RUN_BLOCKS: [&str; 2] = ["beforeRun", "afterRun"];
/// The action lists of a test, in run order around its `call` or `steps`.
pub const TEST_BLOCKS: [&str; 3] = ["before", "steps", "after"];

/// One file with a tree.
pub struct Source<'a> {
    /// Its number.
    pub file: SourceFileId,
    /// Its project path.
    pub path: &'a str,
    /// Its text, for exact spans.
    pub text: &'a str,
    /// Its kind.
    pub kind: FileKind,
    /// Its tree.
    pub root: &'a Node,
    /// The file ID derived from its path; `None` for the config (D139).
    pub id: Option<String>,
    /// Whether the per-file stages found an error in it.
    pub broken: bool,
    pieces: Vec<(usize, usize, &'a Piece)>,
    /// Its [`actions`], found once: most link checks walk them.
    actions: Vec<&'a Node>,
    /// Its maps that write `scores`, found once for the score checks.
    scored: Vec<(&'a Node, bool)>,
}

impl<'a> Source<'a> {
    /// The source for a unit with a tree.
    pub fn new(file: SourceFileId, source: &'a SourceFile, unit: &'a FileUnit) -> Option<Self> {
        let (root, kind) = (unit.root.as_ref()?, unit.kind?);
        let mut pieces: Vec<_> =
            unit.parts.iter().map(|(span, piece)| (span.start.offset, span.end.offset, piece)).collect();
        pieces.sort_by_key(|(start, end, _)| (*start, *end));
        let id = (kind != FileKind::Config).then(|| file_id(source.path.as_str(), kind));
        let broken = unit.diagnostics.has_errors();
        let actions = declared_actions(kind, root);
        let scored = score_holders(kind, root, &actions);
        let path = source.path.as_str();
        Some(Self { file, path, text: &source.text, kind, root, id, broken, pieces, actions, scored })
    }

    /// The maps of the file that hold an `expect` and write `scores` in it or in their
    /// `poll.until`, in file order, each with whether it is an api.
    pub fn scored(&self) -> &[(&'a Node, bool)] {
        &self.scored
    }

    /// Every piece, with its byte range, in file order.
    pub fn placed_pieces(&self) -> impl Iterator<Item = (Range<usize>, &'a Piece)> + '_ {
        self.pieces.iter().map(|(start, end, piece)| (*start..*end, *piece))
    }

    /// The pieces inside `span`, minus those inside any of `holes`.
    pub fn pieces<'s>(&'s self, span: SourceSpan, holes: &'s [SourceSpan]) -> impl Iterator<Item = &'a Piece> + 's {
        let range = span.byte_range();
        let first = self.pieces.partition_point(|(start, ..)| *start < range.start);
        let outside = move |start: usize| !holes.iter().any(|hole| hole.byte_range().contains(&start));
        self.pieces[first..]
            .iter()
            .take_while(move |(start, ..)| *start < range.end)
            .filter(move |(start, end, _)| *end <= range.end && outside(*start))
            .map(|(.., piece)| *piece)
    }

    /// The piece compiled from `node`, if any.
    pub fn piece(&self, node: &Node) -> Option<&'a Piece> {
        let start = node.span.start.offset;
        let first = self.pieces.partition_point(|(at, ..)| *at < start);
        let mut found = self.pieces[first..].iter().take_while(|(at, ..)| *at == start);
        found.find(|(_, end, _)| *end == node.span.end.offset).map(|(.., piece)| *piece)
    }

    /// The full ID of the item `id` written in this file: `users#create`.
    pub fn full(&self, id: &str) -> String {
        format!("{}#{id}", self.id.as_deref().unwrap_or_default())
    }

    /// The full ID a reference written in this file names: a bare ID means this file's item.
    pub fn resolve(&self, written: &str) -> String {
        if written.contains('#') { written.to_owned() } else { self.full(written) }
    }

    /// The bytes of the text `word` starting at byte `offset`, if it is there.
    pub fn word_at(&self, offset: usize, word: &str) -> Option<Range<usize>> {
        let range = offset..offset + word.len();
        (self.text.get(range.clone())? == word).then_some(range)
    }
}

/// A file's ID from its path (D139, D142; see [`FileKind::file_id`]).
pub fn file_id(path: &str, kind: FileKind) -> String {
    kind.file_id(path)
}

/// An item that other files reference: an api or a test.
#[derive(Clone, Copy)]
pub struct Item<'a> {
    /// Index of its file in [`Project::sources`].
    pub source: usize,
    /// Its node.
    pub node: &'a Node,
}

/// Every file at once.
pub struct Project<'a> {
    /// The files with a tree, in path order.
    pub sources: Vec<Source<'a>>,
    /// The symbols the pieces point into.
    pub strings: &'a StringTable,
    /// Every api, by full ID.
    pub apis: HashMap<String, Item<'a>>,
    /// Every test, by full ID.
    pub tests: HashMap<String, Item<'a>>,
    /// The IDs of files the per-file stages could not read cleanly: references into them are
    /// not reported, since their items may be missing from the tables.
    pub unreadable: HashSet<String>,
    /// The api types the project's plugins add (D1165).
    pub plugin_types: Cow<'a, PluginTypes>,
    /// The scorers the project's scorer plugins add (D1399).
    pub plugin_scorers: Cow<'a, PluginScorers>,
    /// The response formats the project's format plugins add (D1431).
    pub plugin_formats: Cow<'a, PluginFormats>,
}

impl<'a> Project<'a> {
    /// Indexes `sources`; the first of two items with one full ID wins (the second is V2001).
    pub fn new(sources: Vec<Source<'a>>, strings: &'a StringTable, unreadable: HashSet<String>) -> Self {
        let (apis, tests, plugin_types) = (HashMap::new(), HashMap::new(), Cow::Owned(PluginTypes::new()));
        let (plugin_scorers, plugin_formats) = (Cow::Owned(PluginScorers::new()), Cow::Owned(PluginFormats::new()));
        let mut project =
            Self { sources, strings, apis, tests, unreadable, plugin_types, plugin_scorers, plugin_formats };
        for (index, source) in project.sources.iter().enumerate() {
            let table = match source.kind {
                FileKind::Api => (&mut project.apis, "apis"),
                FileKind::Test => (&mut project.tests, "tests"),
                FileKind::Config | FileKind::Load => continue,
            };
            for node in source.root.get(table.1).map(Node::items).unwrap_or_default() {
                let Some(id) = node.get("id").and_then(Node::as_str) else { continue };
                table.0.entry(source.full(id)).or_insert(Item { source: index, node });
            }
        }
        project
    }

    /// The project with the api types, scorers and response formats its plugins add.
    #[must_use]
    pub fn adding(self, (types, scorers, formats): (&'a PluginTypes, &'a PluginScorers, &'a PluginFormats)) -> Self {
        let (plugin_types, plugin_scorers) = (Cow::Borrowed(types), Cow::Borrowed(scorers));
        Self { plugin_types, plugin_scorers, plugin_formats: Cow::Borrowed(formats), ..self }
    }

    /// An api's `type` as [`protocol`] reads it, where a type a plugin adds is
    /// [`Protocol::Plugin`] (D1165).
    pub fn protocol(&self, root: &Node, api: &Node) -> Protocol {
        let added = |name: &str| self.plugin_types.contains_key(name).then_some(Protocol::Plugin);
        let typed = |node: &Node| text(node, "type").and_then(|name| Protocol::from_key(name).or_else(|| added(name)));
        typed(api).or_else(|| typed(root)).unwrap_or_default()
    }

    /// The config, if the project has one.
    pub fn config(&self) -> Option<&Source<'a>> {
        self.sources.iter().find(|source| source.kind == FileKind::Config)
    }

    /// The source of `item`.
    pub fn source(&self, item: Item<'a>) -> &Source<'a> {
        &self.sources[item.source]
    }
}

/// Every action a file declares: in its lifecycle blocks and in its tests' `before`, `steps`
/// and `after`, in file order.
pub fn actions<'n>(source: &Source<'n>) -> Vec<&'n Node> {
    source.actions.clone()
}

/// The [`actions`] of a file of `kind` whose tree is `root`.
fn declared_actions(kind: FileKind, root: &Node) -> Vec<&Node> {
    let blocks: &[&str] = match kind {
        FileKind::Test => &FILE_BLOCKS,
        FileKind::Config => &RUN_BLOCKS,
        FileKind::Api | FileKind::Load => &[],
    };
    let mut nodes: Vec<&Node> = blocks.iter().flat_map(|key| list(root, key)).collect();
    let tests = list(root, "tests").iter().filter(|_| kind == FileKind::Test);
    nodes.extend(tests.flat_map(|test| TEST_BLOCKS.iter().flat_map(|key| list(test, key))));
    nodes.sort_by_key(|node| node.span.start.offset);
    nodes
}

/// The maps of a file of `kind` whose tree is `root` that hold an `expect`, each with whether it
/// is an api: its apis, its tests and `actions` (nested `cache.verify` calls included) and its
/// tests' `defaults`. Only those that write `scores` in their `expect` or `poll.until` are kept.
fn score_holders<'n>(kind: FileKind, root: &'n Node, actions: &[&'n Node]) -> Vec<(&'n Node, bool)> {
    let of = |key, wanted| list(root, key).iter().filter(move |_| kind == wanted);
    let mut found: Vec<(&Node, bool)> = of("apis", FileKind::Api).map(|api| (api, true)).collect();
    let callers = of("tests", FileKind::Test).chain(actions.iter().copied()).flat_map(nested);
    found.extend(callers.map(|node| (node, false)));
    found.extend(of("tests", FileKind::Test).filter_map(|test| test.get("defaults")).map(|defaults| (defaults, false)));
    found.retain(|(holder, _)| writes_scores(holder));
    found
}

/// Whether `holder` writes `scores` in its `expect` or its `poll.until`.
fn writes_scores(holder: &Node) -> bool {
    let until = holder.get("poll").and_then(|poll| poll.get("until"));
    holder.get("expect").into_iter().chain(until).any(|checks| checks.get("scores").is_some())
}

/// The text of `key` in a map node.
pub fn text<'n>(node: &'n Node, key: &str) -> Option<&'n str> {
    node.get(key).and_then(|value| value.as_scalar()).map(|scalar| scalar.text.as_str())
}

/// The items of the list `key` in a map node.
pub fn list<'n>(node: &'n Node, key: &str) -> &'n [Node] {
    node.get(key).map(Node::items).unwrap_or_default()
}

/// The nodes of `key` in a map node that takes one text or a list of them: the text itself, or
/// the list's items.
pub fn one_or_more<'n>(node: &'n Node, key: &str) -> Vec<&'n Node> {
    match node.get(key) {
        Some(value) if value.as_scalar().is_some() => vec![value],
        Some(value) => value.items().iter().collect(),
        None => Vec::new(),
    }
}

/// The config's `schedules`, when `root` has any.
pub fn schedules(root: &Node) -> &[Node] {
    list(root, "schedules")
}

/// The config's `http.tls`, when `root` has one.
pub fn tls(root: &Node) -> Option<&Node> {
    root.get("http")?.get("tls")
}

/// The entries of the config's `http.tls.clients`.
pub fn tls_clients(root: &Node) -> &[Node] {
    tls(root).map(|tls| list(tls, "clients")).unwrap_or_default()
}

/// The spans of the given keys' values, as holes for [`Source::pieces`].
pub fn holes(node: &Node, keys: &[&str]) -> Vec<SourceSpan> {
    keys.iter().filter_map(|key| node.get(key)).map(|value| value.span).collect()
}

/// An api's `type`: its own, else its file's (`root`), else `http` (D342). A value that names no
/// type counts as unset, so it falls back the same way; the shape check reports one that is no
/// lowercase word, and the link one that no plugin adds (V2302).
pub fn protocol(root: &Node, api: &Node) -> Protocol {
    let typed = |node: &Node| text(node, "type").and_then(Protocol::from_key);
    typed(api).or_else(|| typed(root)).unwrap_or_default()
}

/// The lines `entry` is written on, newline included, when nothing else shares its first line.
pub fn whole_lines(text: &str, entry: &Entry) -> Option<Range<usize>> {
    let start = entry.key_span.start.offset;
    let line = text.get(..start)?.rfind('\n').map_or(0, |at| at + 1);
    if !text.get(line..start)?.trim().is_empty() {
        return None;
    }
    let end = entry.value.span.end.offset;
    let after = text.get(end..)?.find('\n').map_or(text.len(), |at| end + at + 1);
    Some(line..after)
}

/// The edit that writes `entry` (`type: sse`) as the first key of `node`, a block map in
/// `source`; a flow map gets none.
pub fn first_key(source: &Source<'_>, node: &Node, entry: &str) -> Option<TextEdit> {
    let start = node.entries().first()?.key_span.start.offset;
    let line = source.text.get(..start)?.rfind('\n').map_or(0, |at| at + 1);
    let before = source.text.get(line..start)?;
    let indent: String = before.chars().map(|_| ' ').collect();
    let block = !before.contains('{');
    block.then(|| TextEdit { file: source.file, range: start..start, new_text: format!("{entry}\n{indent}") })
}
