//! `vc new api`: an api appended to the api file its ID derives from, its path parameters
//! written as vars; from a full URL, the origin becomes a base-URL var in the config (D177).

use serde_json::Value;
use vc_compiler::camel_id;
use vc_model::{FileKind, SourceFile, SourceFileId};
use vc_parser::{Node, ScalarKind, write_text};

use crate::authoring::{Authoring, Opened, refused};
use crate::create::{DOCS, NewItem, checked, sentence};
use crate::create_vars::vars_set;
use crate::edit::{FileChange, internal};
use crate::edit_pointers::scalar;
use crate::staged::Edited;
use crate::{Added, Engine, EngineError};

/// What `vc new api` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct NewApi {
    /// The api's full ID: `users#deactivate`.
    pub id: String,
    /// The HTTP method; GET when none.
    pub method: Option<String>,
    /// The path, `{name}` for each parameter: `/users/{id}/deactivate`.
    pub path: Option<String>,
    /// A full URL instead of a path: `https://api.example.com/users?q=ann`.
    pub url: Option<String>,
}

/// The base URL a new api file from `--path` gets when the config has no var for it.
pub const LOCAL: &str = "http://localhost";

/// Where an api sends its request: the origin (empty for a bare path), path and query.
#[derive(Debug, PartialEq, Eq)]
struct Target<'u> {
    origin: &'u str,
    path: &'u str,
    query: Vec<(&'u str, &'u str)>,
}

impl Engine {
    /// The change that appends an api to the api file its ID derives from, creating that file
    /// when there is none. A `--url` origin becomes a config var ending in `Url`, reused when one
    /// already holds it, and the new file's `baseUrl`.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] for an ID that breaks a convention (with the one it suggests), an
    /// ID the file already has, neither or both of a path and a URL, a URL that is not a full
    /// one, an existing file with another base URL, or a change the guard refuses.
    pub fn new_api(&self, request: &NewApi) -> Result<Added, EngineError> {
        let named = checked(&request.id)?;
        let target = target(request)?;
        let project = self.authoring()?;
        let fresh = target.origin.is_empty() && project.find(FileKind::Api, named.file).is_none();
        let (root, also, note) = match target.origin {
            "" if fresh => local_base(&project, named.file)?,
            "" => (String::new(), Vec::new(), None),
            origin => based(&project, named.file, origin).map(|(root, also)| (root, also, None))?,
        };
        let method = request.method.as_deref().unwrap_or("GET").to_ascii_uppercase();
        let yaml = api_yaml(named.item.unwrap_or_default(), &method, &target);
        let comment = format!("# {} · {method} {} · keys: {DOCS}syntax/apis/", request.id, target.path);
        let new = NewItem { kind: FileKind::Api, list: "apis", named, yaml, comment, root, also, next: None };
        let mut added = self.added(&project, new)?;
        added.changes.titles.extend(note);
        Ok(added)
    }
}

/// The request's path or URL, split.
fn target(request: &NewApi) -> Result<Target<'_>, EngineError> {
    match (&request.path, &request.url) {
        (Some(path), None) => Ok(Target { origin: "", path, query: Vec::new() }),
        (None, Some(url)) => split(url),
        _ => Err(refused(
            "an api needs one of `--path` and `--url`",
            "`--path /users/{id}` in a file with a base URL, or `--url https://api.example.com/users`",
        )),
    }
}

/// A full URL as its origin, path and query; a fragment is dropped.
fn split(url: &str) -> Result<Target<'_>, EngineError> {
    let bad = || {
        refused(format!("`{url}` is not a full URL"), "give its scheme and host: `--url https://api.example.com/users`")
    };
    let url = url.split('#').next().unwrap_or(url);
    let host = url.find("://").ok_or_else(bad)? + 3;
    let end = url.get(host..).and_then(|rest| rest.find(['/', '?'])).map_or(url.len(), |at| host + at);
    let (origin, rest) = url.split_at_checked(end).filter(|_| end > host).ok_or_else(bad)?;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let pairs = query.split('&').filter(|pair| !pair.is_empty());
    let query = pairs.map(|pair| pair.split_once('=').unwrap_or((pair, ""))).collect();
    Ok(Target { origin, path: if path.is_empty() { "/" } else { path }, query })
}

