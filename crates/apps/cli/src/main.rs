//! The `vc` binary (also installed as `vibranium`).

use std::panic;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod alerts;
mod approvals;
mod build;
mod build_detect;
mod by_tag;
mod cache;
mod call;
mod capture;
mod changes;
mod check;
mod completion;
mod demo;
mod explain;
mod fix;
mod fmt;
mod go_detect;
mod guide;
mod history;
mod import;
mod import_dataset;
mod init;
mod list;
mod load;
mod mcp;
mod migrate;
mod mock;
mod new;
mod notice;
mod outcome;
mod plan;
mod plugin;
mod project;
mod rename;
mod report;
mod run;
mod save_call;
mod schema;
mod sdk;
mod sdk_generate;
mod secrets;
mod select;
mod skip;
mod stdout;
mod tui;
mod ui;
mod version;
mod watch;

use outcome::Outcome;

/// Vibranium: functional, contract and load tests for HTTP APIs.
#[derive(Parser)]
#[command(name = "vc", version, long_version = version::LONG, about, arg_required_else_help = true)]
struct Cli {
    /// The project to work on: this folder or the nearest one above it with a
    /// `vibranium.config.yaml`. Relative paths and selectors then start at the project root.
    #[arg(long, global = true, value_name = "DIR")]
    project: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Creates a project that runs green offline: config, sample apis and tests, folders.
    Init(init::InitArgs),
    /// Compiles and links every definition file and prints its errors and warnings.
    Check(check::CheckArgs),
    /// Shows what a run would do, in order, without sending a request.
    Plan(plan::PlanCommandArgs),
    /// Runs the selected tests.
    Run(run::RunArgs),
    /// Runs the selected tests, then again whenever a file they read is saved.
    Watch(run::RunArgs),
    /// Lists the tests, apis or definition files.
    List(list::ListArgs),
    /// Lists the stored runs, shows one, or drops the oldest.
    History(history::HistoryArgs),
    /// Writes the report files of a stored run again.
    Report(report::ReportArgs),
    /// Lists or clears the cross-run cache of `cache:` actions.
    Cache(cache::CacheArgs),
    /// Lists, stores or deletes the Scratch Pad's secrets in the OS keychain.
    Secrets(secrets::SecretsArgs),
    /// Adds an api, test or auth definition, or creates an empty definition file.
    New(new::NewArgs),
    /// Renames an api, test, file, var, auth or dataset ID and every reference to it.
    Rename(rename::RenameArgs),
    /// Rewrites definition files in the house style, keeping their comments.
    Fmt(fmt::FmtArgs),
    /// Skips a test or test file, with a reason and an optional end date.
    Skip(skip::SkipArgs),
    /// Removes the skip of a test or test file.
    Unskip(skip::UnskipArgs),
    /// Works with the JSON Schemas editors use for definition files.
    #[command(subcommand)]
    Schema(SchemaCommand),
    /// Explains a diagnostic code, or a test or api as the active profile resolves it.
    Explain(explain::ExplainArgs),
    /// Shows where a config value comes from.
    #[command(subcommand)]
    Config(explain::ConfigCommand),
    /// Sends one api ad hoc and prints the response.
    Call(call::CallArgs),
    /// Creates an api file from an `OpenAPI` spec, a HAR recording or another tool's collection.
    Import(import::ImportArgs),
    /// Merges spec changes into api files, keeping your edits.
    Sync(import::SyncArgs),
    /// Lists the agent calls waiting for a person's approval.
    Approvals(approvals::ApprovalsArgs),
    /// Approves or denies an agent call that is waiting.
    Approve(approvals::ApproveArgs),
    /// Sends a sample notice through the alert channels.
    Alerts(alerts::AlertsArgs),
    /// Runs a load scenario with live metrics.
    Load(load::LoadArgs),
    /// Converts a project from an older format.
    #[command(subcommand)]
    Migrate(migrate::MigrateCommand),
    /// Manages plugins and their permissions.
    Plugin(plugin::PluginArgs),
    /// Starts the MCP server for AI agents, over stdio.
    Mcp(mcp::McpArgs),
    /// Serves the engine to the TypeScript and Python SDKs over stdio, and writes their typed
    /// helpers.
    #[command(subcommand)]
    Sdk(sdk::SdkCommand),
    /// Runs the project's SDK build, which writes its code tests as YAML under `.vibranium/build/`.
    Build(build::BuildArgs),
    /// Opens the terminal UI.
    Tui(tui::TuiArgs),
    /// Starts the local web UI, and MCP at `/mcp`, on 127.0.0.1 and opens it in a browser.
    Ui(ui::UiArgs),
    /// Serves the project's http apis as a mock on 127.0.0.1 until Ctrl-C.
    Mock(mock::MockArgs),
    /// Starts or stops the demo service the `vc init` sample calls.
    Demo(demo::DemoArgs),
    /// Teaches vc step by step: an interactive tutorial in the terminal, against the demo.
    Guide(guide::GuideArgs),
    /// Prints the shell completion script for bash, zsh, fish or powershell.
    Completion(completion::CompletionArgs),
    /// Prints the version, commit, date and target of this vc; `--check` asks for a newer release.
    Version(version::VersionArgs),
    /// The test and api IDs, profiles and tags the completion scripts offer.
    #[command(name = "__complete", hide = true)]
    Complete(completion::CompleteArgs),
}

