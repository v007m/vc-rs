use std::sync::{Arc, mpsc};

use vc_interfaces::{CommandOutput, CommandRunner, CommandSpec, Environment};
use vc_testkit::{FakeCommands, FakeVcs, MemoryEnvironment};

use super::{LoginVars, applied};
use crate::Engine;
use crate::sample::builder;

fn vars(pairs: &[(&str, &str)]) -> LoginVars {
    pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// The login shell's variables, as the desktop reads them.
fn login() -> LoginVars {
    vars(&[("PATH", "/opt/homebrew/bin:/usr/bin"), ("SHOP_TOKEN", "from-login")])
}

/// An engine over a process environment of `HOME` and a bare `PATH`, with the login variables,
/// whose programs send the variables they were given to the receiver.
fn engine() -> (Engine, mpsc::Receiver<LoginVars>) {
    let (seen, given) = mpsc::channel();
    let commands = FakeCommands::new(move |spec: &CommandSpec| {
        drop(seen.send(spec.env.clone()));
        Some(Ok(CommandOutput::new(Some(0), "")))
    });
    let process = MemoryEnvironment::new(&[("PATH", "/usr/bin"), ("HOME", "/Users/me")]);
    let engine = builder(FakeVcs::default())
        .environment(Arc::new(process))
        .commands(Arc::new(commands))
        .login_environment(login())
        .build()
        .unwrap();
    (engine, given)
}

#[test]
fn the_login_shells_variables_lie_over_the_process_environment() {
    let (engine, _) = engine();
    let environment = engine.environment.clone().unwrap();
    assert_eq!(environment.var("PATH").as_deref(), Some("/opt/homebrew/bin:/usr/bin"));
    assert_eq!(environment.var("SHOP_TOKEN").as_deref(), Some("from-login"), "`${{env.X}}` and env secrets read it");
    assert_eq!(environment.var("HOME").as_deref(), Some("/Users/me"), "the process's own stay");
}

#[tokio::test]
async fn every_program_gets_the_login_variables_under_its_own() {
    let (engine, given) = engine();
    let mut spec = CommandSpec::new("node", ["--version"]);
    spec.env = vars(&[("PATH", "/project/bin")]);
    engine.commands.run(&spec).await.unwrap();
    let expected =
        vars(&[("PATH", "/opt/homebrew/bin:/usr/bin"), ("SHOP_TOKEN", "from-login"), ("PATH", "/project/bin")]);
    assert_eq!(given.recv().unwrap(), expected, "the spec's own PATH comes last, so it wins");
}

#[test]
fn without_login_variables_the_ports_are_the_ones_given() {
    let environment: Arc<dyn Environment> = Arc::new(MemoryEnvironment::new(&[("A", "1")]));
    let commands: Arc<dyn CommandRunner> = Arc::new(FakeCommands::new(|_| None));
    let (kept, runner) = applied(None, (Some(Arc::clone(&environment)), Arc::clone(&commands)));
    assert!(Arc::ptr_eq(&kept.unwrap(), &environment));
    assert!(Arc::ptr_eq(&runner, &commands));
}
