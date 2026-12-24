//! References between items: apis and tests (V2003); auths, profiles and client certificates
//! (V2002), including the profiles an `http.tls.clients` entry names; and the report formats
//! (V2302).

use std::collections::{HashMap, HashSet};

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::FileKind;
use vc_parser::Node;

use super::build::NO_CLIENT_CERT;
use super::project;
use super::project::{Item, Project, Source};
use super::token_sources::SOURCE_KEYS;
use crate::suggest;

/// The report files `reports.formats` names besides a reporter plugin's ID.
pub(super) const REPORT_FORMATS: [&str; 3] = ["ctrf", "junit", "html"];

/// At most this many names in a "did you mean one of" help.
const MAX_SUGGESTIONS: usize = 3;

/// Where the close IDs were found, which decides whether a single one is offered as a fix.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    /// Among the items of the file the reference names, or of a file close to it.
    InNamedFile,
    /// Among the items of every file, as the named file has none close: help only, since the
    /// fix would change which service is called.
    InAnyFile,
    /// By whole ID, as no file is close: offered only for a bare ID, which names no file.
    ByWholeId,
}

/// The IDs close to a reference, and where they were found.
struct Close<'t> {
    ids: Vec<&'t str>,
    found: Found,
}

impl Close<'_> {
    /// Whether a single close ID is offered as a fix for `written`; it is certain only for a
    /// case-only difference (D952).
    fn offers_fix(&self, written: &str) -> bool {
        match self.found {
            Found::InNamedFile => true,
            Found::InAnyFile => false,
            Found::ByWholeId => !written.contains('#'),
        }
    }
}

/// One kind of item a reference names.
struct Kind<'t, 'a> {
    /// `api` or `test`.
    name: &'static str,
    /// The items of that kind, by full ID.
    table: &'t HashMap<String, Item<'a>>,
}

/// Checks every reference in the project.
pub fn check(project: &Project<'_>, diagnostics: &mut Diagnostics) {
    let apis = Kind { name: "api", table: &project.apis };
    let tests = Kind { name: "test", table: &project.tests };
    let globals = Globals::of(project);
    for source in &project.sources {
        for node in callers(source) {
            let cleanup = node.get("cleanup").and_then(|cleanup| cleanup.get("call"));
            for (written, kind) in [(node.get("call"), &apis), (cleanup, &apis), (node.get("test"), &tests)] {
                let Some(written) = written else { continue };
                diagnostics.extend(item(project, (source, written), kind));
            }
            diagnostics.extend(globals.auth(node));
        }
        diagnostics.extend(globals.auth(source.root));
        for profile in project::list(source.root, "profiles").iter().filter(|_| source.kind != FileKind::Config) {
            diagnostics.extend(profile.get("profile").and_then(|id| globals.profile(id)));
        }
    }
    diagnostics.extend(project.config().map(|config| in_config(config.root, &globals)).unwrap_or_default());
}

/// V2003 for `node`, written in `source`, when it names no api.
pub(super) fn api(project: &Project<'_>, (source, node): (&Source<'_>, &Node)) -> Option<Diagnostic> {
    item(project, (source, node), &Kind { name: "api", table: &project.apis })
}

/// The config's references: each auth's `clientCert`, the profiles of each client certificate,
/// schedule and alert, and `reports.formats`.
fn in_config(root: &Node, globals: &Globals<'_>) -> Vec<Diagnostic> {
    let mut diagnostics: Vec<Diagnostic> =
        project::list(root, "auth").iter().filter_map(|auth| globals.client_cert(auth)).collect();
    diagnostics.extend(project::list(root, "auth").iter().filter_map(|auth| globals.auth_plugin(auth)));
    let sources = project::list(root, "auth").iter().flat_map(|auth| SOURCE_KEYS.map(|key| (auth, key)));
    diagnostics.extend(sources.filter_map(|(auth, key)| globals.auth_at(auth, key)));
    let clients = project::tls_clients(root).iter().flat_map(|client| project::one_or_more(client, "profiles"));
    let schedules = project::schedules(root).iter().flat_map(|schedule| project::one_or_more(schedule, "profiles"));
    let alerts = project::list(root, "alerts").iter().flat_map(|alert| project::one_or_more(alert, "profiles"));
    diagnostics.extend(clients.chain(schedules).chain(alerts).filter_map(|profile| globals.profile(profile)));
    if let Some(reports) = root.get("reports") {
        diagnostics.extend(project::list(reports, "formats").iter().filter_map(|name| globals.format(name)));
    }
    diagnostics
}

