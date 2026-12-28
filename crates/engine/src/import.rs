//! `vc import <kind>`: definition files from a foreign file.

use std::path::Path;
use std::sync::Arc;

use vc_adapter_importers::ImporterRegistry;
use vc_adapter_system::SystemEnvironment;
use vc_interfaces::{
    DatasetOptions, DraftApi, DraftGroup, FetchError, ImportDraft, ImportNote, ImportOptions, ImportSource, Importer,
    RecordingFilter, SpecFetcher, Transport,
};
use vc_model::{FileKind, SourcePath};

use crate::authoring::{Authoring, refused};
use crate::fetch::ProjectFetcher;
use crate::import_homes::Home;
use crate::import_recorded::{Recording, recorded};
use crate::import_scratchpad::SCRATCHPAD;
use crate::import_titles::origin_of;
use crate::snapshot_guard::SnapshotGuard;
use crate::spec_headers::SpecHeaders;
use crate::{Changes, Engine, EngineError, import_shown, import_write};

/// What `vc import <kind> <url-or-file>` reads and what it makes of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct ImportRequest {
    /// The importer: `openapi`, `har`, `postman`, `bruno`, `http`, `curl`, `grpc`, `dataset`.
    pub kind: String,
    /// The URL, or the spec's path in the project; [`Engine::spec_location`] makes one from
    /// what the user typed. With `text`, only the name the text goes by: relative references
    /// resolve against it, and its file name gives the file ID.
    pub source: String,
    /// The spec's text itself (pasted into the web UI), read instead of fetching `source`.
    pub text: Option<String>,
    /// `--id`: the file ID of the api file to fill; derived from the spec when not given.
    pub file_id: Option<String>,
    /// `--tests`: a happy-path test per api.
    pub tests: bool,
    /// `--negative`: tests that send what the schema rejects.
    pub negative: bool,
    /// `--auth`: a test per secured api that expects 401 with no auth.
    pub auth: bool,
    /// `--include`: only operations with these tags or path prefixes.
    pub include: Vec<String>,
    /// `--operation`: only these operation IDs.
    pub only: Vec<String>,
    /// `--profile`, in order: the profiles whose vars render the `--header`s, and, for a
    /// recording, the base URLs its hosts are matched against.
    pub profiles: Vec<String>,
    /// `--header`, as `(name, value)` in order: sent with the fetch of a spec from a URL, to its
    /// origin only, and written to the api file's `source.headers` for `vc sync` (D314). A
    /// credential's value must be a template, such as `Bearer ${secret.SPEC_TOKEN}` (V4009).
    pub headers: Vec<(String, String)>,
    /// `--flow <[fileId#]testId>`: a test replaying the recording.
    pub flow: Option<String>,
    /// What a recording keeps that its filter would drop.
    pub keep: Keep,
    /// `vc import dataset`: what to make of the rows; a `--sample` without `--seed` gets a
    /// fresh seed.
    pub dataset: Option<DatasetOptions>,
}

/// What a recording keeps that its filter would drop.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct Keep {
    /// `--include-host`: hosts kept though they are third-party.
    pub hosts: Vec<String>,
    /// `--keep-static`: static assets (scripts, styles, images, fonts) are kept.
    pub assets: bool,
}

impl Engine {
    /// The files `request` would create or change, from the spec at its source or its text:
    /// the api file, the spec snapshot
    /// `openapi/<fileId>.yaml`, the config's base-URL var and the generated tests, each passed
    /// through the compile guard (D107).
    ///
    /// The spec is read once. The guard sees the snapshot as a file of no kind, which it only
    /// parses, so a test's schema `$file` pointing into it resolves. What the importer could not
    /// carry over is in the titles, `at: message`.
    ///
    /// A recording (a draft with no spec snapshot: HAR, curl) is merged instead: each host goes
    /// to the api file whose base URL renders to it under `request.profiles`, reusing its apis,
    /// and the secrets it references are declared in `.env.schema`.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] when the spec cannot be fetched or read, the kind is unknown, a
    /// file to create exists, writing the snapshot would change a spec (the spec is read from a
    /// snapshot path, the snapshot path is a link or another api file's spec), or `--id` is
    /// given for a recording of several origins; [`EngineError::Invalid`] when the result would
    /// not compile.
    pub async fn import(&self, request: &ImportRequest) -> Result<Changes, EngineError> {
        import_shown::shown(self.import_given(request).await)
    }

