//! `vc sdk generate` (D1077, D1078): typed helpers for the SDKs, made from the api files. Each
//! api gets its vars (named by its own `vars:` and the `${var.*}` its request reads, directly
//! or through another var), each optional when any level gives it a value, typed by that value;
//! and the paths of its response schema. Each export of a hook file under `hooks/` gets a name.
//! Each SDK's renderer, an entry of [`RENDERERS`], turns these shapes into files.

use std::collections::BTreeMap;

use vc_interfaces::Discovery;
use vc_model::{Api, FileKind, Matcher, Namespace, Program, Reference, Segment, SourcePath, TemplateValue};

use crate::authoring::refused;
use crate::edit::internal;
use crate::explain::body_references;
use crate::project::{invalid, sources_error};
use crate::sdk_paths::response_paths;
use crate::{Engine, EngineError, sdk_generate_go, sdk_generate_py, sdk_generate_ts};

/// The folder hook files live in, at the project root.
const HOOKS: &str = "hooks/";

/// One SDK's files, by path, from the shapes.
type Render = fn(&Shapes) -> BTreeMap<String, String>;

/// Two of the project's api files, by path, that would write one output, and that output.
pub struct Clash {
    pub first: String,
    pub second: String,
    pub output: String,
}

/// The clash among every api file of the project, by ID and path, if the SDK has one.
type FindClash = fn(&[(String, String)]) -> Option<Clash>;

/// How `vc sdk generate` writes for one SDK: a registry entry.
struct SdkRenderer {
    lang: SdkLang,
    render: Render,
    clash: FindClash,
}

/// Every SDK `vc sdk generate` writes for.
const RENDERERS: [SdkRenderer; 3] = [
    SdkRenderer { lang: SdkLang::Ts, render: sdk_generate_ts::render, clash: no_clash },
    SdkRenderer { lang: SdkLang::Py, render: sdk_generate_py::render, clash: no_clash },
    SdkRenderer { lang: SdkLang::Go, render: sdk_generate_go::render, clash: sdk_generate_go::clash },
];

/// An SDK whose outputs keep every file ID apart.
const fn no_clash(_: &[(String, String)]) -> Option<Clash> {
    None
}

/// The SDK `vc sdk generate` writes for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "named by the apps, one entry per SDK; every user is in this repo (D160)")]
pub enum SdkLang {
    /// `vc.gen.ts`, for `@v007m/vibranium-sdk` (D1077).
    #[default]
    Ts,
    /// The `vc_gen` package, for `vibranium` (D1078).
    Py,
    /// The `vcgen` packages, for `github.com/v007m/vc-rs/sdks/go` (D1900).
    Go,
}

/// What `vc sdk generate` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct SdkGenerateRequest {
    pub lang: SdkLang,
    /// The api files' IDs to generate for; every api file when empty.
    pub files: Vec<String>,
}

/// The files `vc sdk generate` writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct GeneratedCode {
    /// Each file's text, by its path relative to the folder it goes in.
    pub files: BTreeMap<String, String>,
}

/// What the renderers write from: the apis by file, and the hook names.
pub struct Shapes {
    pub files: Vec<ApiFile>,
    pub hooks: Vec<HookName>,
}

/// One api file.
pub struct ApiFile {
    /// Its file ID, `users.admin`.
    pub id: String,
    /// Its project path.
    pub path: String,
    pub apis: Vec<ApiShape>,
}

/// One api, as a typed helper sees it.
pub struct ApiShape {
    /// Its full ID, `users#createUser`.
    pub id: String,
    /// The part after `#`.
    pub bare: String,
    pub vars: Vec<VarShape>,
    /// Its response's paths, `$` first; `None` when its type stays open.
    pub paths: Option<Vec<String>>,
}

/// One var an api takes.
pub struct VarShape {
    pub name: String,
    /// Whether a level gives it a value, so a call may leave it out.
    pub optional: bool,
    pub kind: VarKind,
}

/// The JSON kind of a var's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    String,
    Number,
    Boolean,
    List,
    Map,
    Unknown,
}

/// A hook's name and the `/hooks/<file>#<export>` reference it stands for.
pub struct HookName {
    pub key: String,
    pub value: String,
}