#[derive(Subcommand)]
enum SchemaCommand {
    /// Writes the JSON Schema of each kind of definition file.
    Export(schema::ExportArgs),
}

fn main() -> ExitCode {
    if let Some(failure) = vc_engine::launch_plugin(std::env::args_os()) {
        eprintln!("error: {failure}");
        return ExitCode::from(70);
    }
    let cli = Cli::parse();
    let result = panic::catch_unwind(AssertUnwindSafe(|| run(cli.command, cli.project.as_deref())));
    outcome::finish(result.unwrap_or_else(|_| Err(anyhow::anyhow!("vc stopped unexpectedly"))))
}

fn run(command: Command, project: Option<&Path>) -> anyhow::Result<Outcome> {
    match command {
        Command::Init(args) => init::run(&args, project),
        Command::Check(args) => check::run(&args, project),
        Command::Plan(args) => plan::run(&args, project),
        Command::Run(args) => run::run(&args, project),
        Command::Watch(args) => watch::run(&args, project),
        Command::List(args) => list::run(&args, project),
        Command::History(args) => history::run(&args, project),
        Command::Report(args) => report::run(&args, project),
        Command::Cache(args) => cache::run(&args, project),
        Command::Secrets(args) => secrets::run(&args),
        Command::New(args) => new::run(args, project),
        Command::Rename(args) => rename::run(&args, project),
        Command::Fmt(args) => fmt::run(&args, project),
        Command::Skip(args) => skip::skip(&args, project),
        Command::Unskip(args) => skip::unskip(&args, project),
        Command::Schema(SchemaCommand::Export(args)) => schema::export(&args, project),
        Command::Explain(args) => explain::run(&args, project),
        Command::Config(command) => explain::config(&command, project),
        Command::Call(args) => call::run(&args, project),
        Command::Import(args) => import::import(&args, project),
        Command::Sync(args) => import::sync(&args, project),
        Command::Approvals(args) => approvals::list(&args, project),
        Command::Approve(args) => approvals::approve(&args, project),
        Command::Alerts(args) => alerts::run(&args, project),
        Command::Load(args) => load::run(&args, project),
        Command::Migrate(command) => migrate::run(&command, project),
        Command::Plugin(args) => plugin::run(&args, project),
        Command::Mcp(args) => mcp::run(&args, project),
        Command::Sdk(command) => sdk::run(&command, project),
        Command::Build(args) => build::run(&args, project),
        Command::Tui(args) => tui::run(&args, project),
        Command::Ui(args) => ui::run(&args, project),
        Command::Mock(args) => mock::run(&args, project),
        Command::Demo(args) => demo::run(&args, project),
        Command::Guide(args) => guide::run(&args, project),
        Command::Completion(args) => completion::run(&args),
        Command::Version(args) => version::run(&args),
        Command::Complete(args) => completion::complete(&args, project),
    }
}
