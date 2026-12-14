use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::json;
use vc_diagnostics::Code;
use vc_interfaces::{CommandError, CommandOutput, CommandRunner, CommandSpec, Secret, Secrets};
use vc_model::{
    ActionId, ActionKind, ActionOutcome, Check, CheckKind, CommandLine, CommandStep, Failure, Matcher, MatcherArg,
    MatcherCall, Origin, OwnerKey, TemplateValue,
};
use vc_testkit::FakeCommands;

use super::{CommandExecutor, CommandShell, cmd_word, last_lines, posix_word};
use crate::fixture::{self, Fixture};
use crate::{ActionExecutors, ActionKindTag, ActionReport, ActionRequest, Frame};

/// A runner that sends each spec it is given down a channel and answers each the same way.
fn runner(answer: Result<CommandOutput, CommandError>) -> (Arc<dyn CommandRunner>, Receiver<CommandSpec>) {
    let (ran, specs) = mpsc::channel();
    let fake = FakeCommands::new(move |spec| {
        ran.send(spec.clone()).ok();
        Some(answer.clone())
    });
    (Arc::new(fake), specs)
}

fn exiting(status: i32, stderr: &str) -> CommandOutput {
    let mut output = CommandOutput::new(Some(status), "out\n");
    output.stderr = stderr.as_bytes().to_vec();
    output
}

async fn run(mut fixture: Fixture, line: &str, runner: Arc<dyn CommandRunner>) -> ActionReport {
    let template = fixture.template(line);
    let action = fixture.action(ActionKind::Command(Box::new(CommandStep::shell(template))));
    execute(fixture, action, runner).await
}

async fn execute(fixture: Fixture, action: ActionId, runner: Arc<dyn CommandRunner>) -> ActionReport {
    let dot_env = vec![("FROM_DOTENV".to_owned(), "yes".to_owned())];
    execute_by(fixture, action, CommandExecutor::new(runner, PathBuf::from("/project"), dot_env)).await
}

async fn execute_by(fixture: Fixture, action: ActionId, executor: CommandExecutor) -> ActionReport {
    let executors = ActionExecutors::new().with(ActionKindTag::Command, Arc::new(executor));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    cx.executors.execute(request).await
}

fn failure(report: &ActionReport) -> Option<(&str, &str)> {
    report.outcome.failure().map(|failure: &Failure| (failure.code.as_deref().unwrap_or(""), failure.message.as_str()))
}

#[tokio::test]
async fn runs_the_line_in_the_root_with_values_quoted_and_vars_exported() {
    let mut fixture = Fixture::new();
    fixture.program.config.vars.values = fixture.vars(&[("userId", "it's; exit 7"), ("token", "${env.VC_NOT_SET_9Q}")]);
    let (commands, specs) = runner(Ok(exiting(0, "")));
    let report = run(fixture, "seed --user ${var.userId} && echo done", commands).await;
    assert_eq!(report.outcome, ActionOutcome::Passed);
    let spec = specs.try_recv().unwrap();
    let CommandShell { program, flag, word } = CommandShell::HOST;
    let line = format!("seed --user {} && echo done", word("it's; exit 7").unwrap_or_default());
    assert_eq!((spec.program.as_str(), spec.args.clone()), (program, vec![flag.to_owned(), line]));
    assert_eq!(spec.cwd, Some(PathBuf::from("/project")));
    let env = [("FROM_DOTENV", "yes"), ("VC_VAR_userId", "it's; exit 7"), ("VIB_VAR_userId", "it's; exit 7")]
        .map(|(k, v)| (k.to_owned(), v.to_owned()));
    assert_eq!(spec.env, env, "a var that does not render here is left out");
    assert_eq!((spec.timeout, spec.output_cap), (Duration::from_secs(30), 64 * 1024));
}

/// The spec `shell` runs `seed ${var.userId}` as, with the var set to `it's`.
async fn spec_through(shell: CommandShell) -> CommandSpec {
    let mut fixture = Fixture::new();
    fixture.program.config.vars.values = fixture.vars(&[("userId", "it's")]);
    let template = fixture.template("seed ${var.userId}");
    let action = fixture.action(ActionKind::Command(Box::new(CommandStep::shell(template))));
    let (commands, specs) = runner(Ok(exiting(0, "")));
    let executor = CommandExecutor::new(commands, PathBuf::from("/project"), Vec::new()).with_shell(shell);
    execute_by(fixture, action, executor).await;
    specs.try_recv().unwrap()
}