impl Engine {
    /// The files `vc sdk generate --lang <lang>` writes for the api files `request.files`
    /// (every api file when empty), with the config and nothing else compiled beside them.
    ///
    /// # Errors
    ///
    /// [`EngineError::Invalid`] when those files have errors, [`EngineError::Selection`] for an
    /// ID no api file has, [`EngineError::Sources`] when the project cannot be read, and
    /// [`EngineError::Internal`] for an SDK with no renderer.
    pub fn sdk_generate(&self, request: &SdkGenerateRequest) -> Result<GeneratedCode, EngineError> {
        let found = self.discover()?;
        let ids = api_file_ids(&found, &request.files)?;
        let compiled = self.compiled_apis(&ids)?;
        let program = match compiled.program.clone() {
            Some(program) if !compiled.diagnostics.has_errors() => program,
            _ => {
                let (diagnostics, files, notices) = compiled.shown();
                return Err(invalid(diagnostics, files, notices));
            }
        };
        let renderer = RENDERERS.iter().find(|renderer| renderer.lang == request.lang);
        let renderer = renderer.ok_or_else(|| internal(format!("no renderer for {:?}", request.lang)))?;
        if let Some(clash) = (renderer.clash)(&api_paths(&found)) {
            return Err(clashing(&clash));
        }
        let render = renderer.render;
        let files = api_files(&program, &compiled.files);
        let shapes = Shapes { files, hooks: self.hook_names(&found)? };
        Ok(GeneratedCode { files: render(&shapes) })
    }

    /// The names of the exports of each hook file under `hooks/`, by name; a name two files
    /// export is prefixed with each file's path under `hooks/`, dotted.
    fn hook_names(&self, found: &Discovery) -> Result<Vec<HookName>, EngineError> {
        let paths: Vec<SourcePath> =
            found.assets.iter().filter(|path| path.as_str().starts_with(HOOKS)).cloned().collect();
        let read = self.sources.read(&paths).map_err(sources_error)?;
        if let Some(problem) = read.problems.first() {
            return Err(refused(problem.to_string(), "Check that the hook file can be read."));
        }
        let exports: Vec<(String, String)> = read
            .files
            .iter()
            .filter_map(|file| Some((file.path.as_str().to_owned(), vc_compiler::hook_exports(file)?)))
            .flat_map(|(path, names)| names.into_iter().map(move |name| (path.clone(), name)))
            .collect();
        let mut hooks: Vec<HookName> = exports.iter().map(|(path, name)| hook_name(&exports, (path, name))).collect();
        hooks.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(hooks)
    }
}

/// The name of the export `name` of the hook file at `path`.
fn hook_name(exports: &[(String, String)], (path, name): (&str, &str)) -> HookName {
    let shared = exports.iter().filter(|(_, other)| other == name).count() > 1;
    let value = format!("/{path}#{name}");
    if !shared {
        return HookName { key: name.to_owned(), value };
    }
    let under = path.strip_prefix(HOOKS).unwrap_or(path);
    let stem = under.rsplit_once('.').map_or(under, |(stem, _)| stem);
    HookName { key: format!("{}.{name}", stem.replace('/', ".")), value }
}

/// Every api file of the project, as its ID and path, whatever the selection, so an output name
/// never depends on which files one run writes.
fn api_paths(found: &Discovery) -> Vec<(String, String)> {
    let apis = found.files.iter().filter(|file| file.kind() == Some(FileKind::Api));
    apis.map(|file| (FileKind::Api.file_id(file.path.as_str()), file.path.as_str().to_owned())).collect()
}

/// The refusal of two api files that would write one output (D1911).
fn clashing(clash: &Clash) -> EngineError {
    let reason = format!("{} and {} would both write {}", clash.first, clash.second, clash.output);
    refused(reason, "Rename one of the two api files, so their file IDs give different names.")
}

/// The IDs of the api files to generate for: `wanted`, each checked, or every one.
fn api_file_ids(found: &Discovery, wanted: &[String]) -> Result<Vec<String>, EngineError> {
    let apis = found.files.iter().filter(|file| file.kind() == Some(FileKind::Api));
    let all: Vec<String> = apis.map(|file| FileKind::Api.file_id(file.path.as_str())).collect();
    if let Some(unknown) = wanted.iter().find(|id| !all.contains(id)) {
        let help = Some("`vc list files` lists the api files and their IDs.".to_owned());
        return Err(EngineError::Selection { reason: format!("unknown api file `{unknown}`"), help });
    }
    Ok(if wanted.is_empty() { all } else { wanted.to_vec() })
}

