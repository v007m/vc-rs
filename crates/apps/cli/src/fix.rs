//! `vc check --fix`: shows the certain fixes as a diff, applies them when confirmed, and checks
//! again (D88). A fix can sit inside text another fix rewrites, so the pass repeats on what was
//! written until no certain fix is left.

use vc_engine::{CheckRequest, Engine, EngineError, FixReport, NotApplied};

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
        report_not_applied(&fixed, &mut Vec::new());
        eprintln!("no certain fixes to apply");
        return Ok(check::outcome(&fixed.report));
    }
    changes::preview(&fixed.changes)?;
    report_not_applied(&fixed, &mut Vec::new());
    let wording = fixes(fixed.changes.titles.len());
    if !yes && !changes::confirm(&format!("Apply {wording}?"))? {
        eprintln!("nothing changed");
        return Ok(check::outcome(&fixed.report));
    }
    if let Err(outcome) = apply_all(engine, request, fixed)? {
        return Ok(outcome);
    }
    match engine.check(request) {
        Ok(report) => {
            check::print(&report, false)?;
            Ok(check::outcome(&report))
        }
        Err(error) => Ok(Outcome::Engine(error)),
    }
}

/// Writes `first`, then every later pass's fixes, previewed, until a pass finds none, saying
/// `✓ applied N fixes` after each pass that wrote. An error after a write says how many fixes
/// were written; the outcome that stops the run is the error.
fn apply_all(engine: &Engine, request: &CheckRequest, first: FixReport) -> anyhow::Result<Result<(), Outcome>> {
    let (mut count, mut shown) = (0, not_applied_lines(&first));
    let mut pass = first;
    for round in 1..=MAX_PASSES {
        if round > 1 {
            changes::preview(&pass.changes)?;
            report_not_applied(&pass, &mut shown);
        }
        if let Err(error) = engine.write(&pass.changes) {
            return Ok(Err(stopped(count, &error)));
        }
        count += pass.changes.titles.len();
        eprintln!("✓ applied {}", fixes(pass.changes.titles.len()));
        pass = match engine.fix(request) {
            Ok(next) => next,
            Err(error) => return Ok(Err(stopped(count, &error))),
        };
        if pass.changes.is_empty() {
            report_not_applied(&pass, &mut shown);
            return Ok(Ok(()));
        }
    }
    let message = format!("stopped after {}: {MAX_PASSES} passes of fixes left certain fixes to apply", fixes(count));
    let help = "a fix undoes another; run `vc check` and fix the file by hand";
    Ok(Err(Outcome::Helped(message, Some(help.to_owned()))))
}

/// The outcome of an error after `count` fixes were written: it says so, and never that nothing
/// was written.
fn stopped(count: usize, error: &EngineError) -> Outcome {
    if count == 0 {
        return Outcome::Engine(error.clone());
    }
    Outcome::Helped(format!("stopped after {}: {error}", fixes(count)), error.help())
}

/// One line for each fix left out, with why (D908, D953), unless `shown` has it already.
fn report_not_applied(fixed: &FixReport, shown: &mut Vec<String>) {
    for line in not_applied_lines(fixed) {
        if !shown.contains(&line) {
            eprintln!("{line}");
            shown.push(line);
        }
    }
}

fn not_applied_lines(fixed: &FixReport) -> Vec<String> {
    let line = |left: &NotApplied| format!("not applied: {} ({})", left.title, left.reason);
    fixed.not_applied.iter().map(line).collect()
}

fn fixes(count: usize) -> String {
    if count == 1 { "1 fix".to_owned() } else { format!("{count} fixes") }
}

#[cfg(test)]
mod tests {
    use vc_engine::EngineError;

    use super::stopped;
    use crate::Outcome;

    #[test]
    fn a_pass_that_wrote_is_reported_before_a_later_error() {
        let error = EngineError::Edit { reason: "the change would add error[V2101]".to_owned(), help: None };
        assert!(matches!(stopped(0, &error), Outcome::Engine(_)));
        let Outcome::Helped(message, _) = stopped(2, &error) else { panic!("expected a stop") };
        assert_eq!(message, "stopped after 2 fixes: the change would add error[V2101]");
    }
}
