//! `vc new api|test|auth|file`: add an item to the file its ID derives from, or create that
//! file (D139). `vc new auth` asks for what its flags leave out, on a terminal only. `vc new
//! suite safety` writes a starter safety suite fitted to a model api (D1477).

use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

use clap::{Args, Subcommand, ValueEnum};
use vc_engine::{Added, Engine, EngineError, FileKind, NewApi, NewAuth, NewSuite, NewTest, auth_fields};

use crate::stdout;
use crate::{Outcome, changes, project};

#[derive(Args)]
pub struct NewArgs {
    #[command(subcommand)]
    what: NewCommand,
}

#[derive(Subcommand)]
enum NewCommand {
    /// Appends an api to the api file its ID derives from, creating the file if needed.
    Api(ApiArgs),
    /// Appends a happy-path test calling an api to the test file its ID derives from.
    Test(TestArgs),
    /// Adds an auth definition to the config, asking for its fields on a terminal.
    Auth(AuthArgs),
    /// Creates an empty file of a kind, holding only its header.
    File(FileArgs),
    /// Writes a starter suite fitted to a model api, with its data files.
    Suite(SuiteArgs),
}

#[derive(Args)]
struct ApiArgs {
    /// The api's full ID: `users#deactivate`.
    id: String,
    /// The HTTP method; GET when left out.
    #[arg(long)]
    method: Option<String>,
    /// The path, with `{name}` for each parameter: `/users/{id}/deactivate`.
    #[arg(long, conflicts_with = "url")]
    path: Option<String>,
    /// A full URL; its origin becomes a base-URL var in the config.
    #[arg(long)]
    url: Option<String>,
    /// A copied curl command: its method, URL, query and body; a credential is never written.
    #[arg(long, value_name = "CURL", conflicts_with_all = ["method", "path", "url"])]
    from_curl: Option<String>,
}

#[derive(Args)]
struct TestArgs {
    /// The test's full ID: `users.crud#listsUsers`.
    id: String,
    /// The api it calls: `users#list`.
    #[arg(long, value_name = "API")]
    from: String,
    /// Also the failure cases built from the api's body schema.
    #[arg(long)]
    negative: bool,
    /// Also a test calling the api with `auth: none`, expecting 401.
    #[arg(long)]
    auth: bool,
}

#[derive(Args)]
struct AuthArgs {
    /// The auth's ID: `partnerToken`.
    id: String,
    /// Its type: `bearer`, `basic`, `apiKey`, `oauth2ClientCredentials`, …
    #[arg(long = "type", value_name = "TYPE")]
    auth_type: Option<String>,
    /// Sets one key of the auth (`--field username=ada`; `--field claims.iss=me` for a nested
    /// one); repeat it for more. A credential is written only as a template.
    #[arg(long = "field", value_name = "KEY=VALUE", value_parser = field_pair)]
    fields: Vec<(String, String)>,
    /// Prints what was added as JSON, and never asks.
    #[arg(long)]
    json: bool,
}

/// One `--field key=value`.
fn field_pair(text: &str) -> Result<(String, String), String> {
    match text.split_once('=') {
        Some((key, value)) if !key.trim().is_empty() => Ok((key.trim().to_owned(), value.to_owned())),
        _ => Err("`--field` takes `key=value`, such as `--field username=ada`".to_owned()),
    }
}

#[derive(Args)]
struct FileArgs {
    /// The kind of file.
    kind: Kind,
    /// Its file ID: `users.crud`.
    id: String,
}