/// The root lines of a new api file for `origin`, and the config change that adds its var.
/// An existing file must already take its base URL from that var.
pub fn based(project: &Authoring, file: &str, origin: &str) -> Result<(String, Vec<FileChange>), EngineError> {
    let (name, change) = base_var(project, file, origin)?;
    let wanted = format!("${{var.{name}}}");
    if let Some(found) = project.find(FileKind::Api, file) {
        let opened = Authoring::open(found)?;
        let base = opened.document.root().get("baseUrl").and_then(Node::as_str);
        if base != Some(wanted.as_str()) {
            let path = &found.1.path;
            let (reason, add) = base.map_or_else(
                || (format!("`{file}` has no `baseUrl`"), format!("add `baseUrl: {wanted}` to it, or ")),
                |base| (format!("`{file}` takes its base URL from {base}, not {wanted}"), String::new()),
            );
            return Err(refused(
                reason,
                &format!("{add}use `--path` to add to {path}, or another file ID for {origin}"),
            ));
        }
    }
    Ok((format!("baseUrl: {wanted}\n"), change.into_iter().collect()))
}

/// A new api file's root lines, the config changes they need, and the note to show.
type Based = (String, Vec<FileChange>, Option<String>);

/// The root line and config change of a new api file from `--path`: `baseUrl` from the config
/// var `<last word>Url`, added as `http://localhost` when neither the config nor a profile sets
/// it, with the note that says to set it. Another var that holds `http://localhost` is never
/// reused: it is another service's placeholder.
fn local_base(project: &Authoring, file: &str) -> Result<Based, EngineError> {
    let opened = Authoring::open(config(project)?)?;
    let name = base_name(file);
    let set = vars_set(opened.document.root()).contains(&name);
    let change = if set { None } else { Some(add_var(&opened, &name, (LOCAL, ScalarKind::String))?) };
    let note = change.as_ref().map(|_| format!("set `vars.{name}` in the config to the service's URL; it is {LOCAL}"));
    Ok((format!("baseUrl: ${{var.{name}}}\n"), change.into_iter().collect(), note))
}

/// The base-URL var named after the last word of the file ID `file`: `usersUrl`.
pub fn base_name(file: &str) -> String {
    format!("{}Url", camel_id(file.rsplit('.').next().unwrap_or(file)))
}

/// The config var that holds `origin`: one already set to it, or `<last word>Url` with the
/// change that adds it to the config's `vars`.
pub fn base_var(project: &Authoring, file: &str, origin: &str) -> Result<(String, Option<FileChange>), EngineError> {
    let (change, name) = base_var_in(&Authoring::open(config(project)?)?, file, origin)?;
    Ok((name, change))
}

/// The project's config file.
pub fn config(project: &Authoring) -> Result<(SourceFileId, &SourceFile), EngineError> {
    let config = project.entries().find(|(_, found)| found.kind() == Some(FileKind::Config));
    config.ok_or_else(|| internal("a project without its config"))
}

/// As [`base_var`], in the config `opened`. Another var holding `http://localhost` is never
/// reused: it is the placeholder `--path` added for its own service. A `<last word>Url` the
/// config or a profile sets to anything else is refused rather than shadowed.
pub fn base_var_in(opened: &Opened<'_>, file: &str, origin: &str) -> Result<(Option<FileChange>, String), EngineError> {
    let root = opened.document.root();
    let entries = root.get("vars").map(Node::entries).unwrap_or_default();
    let name = base_name(file);
    let holds = |key: &str| entries.iter().any(|entry| entry.key == key && entry.value.as_str() == Some(origin));
    if holds(&name) {
        return Ok((None, name));
    }
    let other = |value: Option<&str>| value == Some(origin) && origin != LOCAL;
    if let Some(same) = entries.iter().find(|entry| other(entry.value.as_str())) {
        return Ok((None, same.key.clone()));
    }
    if vars_set(root).contains(&name) {
        let help = format!("set `vars.{name}` to {origin}, or add the api by `--path`");
        return Err(refused(format!("the config already sets `{name}`, to another URL or in a profile"), &help));
    }
    Ok((Some(add_var(opened, &name, (origin, ScalarKind::String))?), name))
}

/// The change that adds the var `name` to the `vars` of the config `opened`, as the kind of
/// scalar `value` is (`retries: 3` stays a number, D1796), and whether it did: none when the
/// config or a profile sets `name` already, which keeps that value.
pub fn copied_var_in(opened: &Opened<'_>, (name, value): (&str, &Value)) -> Result<Edited<bool>, EngineError> {
    if vars_set(opened.document.root()).contains(name) {
        return Ok((None, false));
    }
    let (text, kind) = match value {
        Value::Null => ("null".to_owned(), ScalarKind::Null),
        _ => scalar(value).unwrap_or_else(|| (value.to_string(), ScalarKind::String)),
    };
    Ok((Some(add_var(opened, name, (&text, kind))?), true))
}

/// The change that adds `name: value`, written to read back as its kind, to the `vars` of the
/// config `opened`.
fn add_var(opened: &Opened<'_>, name: &str, (value, kind): (&str, ScalarKind)) -> Result<FileChange, EngineError> {
    let (document, root) = (&opened.document, opened.document.root());
    let plain = if kind == ScalarKind::String { write_text(value, false) } else { value.to_owned() };
    let added = root.get("vars").map_or_else(
        || document.insert_yaml(root, "vars", &format!("{name}: {plain}")),
        |vars| {
            document.insert_flow_typed(vars, name, (value, kind)).or_else(|_| document.insert_yaml(vars, name, &plain))
        },
    );
    let edit =
        added.map_err(|error| refused(format!("cannot add `{name}` to the config: {error}"), "add it by hand"))?;
    opened.change(&[edit])
}