/// Every node that may hold `call`, `test`, `cleanup` or `auth`: actions, tests, apis and load
/// mix entries.
pub(super) fn callers<'a>(source: &Source<'a>) -> Vec<&'a Node> {
    let mut nodes = project::actions(source);
    nodes.extend(["tests", "apis", "mix"].iter().flat_map(|key| project::list(source.root, key)));
    nodes
}

/// V2003 for a reference to an api or test that does not exist.
fn item(project: &Project<'_>, (source, node): (&Source<'_>, &Node), kind: &Kind<'_, '_>) -> Option<Diagnostic> {
    let written = node.as_scalar()?.text.as_str();
    let full = source.resolve(written);
    let file = full.split('#').next().unwrap_or_default();
    if kind.table.contains_key(&full) || project.unreadable.contains(file) {
        return None;
    }
    let message = format!("unknown {} `{full}`", kind.name);
    let diagnostic = Diagnostic::new(Code::V2003, node.span, message).label(format!("no {} has this ID", kind.name));
    if let Some(dotted) = dotted(kind, written).filter(|_| node.span.byte_range().len() == written.len()) {
        let help = format!("another file's item is `fileId#id`: write `{dotted}`");
        let fix = Fix::certain(format!("Write `{dotted}`"), vec![TextEdit::replace(node.span, dotted.as_str())]);
        return Some(diagnostic.help(help).fix(fix));
    }
    Some(hint(diagnostic, (source, node, written), &close(source, &full, kind)))
}

/// `file#item` for a `file.item` that names an item of that file: an ID is never dotted, so the
/// last dot can only be the `#` written wrong.
fn dotted(kind: &Kind<'_, '_>, written: &str) -> Option<String> {
    let (file, item) = written.rsplit_once('.').filter(|_| !written.contains('#'))?;
    let full = format!("{file}#{item}");
    kind.table.contains_key(&full).then_some(full)
}

/// The IDs close to `full`, those in the same file first.
fn close<'t>(source: &Source<'_>, full: &str, kind: &Kind<'t, '_>) -> Close<'t> {
    let mut ids: Vec<&'t str> = kind.table.keys().map(String::as_str).collect();
    ids.sort_unstable();
    let mut close = nearest(full, &ids);
    let same = source.full("");
    close.ids.sort_by_key(|id| !id.starts_with(&same));
    close.ids.truncate(MAX_SUGGESTIONS);
    close
}

/// The `ids` close to `full`. The file ID and the item's own ID are measured apart, so a shared
/// or misspelt file ID cannot make an unrelated item look close: the items of the file `full`
/// names, or else of the files close to it, are compared by their own ID. When none of those is
/// close, the items of every file are, so an item moved to another file is still found. Only
/// when no file is close (a bare ID resolved to the wrong file) are whole IDs compared.
fn nearest<'t>(full: &str, ids: &[&'t str]) -> Close<'t> {
    let (file, item) = full.split_once('#').unwrap_or_default();
    let files = near_files(file, ids);
    let in_files = own_ids(ids, |own_file| files.contains(&own_file));
    if in_files.is_empty() {
        return Close { ids: suggest::close(full, ids.iter().copied()), found: Found::ByWholeId };
    }
    let found = by_own_id(item, &in_files);
    if found.is_empty() {
        return Close { ids: by_own_id(item, &own_ids(ids, |_| true)), found: Found::InAnyFile };
    }
    Close { ids: found, found: Found::InNamedFile }
}

