//! `expect` blocks as checks, and the merge of the levels a call inherits (D123).

use vc_model::{Check, CheckKind, Expect, Matcher, Origin, Part, Path, Segment, SourceSpan, Template, TemplateValue};
use vc_parser::Node;

use super::read;
use super::scores;
use crate::link::body_schema;
use crate::link::project;
use crate::link::project::Source;
use crate::parts::Piece;
use crate::{PluginScorers, shapes};

/// The checks one level of `source` writes, each naming `origin`; a score names one of `scorers`
/// when no built-in scorer is its.
pub fn read((source, scorers): (&Source<'_>, &PluginScorers), node: Option<&Node>, origin: Origin) -> Expect {
    let Some(node) = node else { return Expect::default() };
    let mut reader = Reader { source, scorers, origin, checks: Vec::new() };
    reader.matcher(CheckKind::Status, node.get("status"), None);
    reader.matcher(CheckKind::StatusMessage, node.get("statusMessage"), None);
    reader.keyed(CheckKind::Header, node.get("headers"), lowercased);
    reader.keyed(CheckKind::Trailer, node.get("trailers"), lowercased);
    let body = node.get("body");
    reader.schema(body.and_then(|body| body.get("schema")));
    reader.keyed(CheckKind::Match, body.and_then(|body| body.get("match")), path);
    reader.equals(body.and_then(|body| body.get("equals")));
    reader.matcher(CheckKind::Size, body.and_then(|body| body.get("size")), None);
    reader.keyed(CheckKind::Timing, node.get("timing"), |phase| Path { segments: vec![key(phase)] });
    reader.cel(node.get("cel"));
    reader.scores(node.get("scores"));
    reader.custom(node.get("custom"));
    reader.matcher(CheckKind::Errors, node.get("errors"), None);
    reader.keyed(CheckKind::Error, node.get("error"), path);
    reader.matcher(CheckKind::Messages, node.get("messages"), None);
    reader.keyed(CheckKind::Ai, node.get("ai"), path);
    reader.keyed(CheckKind::Rate, node.get("rate"), |metric| Path { segments: vec![key(metric)] });
    for (kind, key) in [(CheckKind::ExitCode, "exitCode"), (CheckKind::Stdout, "stdout"), (CheckKind::Stderr, "stderr")]
    {
        reader.matcher(kind, node.get(key), None);
    }
    Expect { checks: reader.checks, replace: read::flag(shapes::expect(), node, "replace") }
}

/// Merges `levels`, least specific first: a check replaces an earlier one with the same kind and
/// target (a CEL check's or a score's target is its label, D858, D1192); custom checks append; a level with `replace: true` drops what came before.
pub fn merge(levels: &[&Expect]) -> Expect {
    let mut checks: Vec<Check> = Vec::new();
    for level in levels {
        if level.replace {
            checks.clear();
        }
        for check in &level.checks {
            let appends = check.kind == CheckKind::Custom;
            let same = |old: &Check| old.kind == check.kind && old.target == check.target;
            match checks.iter_mut().find(|old| !appends && same(old)) {
                Some(old) => *old = check.clone(),
                None => checks.push(check.clone()),
            }
        }
    }
    Expect { checks, replace: false }
}

struct Reader<'s, 'a> {
    source: &'s Source<'a>,
    scorers: &'s PluginScorers,
    origin: Origin,
    checks: Vec<Check>,
}

impl Reader<'_, '_> {
    fn push(&mut self, (kind, target): (CheckKind, Option<Path>), matcher: Matcher, span: SourceSpan) {
        self.checks.push(Check { kind, target, matcher, origin: self.origin, span });
    }

    fn matcher(&mut self, kind: CheckKind, node: Option<&Node>, target: Option<Path>) {
        let Some(node) = node else { return };
        if let Some(Piece::Matcher(matcher)) = self.source.piece(node) {
            self.push((kind, target), matcher.clone(), node.span);
        }
    }

    fn keyed(&mut self, kind: CheckKind, node: Option<&Node>, target: fn(&str) -> Path) {
        for entry in node.map(Node::entries).unwrap_or_default() {
            self.matcher(kind, Some(&entry.value), Some(target(&entry.key)));
        }
    }

    /// A JSON Schema check, naming its schema by its key in the program (D201).
    fn schema(&mut self, node: Option<&Node>) {
        let Some(node) = node else { return };
        let key = TemplateValue::String(Template { parts: vec![Part::Literal(body_schema::key(self.source, node))] });
        self.push((CheckKind::Schema, None), Matcher::Equals(key), node.span);
    }

    fn equals(&mut self, node: Option<&Node>) {
        let Some(node) = node else { return };
        if let Some(value) = read::value(self.source, node) {
            self.push((CheckKind::Equals, None), Matcher::Equals(value), node.span);
        }
    }

    /// A CEL check by label; it holds when the expression is true.
    fn cel(&mut self, node: Option<&Node>) {
        for entry in node.map(Node::entries).unwrap_or_default() {
            if let Some(Piece::Cel(cel)) = self.source.piece(&entry.value) {
                let target = Some(Path { segments: vec![key(&entry.key)] });
                self.push((CheckKind::Cel, target), Matcher::Equals(TemplateValue::Cel(cel.clone())), entry.value.span);
            }
        }
    }

    /// A score by label (D1192).
    fn scores(&mut self, node: Option<&Node>) {
        for (label, matcher, span) in scores::read((self.source, self.scorers), node) {
            self.push((CheckKind::Score, Some(Path { segments: vec![key(&label)] })), matcher, span);
        }
    }

    /// A script check, by `path#export`; it holds when the script passes.
    fn custom(&mut self, node: Option<&Node>) {
        for item in node.map(Node::items).unwrap_or_default() {
            let Some(script) = project::text(item, "script") else { continue };
            let hook = read::hook(self.source, script);
            let target = Some(Path { segments: vec![key(&hook.to_string())] });
            self.push((CheckKind::Custom, target), Matcher::Equals(TemplateValue::Bool(true)), item.span);
        }
    }
}

/// The header or trailer `name` as the response holds it: lower case.
fn lowercased(name: &str) -> Path {
    Path { segments: vec![key(&name.to_lowercase())] }
}

fn key(name: &str) -> Segment {
    Segment::Key(name.to_owned())
}

/// A body path as written under `match`: dotted keys, `[n]`, `[*]` and quoted keys.
pub fn path(text: &str) -> Path {
    let mut segments = Vec::new();
    let mut rest = root_free(text);
    while !rest.is_empty() {
        let (segment, after) = rest.strip_prefix('[').map_or_else(|| plain(rest), bracket);
        segments.extend(segment);
        rest = after.strip_prefix('.').unwrap_or(after);
    }
    Path { segments }
}

/// `text` without a `JSONPath` root: `$` is the body itself, and `$.a` and `$[0]` are `a` and `[0]` (D860).
pub fn root_free(text: &str) -> &str {
    match text.strip_prefix('$') {
        Some(rest) if rest.is_empty() || rest.starts_with(['.', '[']) => rest,
        _ => text,
    }
}

fn plain(text: &str) -> (Option<Segment>, &str) {
    let end = text.find(['.', '[']).unwrap_or(text.len());
    let name = &text[..end];
    ((!name.is_empty()).then(|| key(name)), &text[end..])
}

fn bracket(text: &str) -> (Option<Segment>, &str) {
    if let Some((name, rest)) = quoted(text) {
        return (Some(key(name)), rest);
    }
    let Some(end) = text.find(']') else { return (Some(key(text)), "") };
    let inner = &text[..end];
    let quoted = ['\'', '"'].iter().find_map(|quote| inner.strip_prefix(*quote)?.strip_suffix(*quote));
    let segment = match (inner, quoted) {
        (_, Some(name)) => key(name),
        ("*", None) => Segment::All,
        _ => inner.parse().map_or_else(|_| key(inner), Segment::Index),
    };
    (Some(segment), &text[end + 1..])
}

/// A quoted key and the text after its `]`: the key ends at its closing quote, so it may hold `]`.
fn quoted(text: &str) -> Option<(&str, &str)> {
    let quote = text.chars().next().filter(|first| matches!(first, '\'' | '"'))?;
    let inner = &text[1..];
    let end = inner.find(quote)?;
    Some((&inner[..end], inner[end + 1..].strip_prefix(']')?))
}

/// The checks under `until`, for `poll`.
pub fn until(source: &Source<'_>, node: &Node, origin: Origin) -> Expect {
    read((source, &PluginScorers::new()), node.get("until"), origin)
}

#[cfg(test)]
mod tests {
    use vc_model::{
        Check, CheckKind, Expect, Matcher, Origin, Path, Pos, Segment, SourceFileId, SourceSpan, TemplateValue, TestId,
    };

    use super::super::expect_status::save_on;
    use super::{merge, path, read};
    use crate::link::project::{self, Source};
    use vc_parser::Node;

    fn check(kind: CheckKind, target: &str, line: u32) -> Check {
        let at = Pos::new(line, 1, 0);
        let target = (!target.is_empty()).then(|| path(target));
        let origin = Origin::Test(TestId::new(vc_model::StringTable::new().intern("t").unwrap()));
        let matcher = Matcher::Equals(TemplateValue::Null);
        Check { kind, target, matcher, origin, span: SourceSpan::new(SourceFileId::new(0), at, at) }
    }

    fn lines(expect: &Expect) -> Vec<u32> {
        expect.checks.iter().map(|check| check.span.start.line).collect()
    }

    #[test]
    fn a_later_level_replaces_the_same_kind_and_target_in_place() {
        let api =
            Expect { checks: vec![check(CheckKind::Status, "", 1), check(CheckKind::Match, "a", 2)], replace: false };
        let test = Expect { checks: vec![check(CheckKind::Match, "b", 3)], replace: false };
        let step =
            Expect { checks: vec![check(CheckKind::Status, "", 4), check(CheckKind::Match, "a", 5)], replace: false };
        assert_eq!(lines(&merge(&[&api, &test, &step])), [4, 5, 3]);
    }

    #[test]
    fn custom_checks_append_and_a_cel_label_replaces_the_same_label() {
        let api =
            Expect { checks: vec![check(CheckKind::Cel, "x", 1), check(CheckKind::Custom, "f#g", 2)], replace: false };
        let step =
            Expect { checks: vec![check(CheckKind::Cel, "x", 3), check(CheckKind::Custom, "f#g", 4)], replace: false };
        assert_eq!(lines(&merge(&[&api, &step])), [3, 2, 4], "D858: the step's `cel` label x replaces the api's");
    }

    #[test]
    fn replace_drops_the_inherited_checks() {
        let api = Expect { checks: vec![check(CheckKind::Status, "", 1)], replace: false };
        let step = Expect { checks: vec![check(CheckKind::Size, "", 2)], replace: true };
        let merged = merge(&[&api, &step]);
        assert_eq!(lines(&merged), [2]);
        assert!(!merged.replace);
    }

    /// What `built` makes of the first api's `expect` in `apis`, with the file's diagnostic codes.
    fn first_api<T>(apis: &str, built: impl FnOnce(&Source<'_>, &Node, Expect) -> T) -> (T, Vec<vc_diagnostics::Code>) {
        let path = vc_model::SourcePath::new("services/users/users.api.yaml").unwrap();
        let file = vc_model::SourceFile { path, text: apis.to_owned(), hash: vc_model::ContentHash::new([0; 32]) };
        let (tools, mut strings) = (crate::parts::Tools::new(), vc_model::StringTable::new());
        let unit = crate::stage::unit(SourceFileId::new(0), &file, (&tools, &mut strings));
        let source = Source::new(SourceFileId::new(0), &file, &unit).unwrap();
        let api = &project::list(source.root, "apis")[0];
        let origin = Origin::Test(TestId::new(strings.intern("t").unwrap()));
        let expect = read((&source, &crate::PluginScorers::new()), api.get("expect"), origin);
        (built(&source, api, expect), unit.diagnostics.iter().map(|found| found.code).collect())
    }

    /// The checks the first api's `expect` in `apis` reads, with the file's diagnostic codes.
    fn api_checks(apis: &str) -> (Vec<CheckKind>, Vec<vc_diagnostics::Code>) {
        first_api(apis, |_, _, expect| expect.checks.iter().map(|check| check.kind).collect())
    }

    #[test]
    fn only_a_save_on_that_compiled_is_written_so_null_or_junk_is_v2303_and_not_written() {
        let apis = |written: &str| {
            format!("type: graphql\napis:\n  - id: get\n    saveOn: {written}\n    expect: {{status: 201}}\n")
        };
        let saved = |written: &str| {
            first_api(&apis(written), |source, api, _| {
                save_on(source, api.get("saveOn"), vc_model::StatusPattern::Class(2))
            })
        };
        let status = |code| Matcher::Status(vec![vc_model::StatusPattern::Code(code)]);
        let success = Matcher::Status(vec![vc_model::StatusPattern::Class(2)]);
        assert_eq!(saved("200"), ((status(200), true), vec![]));
        for junk in ["null", "junk"] {
            assert_eq!(
                saved(junk),
                ((success.clone(), false), vec![vc_diagnostics::Code::V2303]),
                "{junk}: D345, D856"
            );
        }
    }

    #[test]
    fn errors_are_a_list_or_a_matcher_and_another_word_is_none_since_the_shape_reported_it() {
        let apis = |written: &str| format!("type: graphql\napis:\n  - id: get\n    expect:\n      errors: {written}\n");
        assert_eq!(api_checks(&apis("[]")), (vec![CheckKind::Errors], vec![]));
        assert_eq!(api_checks(&apis("{$empty: false}")), (vec![CheckKind::Errors], vec![]));
        assert_eq!(api_checks(&apis("FORBIDDEN")), (vec![], vec![vc_diagnostics::Code::V2306]));
    }

    #[test]
    fn size_status_message_and_trailers_are_read_as_checks() {
        let apis = "type: grpc\napis:\n  - id: get\n    expect:\n      body: {size: {$lt: 1kb}}\n      \
                    statusMessage: {$contains: nope}\n      trailers: {X-Id: {$exists: true}}\n";
        let (found, codes) = first_api(apis, |_, _, expect| {
            expect.checks.iter().map(|check| (check.kind, check.target.clone())).collect::<Vec<_>>()
        });
        assert_eq!(codes, vec![]);
        let trailer = Some(Path { segments: vec![Segment::Key("x-id".to_owned())] });
        assert_eq!(
            found,
            [(CheckKind::StatusMessage, None), (CheckKind::Trailer, trailer), (CheckKind::Size, None)],
            "a trailer name is lower case, as a header's"
        );
    }

    #[test]
    fn reads_body_paths() {
        let segments = |text: &str| path(text).segments;
        let key = |name: &str| Segment::Key(name.to_owned());
        assert_eq!(segments("items[*].price"), [key("items"), Segment::All, key("price")]);
        assert_eq!(segments("a[-1]['x.y'][\"z\"]"), [key("a"), Segment::Index(-1), key("x.y"), key("z")]);
        assert_eq!(segments("a[b].c"), [key("a"), key("b"), key("c")]);
        assert_eq!(segments("a..b[open"), [key("a"), key("b"), key("open")]);
        assert_eq!(path(""), Path { segments: vec![] });
    }

    #[test]
    fn a_json_path_root_is_the_body_itself() {
        let segments = |text: &str| path(text).segments;
        let key = |name: &str| Segment::Key(name.to_owned());
        assert_eq!(segments("$"), []);
        assert_eq!(segments("$.data.id"), [key("data"), key("id")]);
        assert_eq!(segments("$[0].id"), [Segment::Index(0), key("id")]);
        assert_eq!(segments("$id"), [key("$id")], "only a lone `$` before `.` or `[` is the root");
    }

    #[test]
    fn a_quoted_key_ends_at_its_closing_quote_so_it_may_hold_a_bracket() {
        let segments = |text: &str| path(text).segments;
        let key = |name: &str| Segment::Key(name.to_owned());
        assert_eq!(segments("a[\"b\"].c"), [key("a"), key("b"), key("c")]);
        assert_eq!(segments("[\"d]\"]['e]]'].f"), [key("d]"), key("e]]"), key("f")]);
        assert_eq!(segments("['say \"hi\"'][\"\"]"), [key("say \"hi\""), key("")]);
        assert_eq!(segments("[\"x\" ]"), [key("\"x\" ")], "a quote not closed before `]` is the old reading");
        assert_eq!(segments("[\"a\"b\"]"), [key("a\"b")]);
    }

    #[test]
    fn an_error_path_as_dotted_reads_back_as_the_same_body_path() {
        let key = |name: &str| Segment::Key(name.to_owned());
        let keys = ["users", "first name", "*", "", "d]", "a.b", "c[1]", "say \"hi\"", "it's", "1", "-1", "_x9"];
        for name in keys {
            let written = [key(name), Segment::Index(2), key(name), Segment::Index(-1), Segment::All, key("z")];
            let text = vc_template::dotted(&written);
            assert_eq!(path(&text).segments, written, "{name:?} as {text}");
        }
    }
}