    /// As [`Engine::import`], showing the source as it was given.
    async fn import_given(&self, request: &ImportRequest) -> Result<Changes, EngineError> {
        let project = self.authoring()?;
        if let Some(ids) = request.source.strip_prefix(SCRATCHPAD) {
            let draft = self.scratchpad_draft(ids, request).await?;
            return self.recorded_import(&project, (draft, request));
        }
        let given = self.given_headers(request).await?;
        let fetcher =
            if request.text.is_some() { self.pasted_fetcher() } else { Arc::new(self.fetcher().await?.sending(given)) };
        let importer = ImporterRegistry::builtin().create(&request.kind, fetcher.clone()).map_err(|error| {
            refused(error.to_string(), &format!("the importers are {}", Self::importers().join(", ")))
        })?;
        if importer.reads_descriptors() {
            return self.import_descriptors(&project, importer.as_ref(), request).await;
        }
        let mut opts = options(request);
        let guard = SnapshotGuard::new(self.sources.as_ref(), &project);
        if importer.keeps_snapshot() {
            guard.check(&request.source, &opts.file_id)?;
        }
        let source = source(importer.as_ref(), fetcher.as_ref(), request).await?;
        let homes = self.homes(&request.profiles);
        opts.recording.hosts = hosts(&homes);
        let help = importer.read_help().unwrap_or(READ_HELP);
        let draft = importer.read(&source, &opts).await.map_err(|error| refused(error.to_string(), help))?;
        if draft.snapshot.is_some() {
            guard.check(&request.source, &opts.file_id)?;
        }
        self.draft_changes(&project, (draft, request))
    }

    /// The changes `draft` makes: dataset files, GraphQL api files with their schema, a
    /// recording merged into the api files, else a spec's api file with its snapshot.
    fn draft_changes(
        &self,
        project: &Authoring,
        (draft, request): (ImportDraft, &ImportRequest),
    ) -> Result<Changes, EngineError> {
        if !draft.datasets.is_empty() {
            return self.dataset_changes(project, &draft, request);
        }
        if draft.groups.iter().any(|group| group.graphql.is_some()) {
            return self.graphql_import(project, (&draft, request));
        }
        if draft.snapshot.is_none() {
            return self.recorded_import(project, (draft, request));
        }
        matched(&draft, request)?;
        let (mut changes, mut snapshots) = import_write::drafted(project, &draft, request)?;
        for snapshot in &mut snapshots {
            snapshot.before = self.kept_text(&snapshot.path);
        }
        changes.files.extend(snapshots);
        self.guarded(project, changes)
    }

    /// Where to read the spec `source` names, as [`ImportRequest::source`] takes it: a URL as
    /// given; a path, from `base` when it is relative (the working folder, or the project root
    /// with `--project`), as a path in the project, the only place a spec file is read from.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] when the path is not a file or folder in the project.
    pub fn spec_location(&self, base: &Path, source: &str) -> Result<String, EngineError> {
        if source.contains("://") || source.starts_with(SCRATCHPAD) {
            return Ok(source.to_owned());
        }
        self.project_path(base, Path::new(source)).ok_or_else(|| {
            let reason = format!("{source}: not a file or folder in the project at {}", self.root().display());
            refused(reason, "give a URL, or a path inside the project")
        })
    }

    /// The importers' names, as `vc import <kind>` takes them, in name order.
    #[must_use]
    pub fn importers() -> Vec<String> {
        ImporterRegistry::builtin().names().map(str::to_owned).collect()
    }

    /// The changes that place a recorded (or copied) `draft`'s apis in the project's api files;
    /// a copy (`vibranium`) whose `--operation` names an api it lacks is refused (D1792).
    fn recorded_import(
        &self,
        project: &Authoring,
        (mut draft, request): (ImportDraft, &ImportRequest),
    ) -> Result<Changes, EngineError> {
        if request.kind == "vibranium" {
            matched(&draft, request)?;
        }
        known_auth(project, &mut draft);
        let homes = self.homes(&request.profiles);
        let schema = self.secrets_schema()?;
        let file_id = one_origin(request.file_id.as_deref(), &draft.groups)?;
        let copies = request.kind == "vibranium" || request.source.starts_with(SCRATCHPAD);
        let recording = Recording { project, homes: &homes, schema: schema.as_ref(), file_id, copies };
        self.guarded(project, recorded(&recording, &draft, &request.source)?)
    }

