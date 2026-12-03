//! `vc check --fix`: shows the certain fixes as a diff, applies them when confirmed, and checks
//! again (D88). A fix can sit inside text another fix rewrites, so the pass repeats on what was
//! written until no certain fix is left.

use vc_engine::{CheckRequest, Engine, FixReport};

use crate::{Outcome, changes, check};

/// The most passes one run makes; a project that still has certain fixes after them has a fix
/// that undoes another.
const MAX_PASSES: usize = 8;

/// Exit 0 when the project has no errors afterwards, 2 when it still has some. With `yes` it
/// applies the fixes without asking.
pub fn run(engine: &Engine, request: &CheckRequest, yes: bool) -> anyhow::Result<Outcome> {
    let fixed = match engine.fix(request) {
        Ok(fixed) => fixed,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    if fixed.changes.is_empty() {
        check::print(&fixed.report, false)?;
        report_not_applied(&fixed);
        eprintln!("no certain fixes to apply");
        return Ok(check::outcome(&fixed.report));
    }
    changes::preview(&fixed.changes)?;
    report_not_applied(&fixed);
    let wording = fixes(fixed.changes.titles.len());
    if !yes && !changes::confirm(&format!("Apply {wording}?"))? {
        eprintln!("nothing changed");
        return Ok(check::outcome(&fixed.report));
    }
    match apply_all(engine, request, fixed)? {
        Ok(count) => eprintln!("✓ applied {}", fixes(count)),
        Err(outcome) => return Ok(outcome),
    }
    match engine.check(request) {
        Ok(report) => {
            check::print(&report, false)?;
            Ok(check::outcome(&report))
        }
        Err(error) => Ok(Outcome::Engine(error)),
    }
}

/// Writes `first`, then every later pass's fixes, previewed, until a pass finds none: the number
/// of fixes written, or the outcome that stops the run.
fn apply_all(engine: &Engine, request: &CheckRequest, first: FixReport) -> anyhow::Result<Result<usize, Outcome>> {
    let (mut count, mut pass) = (0, first);
    for round in 1..=MAX_PASSES {
        if round > 1 {
            changes::preview(&pass.changes)?;
        }
        if let Err(error) = engine.write(&pass.changes) {
            return Ok(Err(Outcome::Engine(error)));
        }
        count += pass.changes.titles.len();
        pass = match engine.fix(request) {
            Ok(next) => next,
            Err(error) => return Ok(Err(Outcome::Engine(error))),
        };
        if pass.changes.is_empty() {
            return Ok(Ok(count));
        }
    }
    let message = format!("{MAX_PASSES} passes of fixes left certain fixes to apply");
    let help = "a fix undoes another; run `vc check` and fix the file by hand";
    Ok(Err(Outcome::Helped(message, Some(help.to_owned()))))
}

/// One line for each fix left out because it would break its file (D908).
fn report_not_applied(fixed: &FixReport) {
    for title in &fixed.not_applied {
        eprintln!("not applied: {title} (it would break the file; make the change by hand)");
    }
}

fn fixes(count: usize) -> String {
    if count == 1 { "1 fix".to_owned() } else { format!("{count} fixes") }
}