#[derive(Args)]
struct SuiteArgs {
    /// The suite: `safety` (refusal, over-refusal, leak and injection tests).
    kind: SuiteKind,
    /// The model api it calls: `assistant#ask`.
    #[arg(long, value_name = "API")]
    target: String,
    /// The var the api's request reads the prompt from; found in the request when left out.
    #[arg(long, value_name = "NAME")]
    prompt_var: Option<String>,
    /// Prints the notes and each file it would write, and writes nothing.
    #[arg(long)]
    dry_run: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum SuiteKind {
    Safety,
}

#[derive(Clone, Copy, ValueEnum)]
enum Kind {
    Api,
    Test,
    Load,
}

/// `vc new …`: exit 0 once written, 2 when refused.
pub fn run(args: NewArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let engine = &located.engine;
    Ok(match args.what {
        NewCommand::Api(args) => api(engine, args)?,
        NewCommand::Test(args) => {
            let TestArgs { id, from, negative, auth } = args;
            written(engine, engine.new_test(&NewTest { id, from, negative, auth }), false)
        }
        NewCommand::Auth(args) => auth(engine, args)?,
        NewCommand::File(args) => written(engine, engine.new_file(args.kind.into(), &args.id), false),
        NewCommand::Suite(args) => suite(engine, args)?,
    })
}

/// `vc new suite safety`: written with its notes, or with `--dry-run` the notes and each file's
/// diff, nothing written.
fn suite(engine: &Engine, args: SuiteArgs) -> anyhow::Result<Outcome> {
    let SuiteKind::Safety = args.kind;
    let made = engine.new_safety_suite(&NewSuite { target: args.target, prompt_var: args.prompt_var });
    if !args.dry_run {
        return noted(engine, made, false);
    }
    let added = match made {
        Ok(added) => added,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    let mut out = stdout::out();
    for title in &added.changes.titles {
        writeln!(out, "{title}")?;
    }
    drop(out);
    changes::preview(&added.changes).map(|()| Outcome::Done)
}

/// `vc new api`: from the flags, or from `--from-curl`, with a line for each note: a base URL
/// to set, or what the command sent that was left out.
fn api(engine: &Engine, args: ApiArgs) -> anyhow::Result<Outcome> {
    let Some(curl) = args.from_curl else {
        let request = NewApi { id: args.id, method: args.method, path: args.path, url: args.url };
        return noted(engine, engine.new_api(&request), false);
    };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let made = runtime.block_on(engine.new_api_from_curl(&args.id, &curl));
    noted(engine, made, false)
}

/// `vc new auth`: the type and fields from the flags, and on a terminal (without `--json`)
/// asked for when left out; with a line for each note on a secret it left for the author.
fn auth(engine: &Engine, args: AuthArgs) -> anyhow::Result<Outcome> {
    let asks = !args.json && std::io::stdin().is_terminal();
    let auth_type = match (args.auth_type, asks) {
        (Some(auth_type), _) => auth_type,
        (None, true) => ask("type (bearer, basic, apiKey, oauth2ClientCredentials, …):")?,
        (None, false) => {
            let help = Some("for example `--type bearer`".to_owned());
            return Ok(Outcome::Helped("`vc new auth` needs `--type` when it cannot ask".to_owned(), help));
        }
    };
    let mut fields = args.fields;
    let given: Vec<String> = fields.iter().map(|(key, _)| key.clone()).collect();
    for field in auth_fields(&auth_type).into_iter().filter(|field| asks && !given.iter().any(|key| key == field)) {
        fields.push((field.to_owned(), ask(&format!("{field} (Enter to leave it out):"))?));
    }
    noted(engine, engine.new_auth(&NewAuth { id: args.id, auth_type, fields }), args.json)
}

/// Asks `question` on stderr and reads one answer line from stdin, trimmed.
fn ask(question: &str) -> anyhow::Result<String> {
    eprint!("? {question} ");
    std::io::stderr().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

/// Like [`written`], then a line for each note on the change (its titles after the first): on
/// stdout, or on stderr when stdout is JSON.
fn noted(engine: &Engine, made: Result<Added, EngineError>, json: bool) -> anyhow::Result<Outcome> {
    let notes: Vec<String> =
        made.as_ref().map(|added| added.changes.titles.iter().skip(1).cloned().collect()).unwrap_or_default();
    let outcome = written(engine, made, json);
    let shown = if matches!(outcome, Outcome::Done) { notes.as_slice() } else { &[] };
    for note in shown {
        if json { eprintln!("  {note}") } else { writeln!(stdout::out(), "  {note}")? }
    }
    Ok(outcome)
}

/// Writes what was added and says where: `✓ added users#deactivate to <path>:<line>`, or the
/// JSON object.
fn written(engine: &Engine, made: Result<Added, EngineError>, json: bool) -> Outcome {
    match made {
        Ok(added) => {
            let done =
                if json { added.json() } else { format!("✓ added {} to {}:{}", added.id, added.path, added.line) };
            changes::write(engine, Ok(added.changes), &done)
        }
        Err(error) => Outcome::Engine(error),
    }
}

impl From<Kind> for FileKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Api => Self::Api,
            Kind::Test => Self::Test,
            Kind::Load => Self::Load,
        }
    }
}
