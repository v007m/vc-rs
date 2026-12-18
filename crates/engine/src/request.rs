//! What apps ask the engine to plan, run, list and explain.

use std::path::PathBuf;
use std::time::Duration;

use vc_interfaces::ConfigEntry;
use vc_model::SourcePath;

use crate::{CallDraft, CompiledProgram, RunWatch};

/// Which tests a command selects (cli-workflow "Selectors"); everything when empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct SelectRequest {
    /// Test IDs, instances, file IDs and globs over IDs.
    pub ids: Vec<String>,
    /// Folders or test files, relative to the project root with `/` separators.
    pub paths: Vec<String>,
    /// One tag expression per `-t`, all of which must hold.
    pub tags: Vec<String>,
    /// Text the test's full ID or name contains, ignoring case.
    pub grep: Option<String>,
    /// `--changed [ref]`: only files changed since the ref (`Some("")` for `HEAD`, the
    /// uncommitted and untracked changes); every file when the config or `.env.schema` changed.
    pub changed: Option<String>,
    /// `--changed-since <duration>`: only files a commit in that window touched, or that are
    /// uncommitted or untracked; every file when the config or `.env.schema` is one (D249).
    /// `changed` wins when both are given.
    pub changed_since: Option<Duration>,
    /// `vc watch`: only the files [`crate::Engine::watch`] reported saved, and the tests that
    /// call an api in one; every file when the config, `.env` or `.env.schema` was saved.
    pub saved: Option<Vec<SourcePath>>,
    /// Plans skipped tests instead of reporting them as skipped.
    pub include_skipped: bool,
}

/// What `vc plan` asks for, and the part of `vc run` that decides what runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct PlanRequest {
    /// The tests to plan.
    pub select: SelectRequest,
    /// `--repeat N`: runs every selected test `N` times instead of its own `repeat`.
    pub repeat: Option<u32>,
    /// `--profile`, in order; later ones win. Each may be a comma list.
    pub profiles: Vec<String>,
    /// `--set key=value`, in order; the top config layer (D129).
    pub sets: Vec<String>,
}

/// What `vc run` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
#[expect(clippy::struct_excessive_bools, reason = "each bool is one `vc run` flag, independent of the others")]
pub struct RunRequest {
    /// What runs, and with which profiles and settings.
    pub plan: PlanRequest,
    /// `--seed`: the seed for random values; a fresh one when `None`.
    pub seed: Option<u64>,
    /// `--bail`: stop starting tests after the first failure.
    pub bail: bool,
    /// `--concurrency`: test instances at once, over `limits.concurrency`.
    pub concurrency: Option<u32>,
    /// `--reporter`: the console format, `spec` when `None`.
    pub console: Option<String>,
    /// `--report`, `--out` and `--single-file`: the report files, over `reports.*`.
    pub files: ReportFlags,
    /// Whether the console output is coloured.
    pub color: bool,
    /// `--failed`: the failed and blocked tests of the last run instead of the selection, under
    /// its profiles unless `plan` names some.
    pub failed: bool,
    /// `--no-cache`: `cache:` actions neither read nor write the cross-run cache, and no
    /// expired entry is cleaned up.
    pub no_cache: bool,
    /// `--strict`: every failure fails the run, whatever `allowFailure` says (D248).
    pub strict: bool,
    /// `--by-tag`: the tag namespaces to roll the run's instances up by, such as `owasp` or
    /// `acme-pii` (D1452); the report's [`crate::RunReport::by_tag`] holds one rollup each.
    pub by_tag: Vec<String>,
    /// A check run (D517, D670): no history entry, no report files or reporter plugins and no
    /// alerts; the watch still gets every event. `false` for `vc run`.
    pub unrecorded: bool,
    /// The agent starting the run (MCP), when one is: the run then passes the profiles' agent
    /// policy for `run` and every method its plan sends, with one approval for the whole run,
    /// prints nothing to stdout, and is logged (D195). `None` for a person at the CLI.
    pub agent: Option<String>,
    /// Where the run's live [`crate::RunFeed`] goes (the TUI, the server's `Run` stream), as
    /// well as to the reporters; `None` for no watcher.
    pub watch: Option<RunWatch>,
    /// The schedule that started the run (`vc ui`'s scheduler, D703): recorded with the run, its
    /// `notify` channels told when it fails (D702, D704), and nothing printed. `None` for every
    /// other run.
    pub schedule: Option<String>,
    /// A program [`crate::Engine::compile`] compiled from an SDK's overlays (`vc sdk serve`,
    /// D334): the run plans and runs it in place of the project on disk. `None` for every other
    /// run.
    pub program: Option<CompiledProgram>,
}