    /// The text of the file at `path` as it is now, to diff and write over; none when there is
    /// no file there.
    pub(crate) fn kept_text(&self, path: &str) -> Option<String> {
        let bytes = self.sources.read_bytes(&SourcePath::new(path).ok()?).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Fetches specs through the project's sources and the run's transport.
    pub(crate) async fn fetcher(&self) -> Result<Arc<ProjectFetcher>, EngineError> {
        Ok(Arc::new(ProjectFetcher {
            sources: Arc::clone(&self.sources),
            transport: Some(self.import_transport().await?),
            headers: SpecHeaders::default(),
        }))
    }

    /// The run's transport, under the engine's environment else the process's: what an import
    /// fetches through.
    pub(crate) async fn import_transport(&self) -> Result<Arc<dyn Transport>, EngineError> {
        let environment = self.environment.clone().unwrap_or_else(|| Arc::new(SystemEnvironment::capture()));
        self.transport(environment).await
    }

    /// Fetches through the project's sources only: a pasted spec's `$ref`s never reach the
    /// network, so the web UI cannot be made to fetch from the server's side. Coverage decodes
    /// the spec snapshots with it.
    pub(crate) fn pasted_fetcher(&self) -> Arc<ProjectFetcher> {
        Arc::new(ProjectFetcher {
            sources: Arc::clone(&self.sources),
            transport: None,
            headers: SpecHeaders::default(),
        })
    }
}

/// The source `request` names: its text, the bytes fetched from it, or, for an importer that
/// reads folders, no bytes when it is a folder with files in it.
async fn source(
    importer: &dyn Importer,
    fetcher: &dyn SpecFetcher,
    request: &ImportRequest,
) -> Result<ImportSource, EngineError> {
    let location = request.source.clone();
    if let Some(text) = &request.text {
        return Ok(ImportSource { location, bytes: text.clone().into_bytes() });
    }
    let help = importer.source_help().unwrap_or(FETCH_HELP);
    if importer.local_only() && location.contains("://") {
        return Err(refused(format!("{location}: this kind of import reads a local copy, never a URL"), help));
    }
    let unread = |error: FetchError| refused(error.to_string(), help);
    if importer.reads_folders() && !fetcher.list(&location).await.map_err(unread)?.is_empty() {
        return Ok(ImportSource { location, bytes: Vec::new() });
    }
    let bytes = fetcher.fetch(&location).await.map_err(unread)?;
    Ok(ImportSource { location, bytes })
}

/// `draft` without each api's `auth` that names no auth of `project`'s config, as an ID or as
/// the `use` of `{use, vars}`, with a note. The IDs are read from the config's text, so a
/// project that does not compile still keeps the auths it defines (D1785).
fn known_auth(project: &Authoring, draft: &mut ImportDraft) {
    let auths = project.known(FileKind::Config, "auth");
    let known = |name: &str| auths.iter().any(|auth| auth.split_once('#').is_some_and(|(_, id)| id == name));
    for group in &mut draft.groups {
        for api in &mut group.apis {
            let Some(name) = api.extra.get("auth").and_then(auth_name).map(str::to_owned) else {
                continue;
            };
            if name != "none" && !known(&name) {
                api.extra.shift_remove("auth");
                let message =
                    format!("auth `{name}` is not in this project's config: add it, or the file's auth applies");
                draft.notes.push(ImportNote { at: format!("{}#{}", group.file_id, api.id), message });
            }
        }
    }
}

/// The auth `auth` names: the ID itself, or the `use` of `{use: github, vars: …}`.
fn auth_name(auth: &serde_json::Value) -> Option<&str> {
    auth.as_str().or_else(|| auth.get("use").and_then(serde_json::Value::as_str))
}

/// The file `--id` names for a recording, refused when the recording calls several origins:
/// one api file has one base URL.
fn one_origin<'id>(file_id: Option<&'id str>, groups: &[DraftGroup]) -> Result<Option<&'id str>, EngineError> {
    let Some(id) = file_id.filter(|_| groups.len() > 1) else {
        return Ok(file_id);
    };
    let origins: Vec<&str> = groups
        .iter()
        .map(|group| Some(origin_of(group)).filter(|url| !url.is_empty()).unwrap_or(&group.file_id))
        .collect();
    let reason = format!(
        "`--id {id}` names one api file, but the recording calls {} origins: {}",
        origins.len(),
        origins.join(", ")
    );
    Err(refused(
        reason,
        "import without `--id`: each origin goes to the api file whose base URL renders to it, or to a new one",
    ))
}

