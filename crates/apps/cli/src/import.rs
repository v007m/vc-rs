//! `vc import <kind> <url-or-file>` and `vc sync [fileId...]`: api files from a spec or a
//! recording, kept in step with the spec.

use std::io::Write;
use std::path::Path;

use clap::Args;
use vc_engine::{Engine, ImportRequest, Keep, SyncMode, SyncReport, SyncRequest, SyncSide};

use crate::import_dataset::DatasetArgs;
use crate::project::Located;
use crate::stdout;
use crate::{Outcome, changes, project};

/// `vc import …`.
#[derive(Args)]
pub struct ImportArgs {
    /// The kind of file: `openapi`, `curl`, `har`, `postman`, `bruno`, `http`, `grpc` or
    /// `dataset` (rows for `examples:`, from a file or a Hugging Face dataset folder).
    kind: String,
    /// The URL or path of the spec or recording, the folder of a Bruno collection, or for
    /// `grpc` a `.proto` in the project or a server's `grpc://host:port` to ask by reflection.
    source: String,
    /// The file ID of the api file to fill, such as `users`; derived from the spec when left
    /// out.
    #[arg(long = "id", value_name = "FILE_ID")]
    file_id: Option<String>,
    #[command(flatten)]
    tests: TestArgs,
    /// Only the operations with this tag or path prefix; repeat for more.
    #[arg(long, value_name = "TAG_OR_PATH")]
    include: Vec<String>,
    /// Only the operation with this operation ID; repeat for more.
    #[arg(long, alias = "only", value_name = "OPERATION_ID")]
    operation: Vec<String>,
    /// The active profiles whose vars fill the `--header`s, and whose base URLs a recording's
    /// hosts are matched against, as a comma list or repeated.
    #[arg(long = "profile", value_name = "IDS")]
    profiles: Vec<String>,
    /// A header sent with the fetch of a spec from a URL, to its origin only, and kept in
    /// `source.headers` for `vc sync`; a credential's value is a template such as
    /// `Bearer ${secret.SPEC_TOKEN}`. Repeat for more.
    #[arg(long = "header", value_name = "NAME: VALUE")]
    headers: Vec<String>,
    #[command(flatten)]
    recording: RecordingArgs,
    #[command(flatten)]
    dataset: DatasetArgs,
    /// Prints the plan and the diff of every file without writing.
    #[arg(long)]
    dry_run: bool,
}

/// The tests `vc import` writes besides the api file.
#[derive(Args)]
struct TestArgs {
    /// Also writes a happy-path test per api.
    #[arg(long)]
    tests: bool,
    /// Also writes tests that send what the schema rejects.
    #[arg(long)]
    negative: bool,
    /// Also writes a test per secured api that expects 401 without auth.
    #[arg(long)]
    auth: bool,
}

/// What `vc import` makes of a recording: its flow test and what its filter keeps.
#[derive(Args)]
struct RecordingArgs {
    /// Also writes a test replaying the recording, as `fileId#testId` or a bare test ID.
    #[arg(long, value_name = "TEST_ID")]
    flow: Option<String>,
    /// Keeps a recording's calls to this third-party host; repeat for more.
    #[arg(long = "include-host", value_name = "HOST")]
    include_hosts: Vec<String>,
    /// Keeps a recording's static assets (scripts, styles, images, fonts).
    #[arg(long)]
    keep_static: bool,
}

/// `vc sync …`.
#[derive(Args)]
pub struct SyncArgs {
    /// The api files to sync, by file ID (`users`); every file with a `source` when none is given.
    files: Vec<String>,
    /// Prints the changes without writing them.
    #[arg(long, conflicts_with = "check")]
    dry_run: bool,
    /// Writes nothing; exits 4 when a spec changed since its snapshot or a conflict is left.
    #[arg(long)]
    check: bool,
    /// Settles a conflict: `--take spec <apiId>` takes the spec's values, `--take mine <apiId>`
    /// keeps the file's; repeat for more.
    #[arg(long, num_args = 2, value_names = ["SIDE", "API_ID"])]
    take: Vec<String>,
    /// Settles a conflict you fixed by hand: the file stays, the snapshot takes the spec.
    #[arg(long, value_name = "API_ID")]
    resolved: Vec<String>,
    /// The active profiles whose vars fill `source.headers`, as a comma list or repeated.
    #[arg(long = "profile", value_name = "IDS")]
    profiles: Vec<String>,
}

/// `vc import <kind> <source>`: exit 0 once written, 2 when the source cannot be read or the
/// result would not compile, and then nothing is written.
pub fn import(args: &ImportArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let source = match spec_location(&located, &args.source) {
        Ok(source) => source,
        Err(outcome) => return Ok(outcome),
    };
    let headers = match given_headers(&args.headers) {
        Ok(headers) => headers,
        Err(outcome) => return Ok(outcome),
    };
    let dataset = match args.dataset.options(&args.kind, args.file_id.as_ref()) {
        Ok(dataset) => dataset,
        Err(outcome) => return Ok(outcome),
    };
    let request = ImportRequest {
        kind: args.kind.clone(),
        source,
        text: None,
        file_id: args.file_id.clone(),
        tests: args.tests.tests,
        negative: args.tests.negative,
        auth: args.tests.auth,
        include: args.include.clone(),
        only: args.operation.clone(),
        profiles: args.profiles.clone(),
        headers,
        flow: args.recording.flow.clone(),
        keep: Keep { hosts: args.recording.include_hosts.clone(), assets: args.recording.keep_static },
        dataset,
    };
    if args.dry_run && request.dataset.is_some() {
        return crate::import_dataset::previewed(&located.engine, &request);
    }
    if args.dry_run {
        return previewed(&located.engine, &request);
    }
    imported(&located.engine, &request)
}