impl RunRequest {
    /// Whether the console prints nothing: a run an agent started over stdio, a watched run,
    /// whose watcher shows it, or a scheduled one, which the Runs space shows from the history.
    pub(crate) const fn quiet(&self) -> bool {
        self.agent.is_some() || self.watch.is_some() || self.schedule.is_some()
    }

    /// The run flags that are settings, as the layer between `VC_*` and `--set` (D129).
    pub(crate) fn flags(&self) -> Vec<ConfigEntry> {
        let mut flags = Vec::new();
        if let Some(concurrency) = self.concurrency {
            flags.push(ConfigEntry::new("limits.concurrency", concurrency.to_string(), "--concurrency"));
        }
        if !self.files.formats.is_empty() {
            flags.push(ConfigEntry::new("reports.formats", self.files.formats.join(","), "--report"));
        }
        if self.files.single_file {
            flags.push(ConfigEntry::new("reports.html.layout", "single", "--single-file"));
        }
        if let Some(out) = &self.files.out {
            flags.push(ConfigEntry::new("reports.dir", out.to_string_lossy(), "--out"));
        }
        flags
    }
}

/// Which report files a run or `vc report` writes, and where.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct ReportFlags {
    /// `--report` or `--format`: the formats. Each may be a comma list.
    pub formats: Vec<String>,
    /// `--out`: the report folder; absolute, or relative to the root.
    pub out: Option<PathBuf>,
    /// `--single-file`: the HTML report as one self-contained file.
    pub single_file: bool,
}

/// What `vc list` lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "matched by the apps, one arm per listing; every user is in this repo (D160)"
)]
pub enum ListKind {
    /// The selected tests.
    #[default]
    Tests,
    /// Every api.
    Apis,
    /// Every test and api file.
    Files,
}

/// What `vc list` asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct ListRequest {
    /// What to list.
    pub kind: ListKind,
    /// What to list: tests, apis (no tags) or definition files.
    pub select: SelectRequest,
    /// `--skipped`: only the skipped tests, and those whose skip has ended (still written, past its
    /// `until`), so a stale skip can be found.
    pub skipped: bool,
}

/// What `vc explain <id>` and `vc config explain <key>` resolve against.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct ExplainRequest {
    /// `--profile`, in order; later ones win. Each may be a comma list.
    pub profiles: Vec<String>,
    /// `--set key=value`, in order; the top config layer (D129).
    pub sets: Vec<String>,
}

/// What `vc call <apiId>` sends: one api, ad hoc, with no `beforeRun` or `beforeAll` (D178).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct CallRequest {
    /// The api's full ID, `users#list`.
    pub api: String,
    /// `--var name=value`, in order; each beats the vars the api and the config define.
    pub vars: Vec<String>,
    /// `--no-cleanup` (`--keep`): the api's cleanup does not run afterwards.
    pub keep: bool,
    /// `--profile`, in order; later ones win. Each may be a comma list.
    pub profiles: Vec<String>,
    /// `--set key=value`, in order; the top config layer (D129).
    pub sets: Vec<String>,
    /// The agent making the call (MCP, the web UI), when one is: the call then passes the
    /// profiles' agent policy first and is logged (D178, D195). `None` for a person at the CLI.
    pub agent: Option<String>,
    /// Edits the web UI's API client made to the api's file and has not saved: the call sends
    /// the api as edited, and the file is left as it is (D245).
    pub draft: Option<CallDraft>,
    /// A call the web UI's Client describes in full, sent in place of an api: `api` and `draft`
    /// are then empty (D540, D541).
    pub adhoc: Option<AdhocCall>,
}

/// A call made with no api in a `*.api.yaml`: it is compiled as one, so its `${…}` templates,
/// auth and redaction work as an api's do, and the file is never written (D541).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct AdhocCall {
    /// `http`, `sse` or `websocket`; `http` when empty.
    pub kind: String,
    /// The HTTP method; `GET` when empty. A `websocket` call takes none.
    pub method: String,
    /// The whole URL, `https://api.test/users`, or one that starts with a template,
    /// `${var.usersUrl}/users`.
    pub url: String,
    /// Headers, in order; a later one of the same name wins. Values may be templates.
    pub headers: Vec<(String, String)>,
    /// Query entries, in order; a later one of the same name wins. Values may be templates.
    pub query: Vec<(String, String)>,
    /// The body: a JSON map or list is sent as JSON, other text as written. A `websocket` call
    /// takes none.
    pub body: Option<String>,
    /// The ID of one of the project's auths; `None` sends no auth (D541).
    pub auth: Option<String>,
}