#[tokio::test]
async fn the_named_shell_wins_over_the_host_s() {
    let posix = spec_through(CommandShell::POSIX).await;
    assert_eq!((posix.program.as_str(), posix.args), ("sh", vec!["-c".to_owned(), r"seed 'it'\''s'".to_owned()]));
    let cmd = spec_through(CommandShell::CMD).await;
    assert_eq!((cmd.program.as_str(), cmd.args), ("cmd", vec!["/C".to_owned(), "seed \"it's\"".to_owned()]));
}

#[tokio::test]
async fn the_config_timeout_limits_the_command() {
    let mut fixture = Fixture::new();
    fixture.program.config.defaults.timeout = Some(vc_model::Duration::new(Duration::from_millis(250)));
    let (commands, specs) = runner(Ok(exiting(0, "")));
    run(fixture, "true", commands).await;
    assert_eq!(specs.try_recv().unwrap().timeout, Duration::from_millis(250));
}

#[tokio::test]
async fn the_action_s_own_timeout_wins_over_the_config_s() {
    let mut fixture = Fixture::new();
    fixture.program.config.defaults.timeout = Some(vc_model::Duration::new(Duration::from_millis(250)));
    let template = fixture.template("true");
    let action = fixture.action(ActionKind::Command(Box::new(CommandStep::shell(template))));
    fixture.action_mut(action).timeout = Some(vc_model::Duration::new(Duration::from_millis(400)));
    let (commands, specs) = runner(Ok(exiting(0, "")));
    execute(fixture, action, commands).await;
    assert_eq!(specs.try_recv().unwrap().timeout, Duration::from_millis(400));
}

#[tokio::test]
async fn a_non_zero_exit_fails_with_the_code_and_the_last_lines() {
    let stderr = (1..=25).map(|n| format!("line {n}\n")).collect::<Vec<_>>().concat();
    let (commands, _) = runner(Ok(exiting(3, &stderr)));
    let report = run(Fixture::new(), "migrate", commands).await;
    let (code, message) = failure(&report).unwrap();
    assert_eq!(code, Code::V5110.to_string());
    assert!(message.starts_with("the command exited with 3:\nline 6\n"), "{message}");
    assert!(message.ends_with("line 25"), "{message}");
    assert_eq!(report.outcome.failure().and_then(|failure| failure.action), Some(ActionId::new(0)));
}

#[tokio::test]
async fn stdout_is_shown_when_stderr_is_empty_and_a_signal_is_named() {
    let (commands, _) = runner(Ok(CommandOutput::new(None, "partial\n")));
    let report = run(Fixture::new(), "work", commands).await;
    assert_eq!(failure(&report).map(|(_, message)| message), Some("the command was ended by a signal:\npartial"));
    let (commands, _) = runner(Ok(exiting(1, " \n")));
    let report = run(Fixture::new(), "work", commands).await;
    assert_eq!(failure(&report).map(|(_, message)| message), Some("the command exited with 1:\nout"));
}

#[tokio::test]
async fn a_timeout_or_a_missing_shell_fails_with_its_code() {
    let after = Duration::from_millis(50);
    let (commands, _) = runner(Err(CommandError::TimedOut { program: "sh".into(), after }));
    let report = run(Fixture::new(), "sleep 5", commands).await;
    assert_eq!(failure(&report), Some((Code::V5104.to_string().as_str(), "command timeout 50ms: `sh` did not finish")));
    let (commands, _) = runner(Err(CommandError::NotFound { program: "sh".into() }));
    let report = run(Fixture::new(), "x", commands).await;
    assert_eq!(failure(&report).map(|(code, _)| code), Some(Code::V5110.to_string().as_str()));
}

#[tokio::test]
async fn a_value_that_does_not_render_runs_nothing() {
    let (commands, specs) = runner(Ok(exiting(0, "")));
    let report = run(Fixture::new(), "seed ${var.userId}", commands).await;
    assert_eq!(failure(&report), Some((Code::V5111.to_string().as_str(), "`var.userId` is not set")));
    assert!(specs.try_recv().is_err());
}