/// The api's YAML: its ID, its name (the ID as a sentence), its method unless GET, its path with vars, and its query.
fn api_yaml(id: &str, method: &str, target: &Target<'_>) -> String {
    let mut lines = vec![format!("id: {id}"), format!("name: {}", write_text(&sentence(id), false))];
    lines.extend((method != "GET").then(|| format!("method: {}", write_text(method, false))));
    lines.push(format!("path: {}", write_text(&as_vars(target.path), false)));
    lines.extend((!target.query.is_empty()).then(|| "query:".to_owned()));
    lines.extend(
        target.query.iter().map(|(key, value)| format!("  {}: {}", write_text(key, false), write_text(value, false))),
    );
    lines.join("\n")
}

/// `path` with each `{name}` written as `${var.name}`; a `${…}` template stays as it is.
fn as_vars(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    let mut before = ' ';
    for c in path.chars() {
        match c {
            '{' if before != '$' => out.push_str("${var."),
            _ => out.push(c),
        }
        before = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vc_model::{SourceFileId, SourcePath};

    use super::{Target, api_yaml, as_vars, copied_var_in, split};
    use crate::authoring::Authoring;

    /// The config `text` after [`copied_var_in`] adds each of `vars`.
    fn copied(text: &str, vars: &[(&str, serde_json::Value)]) -> String {
        let mut text = text.to_owned();
        for (name, value) in vars {
            let path = SourcePath::new("vibranium.config.yaml").unwrap();
            let file = vc_interfaces::source_file(path, text.clone().into_bytes()).unwrap();
            let opened = Authoring::open((SourceFileId::new(0), &file)).unwrap();
            let (change, added) = copied_var_in(&opened, (name, value)).unwrap();
            assert!(added, "{name}");
            text = change.unwrap().after;
        }
        text
    }

    #[test]
    fn a_copied_var_keeps_the_kind_of_its_scalar() {
        let vars = [("retries", json!(3)), ("debug", json!(true)), ("ratio", json!(0.5)), ("none", json!(null))];
        let texts = [("region", json!("eu")), ("port", json!("8080")), ("on", json!("true"))];
        let all: Vec<(&str, serde_json::Value)> = vars.into_iter().chain(texts).collect();
        let block = copied("syntaxVersion: 2\nvars:\n  a: x\n", &all);
        let want = "syntaxVersion: 2\nvars:\n  a: x\n  retries: 3\n  debug: true\n  ratio: 0.5\n  none: null\n  region: eu\n  port: \"8080\"\n  on: \"true\"\n";
        assert_eq!(block, want);
        let flow = copied("syntaxVersion: 2\nvars: {a: x}\n", &all);
        let want = "syntaxVersion: 2\nvars: {a: x, retries: 3, debug: true, ratio: 0.5, none: null, region: eu, port: \"8080\", on: \"true\"}\n";
        assert_eq!(flow, want);
        assert_eq!(copied("syntaxVersion: 2\n", &[("retries", json!(3))]), "syntaxVersion: 2\nvars:\n  retries: 3\n");
    }

    #[test]
    fn path_parameters_become_vars() {
        assert_eq!(as_vars("/users/{id}/deactivate"), "/users/${var.id}/deactivate");
        assert_eq!(as_vars("/users/${var.id}"), "/users/${var.id}");
    }

    #[test]
    fn a_url_splits_into_origin_path_and_query() {
        let target = split("https://api.example.com/users?q=ann&all#top").ok();
        let query = vec![("q", "ann"), ("all", "")];
        assert_eq!(target, Some(Target { origin: "https://api.example.com", path: "/users", query }));
        let bare = split("http://localhost:7421").ok();
        assert_eq!(bare, Some(Target { origin: "http://localhost:7421", path: "/", query: Vec::new() }));
        assert!(split("api.example.com/users").is_err() && split("https:///users").is_err());
    }

    #[test]
    fn an_api_is_written_with_its_method_only_when_not_get() {
        let target = Target { origin: "", path: "/users/{id}", query: vec![("q", "ann")] };
        assert_eq!(api_yaml("find", "GET", &target), "id: find\nname: Find\npath: /users/${var.id}\nquery:\n  q: ann");
        let post = Target { origin: "", path: "/users", query: Vec::new() };
        assert_eq!(api_yaml("create", "POST", &post), "id: create\nname: Create\nmethod: POST\npath: /users");
    }
}