/// The `--header`s, each as its name and value.
type Headers = Vec<(String, String)>;

/// Each `--header NAME: VALUE` as its name and value, trimmed. One that is not so is refused
/// without echoing it, since its value may be a credential.
fn given_headers(given: &[String]) -> Result<Headers, Outcome> {
    given
        .iter()
        .enumerate()
        .map(|(at, header)| {
            let parsed = header.split_once(':').map(|(name, value)| (name.trim(), value.trim()));
            match parsed {
                Some((name, value)) if !name.is_empty() => Ok((name.to_owned(), value.to_owned())),
                _ => Err(Outcome::Helped(
                    format!("`--header` number {} is not `NAME: VALUE`", at + 1),
                    Some("write `--header 'Authorization: Bearer ${secret.SPEC_TOKEN}'`".to_owned()),
                )),
            }
        })
        .collect()
}

/// `vc init --from-openapi <source>`: the spec imported into the project just created.
pub fn openapi(project: Option<&Path>, source: &str) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let source = match spec_location(&located, source) {
        Ok(source) => source,
        Err(outcome) => return Ok(outcome),
    };
    imported(&located.engine, &ImportRequest { kind: "openapi".to_owned(), source, ..ImportRequest::default() })
}

fn imported(engine: &Engine, request: &ImportRequest) -> anyhow::Result<Outcome> {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let made = runtime.block_on(engine.import(request));
    let notes = made.as_ref().map(|made| lines(request, &made.titles)).unwrap_or_default();
    let outcome = changes::write(engine, made, &format!("✓ imported {}", request.shown_source()));
    if matches!(outcome, Outcome::Done) {
        let mut out = stdout::out();
        for note in &notes {
            writeln!(out, "{note}")?;
        }
    }
    Ok(outcome)
}

/// `vc import --dry-run`: the plan's lines, then the diff of every file; nothing is written.
fn previewed(engine: &Engine, request: &ImportRequest) -> anyhow::Result<Outcome> {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let made = match runtime.block_on(engine.import(request)) {
        Ok(made) => made,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    let mut out = stdout::out();
    writeln!(out, "{}", made.titles.first().map_or("", String::as_str))?;
    for line in lines(request, &made.titles) {
        writeln!(out, "{line}")?;
    }
    drop(out);
    changes::preview(&made).map(|()| Outcome::Done)
}

/// The lines after the first title: a spec's notes say what was not imported; a recording's
/// lines are its plan, printed as they are.
fn lines(request: &ImportRequest, titles: &[String]) -> Vec<String> {
    let rest = titles.iter().skip(1);
    if request.kind == "openapi" {
        return rest.map(|note| format!("  not imported: {note}")).collect();
    }
    rest.cloned().collect()
}

/// A URL as given; a path from the working folder (the project root with `--project`) as a
/// path in the project, which is the only place a spec file is read from.
pub fn spec_location(located: &Located, source: &str) -> Result<String, Outcome> {
    located.engine.spec_location(&located.base, source).map_err(Outcome::Engine)
}

/// `vc sync [fileId...] [--dry-run] [--check]`: a line per change, then exit 0 once written
/// (or shown, with `--dry-run`), 2 when a spec cannot be read or the result would not compile,
/// and under `--check` 4 for drift or a conflict left and 0 without (D127).
pub fn sync(args: &SyncArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let request = match sync_request(args) {
        Ok(request) => request,
        Err(outcome) => return Ok(outcome),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let report = match runtime.block_on(located.engine.sync(&request)) {
        Ok(report) => report,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    let mut out = stdout::out();
    for line in &report.changes.titles {
        writeln!(out, "{line}")?;
    }
    drop(out);
    match request.mode {
        SyncMode::Check => Ok(Outcome::Exit(if report.drift || report.conflicts > 0 { 4 } else { 0 })),
        SyncMode::DryRun => changes::preview(&report.changes).map(|()| Outcome::Done),
        SyncMode::Write => {
            let done = synced(&report);
            Ok(changes::write(&located.engine, Ok(report.changes), &done))
        }
    }
}

fn sync_request(args: &SyncArgs) -> Result<SyncRequest, Outcome> {
    let mut settle = Vec::new();
    for pair in args.take.chunks(2) {
        let (Some(side), Some(api)) = (pair.first(), pair.get(1)) else { continue };
        let side = match side.as_str() {
            "spec" => SyncSide::Spec,
            "mine" => SyncSide::Mine,
            other => {
                let help = Some(format!("`--take spec {api}` or `--take mine {api}`"));
                return Err(Outcome::Helped(format!("`--take {other}` names no side of the merge"), help));
            }
        };
        settle.push((api.clone(), side));
    }
    settle.extend(args.resolved.iter().map(|api| (api.clone(), SyncSide::Mine)));
    let mode = match (args.dry_run, args.check) {
        (true, _) => SyncMode::DryRun,
        (_, true) => SyncMode::Check,
        _ => SyncMode::Write,
    };
    Ok(SyncRequest { files: args.files.clone(), mode, settle, profiles: args.profiles.clone() })
}

/// `✓ synced`, the snapshots written and the conflicts left.
fn synced(report: &SyncReport) -> String {
    let snapshots = report.changes.files.iter().filter(|file| file.path.starts_with("openapi/"));
    let mut done =
        snapshots.fold("✓ synced".to_owned(), |done, file| format!("{done} · snapshot {} updated", file.path));
    if report.conflicts > 0 {
        let plural = if report.conflicts == 1 { "" } else { "s" };
        done = format!("{done} · {} conflict{plural} left", report.conflicts);
    }
    done
}