/// Each of the `ids` whose file is kept, as its own ID and its full ID.
fn own_ids<'t>(ids: &[&'t str], keep: impl Fn(&str) -> bool) -> Vec<(&'t str, &'t str)> {
    let split = |id: &&'t str| id.split_once('#').filter(|(file, _)| keep(file)).map(|(_, own)| (own, *id));
    ids.iter().filter_map(split).collect()
}

/// The full IDs whose own ID is close to `item`, nearest first.
fn by_own_id<'t>(item: &str, pairs: &[(&'t str, &'t str)]) -> Vec<&'t str> {
    let mut found: Vec<&'t str> = Vec::new();
    for close in suggest::close(item, pairs.iter().map(|(own, _)| *own)) {
        for (own, id) in pairs {
            if *own == close && !found.contains(id) {
                found.push(id);
            }
        }
    }
    found
}

/// `file` itself when an ID lives in it, else the file IDs close to it.
fn near_files<'t>(file: &str, ids: &[&'t str]) -> Vec<&'t str> {
    let mut files: Vec<&'t str> = ids.iter().filter_map(|id| id.split_once('#').map(|(own, _)| own)).collect();
    files.sort_unstable();
    files.dedup();
    if let Some(own) = files.iter().copied().find(|own| *own == file) {
        return vec![own];
    }
    suggest::close(file, files)
}

/// The help, and a fix when exactly one ID is close: certain only for the same ID in another
/// case, a suggestion otherwise (D952).
fn hint(diagnostic: Diagnostic, (source, node, written): (&Source<'_>, &Node, &str), close: &Close<'_>) -> Diagnostic {
    let [one] = close.ids.as_slice() else {
        if close.ids.is_empty() {
            return diagnostic.help("check the file ID and the item's `id`; another file's item is `fileId#id`");
        }
        return diagnostic.help(format!("did you mean one of {}?", suggest::quoted(&close.ids)));
    };
    let diagnostic = diagnostic.help(format!("did you mean `{one}`?"));
    if !close.offers_fix(written) || node.span.byte_range().len() != written.len() {
        return diagnostic;
    }
    let short = one.strip_prefix(&source.full("")).filter(|_| !written.contains('#'));
    let text = short.unwrap_or(one);
    let certain = one.eq_ignore_ascii_case(&source.resolve(written));
    diagnostic.fix(suggest::fix(format!("Write `{text}`"), vec![TextEdit::replace(node.span, text)], certain))
}

/// The config's auth, profile, plugin and client certificate IDs.
struct Globals<'a> {
    auth: HashSet<&'a str>,
    clients: HashSet<&'a str>,
    profiles: HashSet<&'a str>,
    plugins: HashSet<&'a str>,
    /// Whether the config could be read; without it nothing is reported.
    known: bool,
}

impl<'a> Globals<'a> {
    fn of(project: &Project<'a>) -> Self {
        let config = project.config().filter(|config| !config.broken);
        let root = config.map(|config| config.root);
        let ids = |items: &'a [Node]| -> HashSet<&'a str> {
            items.iter().filter_map(|item| item.get("id")?.as_scalar()).map(|id| id.text.as_str()).collect()
        };
        let list = |key: &str| ids(root.map(|root| project::list(root, key)).unwrap_or_default());
        Self {
            auth: list("auth"),
            clients: ids(root.map(project::tls_clients).unwrap_or_default()),
            profiles: list("profiles"),
            plugins: list("plugins"),
            known: config.is_some(),
        }
    }