/// Refuses an import whose `--include` or `--operation` keeps no operation, naming the filter,
/// or with an `--operation` that names none of the operations it keeps, naming each such one
/// (D1792), so nothing is written.
fn matched(draft: &ImportDraft, request: &ImportRequest) -> Result<(), EngineError> {
    let filtered = !request.include.is_empty() || !request.only.is_empty();
    let none = draft.groups.iter().all(|group| group.apis.is_empty());
    let missed = unmatched(draft, &request.only);
    let filter: Vec<String> = if filtered && none {
        let include = request.include.iter().map(|value| format!("--include {value}"));
        include.chain(request.only.iter().map(|value| format!("--operation {value}"))).collect()
    } else {
        missed.iter().map(|value| format!("--operation {value}")).collect()
    };
    if filter.is_empty() {
        return Ok(());
    }
    let reason = format!("no operation in {} matches the filter `{}`", request.source, filter.join(" "));
    Err(refused(reason, "--include takes a tag or a path prefix, --operation an operation ID, as the spec writes them"))
}

/// The entries of `only` (`--operation`) that name no api `draft` keeps, by its ID, its full
/// ID or its `operationId`, in the order given.
pub fn unmatched<'o>(draft: &ImportDraft, only: &'o [String]) -> Vec<&'o str> {
    let names = |group: &DraftGroup, api: &DraftApi, want: &str| {
        api.id == want || api.operation_id.as_deref() == Some(want) || format!("{}#{}", group.file_id, api.id) == want
    };
    let kept = |want: &str| draft.groups.iter().any(|group| group.apis.iter().any(|api| names(group, api, want)));
    only.iter().map(String::as_str).filter(|want| !kept(want)).collect()
}

const FETCH_HELP: &str = "give a URL, or a path inside the project";
const READ_HELP: &str = "fix the file, or export it again from the tool that made it";

/// What the importer is asked for; with no `--id`, the file ID is the spec's file name up to
/// its first dot (`specs/users.v2.yaml` gives `users`).
fn options(request: &ImportRequest) -> ImportOptions {
    let name = request.source.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = name.split(['.', '?', '#']).next().unwrap_or_default();
    ImportOptions {
        file_id: request.file_id.clone().unwrap_or_else(|| vc_compiler::file_id(stem)),
        tests: request.tests,
        negative: request.negative,
        auth: request.auth,
        include: request.include.clone(),
        only: request.only.clone(),
        flow: request.flow.clone(),
        recording: RecordingFilter {
            include_hosts: request.keep.hosts.clone(),
            keep_static: request.keep.assets,
            ..RecordingFilter::default()
        },
        dataset: request.dataset.clone().map(seeded),
    }
}

/// `options` with a fresh seed when `--sample` has none, which the note records.
fn seeded(options: DatasetOptions) -> DatasetOptions {
    let seed = options.seed.or_else(|| options.sample.map(|_| crate::ports::random(None).0));
    DatasetOptions { seed, ..options }
}

/// The hosts the project's api files point at, without their ports, each once: what a
/// recording keeps as first-party.
fn hosts(homes: &[Home]) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for home in homes {
        let authority = home.origin.split_once("://").map_or(home.origin.as_str(), |(_, rest)| rest);
        let host = authority.rsplit_once(':').map_or(authority, |(host, _)| host);
        if !hosts.iter().any(|known| known == host) {
            hosts.push(host.to_owned());
        }
    }
    hosts
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "import_guard_tests.rs"]
mod guard_tests;