#[tokio::test]
async fn a_fake_var_the_line_draws_is_kept_for_the_instance() {
    let mut fixture = Fixture::new();
    fixture.program.config.vars.values = fixture.vars(&[("userId", "${fake.string.uuid}")]);
    let (commands, specs) = runner(Ok(exiting(0, "")));
    let report = run(fixture, "seed ${var.userId}", commands).await;
    let drawn = report.fakes.get("userId").and_then(|id| id.as_str()).unwrap_or_default().to_owned();
    assert_eq!(drawn.len(), 36, "{:?}", report.fakes);
    assert!(specs.try_recv().unwrap().args[1].contains(&drawn));
}

/// The step whose `args` are `args`, run in `dir` when one is given.
fn argv(fixture: &Fixture, args: &[&str], dir: Option<&str>) -> CommandStep {
    let line = CommandLine::Argv(args.iter().map(|arg| fixture.template(arg)).collect());
    CommandStep { line, dir: dir.map(|dir| fixture.template(dir)), ..CommandStep::default() }
}

/// The spec `step` runs as, and the report.
async fn spec_of(mut fixture: Fixture, step: CommandStep, shell: CommandShell) -> (Option<CommandSpec>, ActionReport) {
    let action = fixture.action(ActionKind::Command(Box::new(step)));
    let (commands, specs) = runner(Ok(exiting(0, "")));
    let executor = CommandExecutor::new(commands, PathBuf::from("/project"), Vec::new()).with_shell(shell);
    let report = execute_by(fixture, action, executor).await;
    (specs.try_recv().ok(), report)
}

#[tokio::test]
async fn args_run_with_no_shell_each_value_one_argument_in_the_dir_confined_to_the_root() {
    let mut fixture = Fixture::new();
    fixture.program.config.vars.values = fixture.vars(&[("userId", "it's; exit 7"), ("path", "tools")]);
    let step = argv(&fixture, &["seed", "--user", "${var.userId}"], Some("${var.path}/bin"));
    let (spec, report) = spec_of(fixture, step, CommandShell::POSIX).await;
    assert_eq!(report.outcome, ActionOutcome::Passed);
    let spec = spec.unwrap();
    assert_eq!(
        (spec.program.as_str(), spec.args.as_slice()),
        ("seed", ["--user".to_owned(), "it's; exit 7".to_owned()].as_slice())
    );
    assert_eq!((spec.cwd, spec.confined), (Some(PathBuf::from("/project/tools/bin")), Some(PathBuf::from("/project"))));
}

#[tokio::test]
async fn a_line_with_no_dir_runs_in_the_root_unconfined_and_empty_args_run_nothing() {
    let fixture = Fixture::new();
    let step = CommandStep::shell(fixture.template("true"));
    let (spec, _) = spec_of(fixture, step, CommandShell::POSIX).await;
    assert_eq!(spec.map(|spec| (spec.cwd, spec.confined)), Some((Some(PathBuf::from("/project")), None)));
    let fixture = Fixture::new();
    let (spec, report) = spec_of(fixture, argv(&Fixture::new(), &[], None), CommandShell::POSIX).await;
    assert_eq!(failure(&report).map(|(code, _)| code), Some(Code::V5111.to_string().as_str()));
    assert!(spec.is_none());
}

#[tokio::test]
async fn a_dir_that_renders_outside_the_root_is_v5140_and_runs_nothing() {
    for outside in ["../shared", "/etc", "a/../../b"] {
        let mut fixture = Fixture::new();
        fixture.program.config.vars.values = fixture.vars(&[("path", outside)]);
        let step = argv(&fixture, &["ls"], Some("${var.path}"));
        let (spec, report) = spec_of(fixture, step, CommandShell::POSIX).await;
        let message = format!("the folder `{outside}` is not inside the project");
        assert_eq!(failure(&report), Some((Code::V5140.to_string().as_str(), message.as_str())));
        assert!(spec.is_none(), "{outside}");
    }
    let (commands, _) = runner(Err(CommandError::Escaped { dir: "/project/out".into() }));
    let report = run(Fixture::new(), "ls", commands).await;
    assert_eq!(failure(&report).map(|(code, _)| code), Some(Code::V5140.to_string().as_str()), "a link leads out");
}

