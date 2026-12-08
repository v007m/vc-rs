//! `vc version`: the build `vc --version` describes (D1020), and with `--check`, whether a newer
//! release is out (D1021). Nothing else in vc looks for updates, and nothing turns it on.

use std::env;
use std::io::Write;

use clap::Args;
use vc_engine::EngineBuilder;

use crate::Outcome;
use crate::stdout;

/// What `vc --version` and `vc version` print after `vc `: the version, then the commit, its date
/// and the target the binary was built from (`build.rs`). `vc -V` prints the version alone.
pub const LONG: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\ncommit: ",
    env!("VIBRANIUM_BUILD_COMMIT"),
    "\ndate: ",
    env!("VIBRANIUM_BUILD_DATE"),
    "\ntarget: ",
    env!("VIBRANIUM_BUILD_TARGET"),
);

/// Where every way to install or upgrade vc is listed.
const INSTALL: &str = "https://v007m.github.io/vc-rs/start/install/";

#[derive(Args)]
pub struct VersionArgs {
    /// Also asks GitHub whether a newer release is out. vc never checks on its own.
    #[arg(long)]
    check: bool,
}

pub fn run(args: &VersionArgs) -> anyhow::Result<Outcome> {
    writeln!(stdout::out(), "vc {LONG}")?;
    if !args.check {
        return Ok(Outcome::Done);
    }
    let current = env!("CARGO_PKG_VERSION");
    let engine = match EngineBuilder::new(env::current_dir()?).build() {
        Ok(engine) => engine,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let line = match runtime.block_on(engine.newer_release(current)) {
        Ok(Some(latest)) => format!("vc {latest} is out (this is {current}); to upgrade, see {INSTALL}"),
        Ok(None) => format!("vc {current} is the latest release"),
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    writeln!(stdout::out(), "{line}")?;
    Ok(Outcome::Done)
}