/// Each api file of `program` that holds an api, in file ID order.
fn api_files(program: &Program, files: &vc_model::SourceFiles) -> Vec<ApiFile> {
    let mut found: Vec<ApiFile> = program
        .api_groups
        .values()
        .filter_map(|group| {
            let apis: Vec<&Api> = group.apis.iter().filter_map(|id| program.apis.get(id)).collect();
            let path = files.get(apis.first()?.span.file)?.path.as_str().to_owned();
            let id = program.str(group.id.sym())?.to_owned();
            Some(ApiFile { id, path, apis: apis.into_iter().filter_map(|api| shape(program, api)).collect() })
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// `api`'s shape.
fn shape(program: &Program, api: &Api) -> Option<ApiShape> {
    let id = program.str(api.id.sym())?.to_owned();
    let bare = id.split_once('#').map_or(id.as_str(), |(_, bare)| bare).to_owned();
    Some(ApiShape { id, bare, vars: vars(program, api), paths: paths(program, api) })
}

/// The vars `api` takes, in order: its own, then those its request reads.
fn vars(program: &Program, api: &Api) -> Vec<VarShape> {
    let values = levels(program, api);
    let own = api.vars.values.keys().chain(api.vars.by_profile.values().flat_map(|values| values.keys()));
    let mut names: Vec<String> = Vec::new();
    for name in own.filter_map(|name| program.str(name.sym())) {
        if !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    add_var_names(&mut names, request_references(program, api));
    let mut at = 0;
    while let Some(name) = names.get(at).cloned() {
        at += 1;
        let through = values.iter().filter(|(other, _)| *other == name).flat_map(|(_, value)| value.references());
        add_var_names(&mut names, through.collect());
    }
    let shape = |name: String| {
        let value = values.iter().find(|(other, _)| *other == name).map(|(_, value)| *value);
        VarShape { name, optional: value.is_some(), kind: kind(value) }
    };
    names.into_iter().map(shape).collect()
}

/// Every var value a level gives `api`, by name, the api's own first, then its file's, the
/// config's and the profiles'.
fn levels<'p>(program: &'p Program, api: &'p Api) -> Vec<(&'p str, &'p TemplateValue)> {
    let group = program.api_groups.get(&api.group).map(|group| &group.vars);
    let defs = [Some(&api.vars), group, Some(&program.config.vars)].into_iter().flatten();
    let written = defs.flat_map(|defs| std::iter::once(&defs.values).chain(defs.by_profile.values()));
    let profiles = program.profiles.values().map(|profile| &profile.vars);
    let named = written.chain(profiles).flat_map(|values| values.iter());
    named.filter_map(|(name, value)| Some((program.str(name.sym())?, value))).collect()
}

/// The references `api`'s base URL, path, query, headers, body and stream sends make.
fn request_references<'p>(program: &'p Program, api: &'p Api) -> Vec<&'p Reference> {
    let group = program.api_groups.get(&api.group);
    let mut found: Vec<&Reference> = api.path.references().collect();
    found.extend(group.and_then(|group| group.base_url.as_ref()).into_iter().flat_map(vc_model::Template::references));
    found.extend(api.query.values().chain(api.headers.values()).flat_map(vc_model::Template::references));
    found.extend(group.into_iter().flat_map(|group| group.headers.values()).flat_map(vc_model::Template::references));
    body_references(&api.body, &mut found);
    for item in &api.exchange {
        if let vc_model::ExchangeKind::Send(value) = &item.kind {
            value.collect_references(&mut found);
        }
    }
    found
}

/// Adds the name of each `${var.*}` in `references` that `names` does not hold.
fn add_var_names(names: &mut Vec<String>, references: Vec<&Reference>) {
    for reference in references.into_iter().filter(|reference| reference.ns == Namespace::Var) {
        if let Some(Segment::Key(name)) = reference.path.segments.first()
            && !names.contains(name)
        {
            names.push(name.clone());
        }
    }
}

/// The kind of a var's value: a template that is one reference keeps what it reads, unknown.
const fn kind(value: Option<&TemplateValue>) -> VarKind {
    match value {
        Some(TemplateValue::Bool(_)) => VarKind::Boolean,
        Some(TemplateValue::Number(_)) => VarKind::Number,
        Some(TemplateValue::String(template)) if !template.preserves_type() => VarKind::String,
        Some(TemplateValue::List(_)) => VarKind::List,
        Some(TemplateValue::Map(_)) => VarKind::Map,
        _ => VarKind::Unknown,
    }
}

/// The paths of `api`'s response schema, from its `body.schema` check.
fn paths(program: &Program, api: &Api) -> Option<Vec<String>> {
    let check = api.expect.checks.iter().find(|check| check.kind == vc_model::CheckKind::Schema)?;
    let Matcher::Equals(TemplateValue::String(template)) = &check.matcher else { return None };
    let key = template.as_literal()?;
    let (file, pointer) = key.split_once('#').unwrap_or((key, ""));
    let root = program.schemas.get(key).or_else(|| program.schemas.get(file))?;
    let schema = if pointer.is_empty() { root } else { root.pointer(pointer)? };
    response_paths(schema, root)
}

#[cfg(test)]
#[path = "sdk_generate_tests.rs"]
mod tests;