#[tokio::test]
async fn a_batch_file_s_args_refuse_what_cmd_acts_on_and_other_programs_take_them_as_they_are() {
    let mut fixture = Fixture::new();
    fixture.program.config.vars.values = fixture.vars(&[("name", "a&b")]);
    let step = argv(&fixture, &["seed.BAT", "${var.name}"], None);
    let (spec, report) = spec_of(fixture, step, CommandShell::CMD).await;
    assert_eq!(failure(&report).map(|(code, _)| code), Some(Code::V5111.to_string().as_str()));
    assert!(spec.is_none());
    let mut fixture = Fixture::new();
    fixture.program.config.vars.values = fixture.vars(&[("name", "a&b")]);
    let step = argv(&fixture, &["seed.exe", "${var.name}"], None);
    let (spec, _) = spec_of(fixture, step, CommandShell::CMD).await;
    assert_eq!(spec.map(|spec| spec.args), Some(vec!["a&b".to_owned()]));
}

#[tokio::test]
async fn the_step_s_env_goes_last_and_a_value_drawn_from_a_secret_is_hidden() {
    let mut fixture = Fixture::new();
    let mut step = CommandStep::shell(fixture.template("true"));
    step.env = fixture.templates(&[("TOKEN", "${secret.API_KEY | upper}"), ("PLAIN", "pl-${var.name}")]);
    fixture.program.config.vars.values = fixture.vars(&[("name", "kept")]);
    let action = fixture.action(ActionKind::Command(Box::new(step)));
    let mut secrets = Secrets::new();
    secrets.insert("API_KEY", Secret::new("sx7q-9vlk"));
    let (commands, specs) = runner(Ok(exiting(0, "")));
    let executor = CommandExecutor::new(commands, PathBuf::from("/project"), Vec::new());
    let cx = fixture.cx_with(
        ActionExecutors::new().with(ActionKindTag::Command, Arc::new(executor)),
        fixture::inputs(&[]).with_secrets(secrets),
    );
    let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    assert_eq!(cx.executors.execute(request).await.outcome, ActionOutcome::Passed);
    let env = specs.try_recv().unwrap().env;
    assert_eq!(env[env.len() - 2..], [("TOKEN".into(), "SX7Q-9VLK".into()), ("PLAIN".into(), "pl-kept".into())]);
    let shown = cx.redactor.text("got SX7Q-9VLK and pl-kept");
    assert!(!shown.contains("SX7Q-9VLK") && shown.contains("pl-kept"), "{shown}");
}

#[test]
fn debug_shows_the_root_and_not_the_env() {
    let (commands, _) = runner(Ok(exiting(0, "")));
    let executor = CommandExecutor::new(commands, PathBuf::from("/project"), vec![("TOKEN".into(), "s3cret".into())]);
    assert_eq!(format!("{executor:?}"), "CommandExecutor { root: \"/project\", .. }");
}

#[test]
fn a_posix_word_is_single_quoted_with_quotes_escaped() {
    assert_eq!(posix_word("a b; exit 7").unwrap(), "'a b; exit 7'");
    assert_eq!(posix_word("it's").unwrap(), r"'it'\''s'");
    assert_eq!(posix_word("$(rm -rf /)").unwrap(), "'$(rm -rf /)'");
    assert_eq!(posix_word("").unwrap(), "''");
}

#[test]
fn a_cmd_word_refuses_what_cmd_acts_on() {
    assert_eq!(cmd_word("a b;c").unwrap(), "\"a b;c\"");
    for bad in ["a&b", "a|b", "a<b", "a>b", "a^b", "%PATH%", "a!b", "a\"b", "(a)", "a\nb", "a\rb"] {
        let error = cmd_word(bad).unwrap_err();
        assert_eq!(error.code.as_deref(), Some(Code::V5111.to_string().as_str()), "{bad}");
    }
}

#[test]
fn the_last_lines_drop_the_final_break() {
    assert_eq!(last_lines("a\nb\nc\n", 2), "b\nc");
    assert_eq!(last_lines("a\nb\n", 5), "a\nb");
    assert_eq!(last_lines("only", 1), "only");
    assert_eq!(last_lines("", 3), "");
}

/// A check of `kind` written on `action`, holding `matcher`.
fn checking(action: ActionId, kind: CheckKind, matcher: Matcher) -> Check {
    Check { kind, target: None, matcher, origin: Origin::Action(action), span: fixture::span() }
}

/// `$contains: text`.
fn contains(fixture: &Fixture, text: &str) -> Matcher {
    let arg = MatcherArg::Value(fixture.value(text));
    Matcher::All(vec![MatcherCall { name: "contains".into(), arg, span: fixture::span() }])
}