    /// V2002 for an auth's `clientCert` naming no `http.tls.clients` entry; `none` sends none.
    fn client_cert(&self, auth: &Node) -> Option<Diagnostic> {
        let id = auth.get("clientCert")?;
        (id.as_str()? != NO_CLIENT_CERT).then_some(())?;
        self.unknown(id, &self.clients, "client certificate")
    }

    /// V2002 for a `type: plugin` auth whose `plugin:` the config's `plugins` does not list.
    fn auth_plugin(&self, auth: &Node) -> Option<Diagnostic> {
        (auth.get("type")?.as_str()? == "plugin").then_some(())?;
        let node = auth.get("plugin")?;
        let name = node.as_scalar()?.text.as_str();
        if !self.known || self.plugins.contains(name) {
            return None;
        }
        let message = format!("no plugin `{name}` is listed in `plugins`");
        let diagnostic = Diagnostic::new(Code::V2002, node.span, message).label("the config lists no such plugin");
        let mut names: Vec<&str> = self.plugins.iter().copied().collect();
        names.sort_unstable();
        if names.is_empty() {
            return Some(diagnostic.help("list the plugin in `plugins` in the config first"));
        }
        Some(suggest::hint(diagnostic, &suggest::Misspelling { word: name, span: node.span, known: &names }))
    }

    /// V2002 for an `auth` naming no auth; `none` turns auth off.
    fn auth(&self, node: &Node) -> Option<Diagnostic> {
        self.auth_at(node, "auth")
    }

    /// V2002 for the auth `key` names, written as `auth` is, naming no auth (D1544).
    fn auth_at(&self, node: &Node, key: &str) -> Option<Diagnostic> {
        let auth = node.get(key)?;
        let id = auth.get("use").unwrap_or(auth);
        let name = id.as_scalar()?.text.as_str();
        (name != "none").then_some(())?;
        self.unknown(id, &self.auth, "auth")
    }

    /// V2002 for a file's or a client certificate's `profiles` entry naming no profile.
    fn profile(&self, id: &Node) -> Option<Diagnostic> {
        self.unknown(id, &self.profiles, "profile")
    }

    /// V2302 for a `reports.formats` name that is neither a report format nor a plugin's ID. A
    /// close plugin ID is offered, but the choices listed are the built-in formats only: the
    /// compiler cannot tell a reporter plugin from one of another kind.
    fn format(&self, node: &Node) -> Option<Diagnostic> {
        let name = node.as_scalar()?.text.as_str();
        if !self.known || REPORT_FORMATS.contains(&name) || self.plugins.contains(name) {
            return None;
        }
        let message =
            format!("expected one of {} or a reporter plugin's ID, found `{name}`", suggest::quoted(&REPORT_FORMATS));
        let diagnostic = Diagnostic::new(Code::V2302, node.span, message).label("not a report format or plugin");
        let mut plugins: Vec<&str> = self.plugins.iter().copied().collect();
        plugins.sort_unstable();
        let all = [REPORT_FORMATS.as_slice(), &plugins].concat();
        let known: &[&str] = if suggest::close(name, all.iter().copied()).is_empty() { &REPORT_FORMATS } else { &all };
        Some(suggest::hint(diagnostic, &suggest::Misspelling { word: name, span: node.span, known }))
    }

    fn unknown(&self, node: &Node, known: &HashSet<&str>, kind: &str) -> Option<Diagnostic> {
        let name = node.as_scalar()?.text.as_str();
        if !self.known || known.contains(name) {
            return None;
        }
        let message = format!("unknown {kind} `{name}`");
        let diagnostic =
            Diagnostic::new(Code::V2002, node.span, message).label(format!("the config has no such {kind}"));
        let mut names: Vec<&str> = known.iter().copied().collect();
        names.sort_unstable();
        if names.is_empty() {
            return Some(diagnostic.help(format!("the config defines no {kind}; add one there first")));
        }
        let misspelling = suggest::Misspelling { word: name, span: node.span, known: &names };
        Some(suggest::hint(diagnostic, &misspelling))
    }
}