/// A command answering `output` whose action has `checks` and saves `token` from its stdout.
async fn judged(output: CommandOutput, checks: impl FnOnce(&Fixture, ActionId) -> Vec<Check>) -> ActionReport {
    let mut fixture = Fixture::new();
    let action = fixture.action(ActionKind::Command(Box::new(CommandStep::shell(fixture.template("migrate")))));
    fixture.action_mut(action).expect.checks = checks(&fixture, action);
    fixture.action_mut(action).save.values = fixture.vars(&[("token", "${command.stdout | trim}")]);
    let (commands, _) = runner(Ok(output));
    execute(fixture, action, commands).await
}

#[tokio::test]
async fn its_checks_read_the_result_and_it_saves_from_stdout_once_they_hold() {
    let report = judged(exiting(0, "warn\n"), |fixture, action| {
        vec![
            checking(action, CheckKind::ExitCode, Matcher::Equals(TemplateValue::Number(0.into()))),
            checking(action, CheckKind::Stdout, contains(fixture, "out")),
            checking(action, CheckKind::Stderr, Matcher::Equals(fixture.value("warn\n"))),
        ]
    })
    .await;
    assert_eq!(report.outcome, ActionOutcome::Passed);
    assert!(report.checks.iter().all(|check| check.passed) && report.checks.len() == 3, "{:#?}", report.checks);
    assert_eq!(report.saved.get("token"), Some(&json!("out")));
}

#[tokio::test]
async fn an_exit_code_check_decides_a_nonzero_exit_and_a_failed_check_saves_nothing() {
    let three = |_: &Fixture, action| {
        vec![checking(action, CheckKind::ExitCode, Matcher::Equals(TemplateValue::Number(3.into())))]
    };
    let report = judged(exiting(3, "going down"), three).await;
    assert_eq!((report.outcome.clone(), report.saved.get("token")), (ActionOutcome::Passed, Some(&json!("out"))));
    let report = judged(exiting(4, ""), three).await;
    assert_eq!(failure(&report), Some(("V5101", "expect.exitCode: expected 3, got 4")));
    assert!(report.saved.is_empty(), "{:?}", report.saved);
    let unchecked = judged(exiting(3, "going down"), |fixture, action| {
        vec![checking(action, CheckKind::Stdout, contains(fixture, "out"))]
    })
    .await;
    assert_eq!(failure(&unchecked).map(|(code, _)| code), Some("V5110"));
    assert!(unchecked.checks.is_empty(), "a nonzero exit with no exit code check judges nothing");
}

#[tokio::test]
async fn a_signal_reads_as_a_null_exit_code() {
    let null = |_: &Fixture, action| vec![checking(action, CheckKind::ExitCode, Matcher::Equals(TemplateValue::Null))];
    let report = judged(CommandOutput::new(None, "out\n"), null).await;
    assert_eq!(report.outcome, ActionOutcome::Passed, "{:#?}", report.checks);
}

#[tokio::test]
async fn a_secret_in_stdout_is_masked_in_a_failed_check_but_saved_as_is() {
    let mut fixture = Fixture::new();
    let mut step = CommandStep::shell(fixture.template("echo"));
    step.env = fixture.templates(&[("TOKEN", "${secret.API_KEY}")]);
    let action = fixture.action(ActionKind::Command(Box::new(step)));
    let equals = Matcher::Equals(fixture.value("nope"));
    fixture.action_mut(action).expect.checks = vec![checking(action, CheckKind::Stdout, equals)];
    let mut secrets = Secrets::new();
    secrets.insert("API_KEY", Secret::new("sx7q-9vlk"));
    let (commands, _) = runner(Ok(CommandOutput::new(Some(0), "key sx7q-9vlk\n")));
    let executor = CommandExecutor::new(commands, PathBuf::from("/project"), Vec::new());
    let cx = fixture.cx_with(
        ActionExecutors::new().with(ActionKindTag::Command, Arc::new(executor)),
        fixture::inputs(&[]).with_secrets(secrets),
    );
    let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let report = cx.executors.execute(request).await;
    let (code, message) = failure(&report).unwrap();
    assert_eq!(code, "V5101");
    assert!(!message.contains("sx7q-9vlk") && !format!("{:?}", report.checks).contains("sx7q-9vlk"), "{message}");
}
