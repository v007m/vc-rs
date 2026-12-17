//! Every code has an explain page, `crates/diagnostics/explain/<code>.md`, built into the
//! binary, and the examples of the V1–V3 pages do what the page says (V4 lints and V5 run-time
//! results are not reported by `check`).
//!
//! A page starts with `# <code>: <title>` (the code's title), then one paragraph, then a
//! `## Wrong` and a `## Right` section. Each section is a small project: one fenced block per
//! file, whose first line is `# file: <path>` (relative to the project root; the line itself is
//! not part of the file). A project without a `vibranium.config.yaml` gets one with a default
//! profile. The wrong project must report the code; the right one must report neither the code
//! nor any error. Both are checked through the engine on 2026-11-03, so V1012 (a file discovery
//! cannot read) and V3104 (an expired skip) can be shown too.
//!
//! A V5 page's projects are wrong only when they run, so `check` reports nothing on them (but for what
//! a project cannot hold, [`unheld_on_a_v5_page`]).
//!
//! A [`PENDING`] code's examples need an api `type` that has not landed yet, so its wrong
//! example is held to having an error until it reports the code.
//!
//! A page's project has no files on disk, so every `http.tls` file it names is missing: a V2011
//! and a V2004 for one is never held against a right example, and the [`ON_DISK`] codes, about what such a file
//! holds, are confirmed by the engine's `check_tls` tests and the CLI's `mtls_check` tests.

#[path = "support/docs.rs"]
mod docs;
mod support;

use std::fs;
use std::path::PathBuf;

use support::Outcome;
use vc_diagnostics::{Code, Diagnostic, Diagnostics, Severity};

/// The languages an example block may be written in: `ts` is a hook's, `dotenv` is `.env.schema`'s,
/// `graphql` is a GraphQL document's or schema's, `proto` a Protocol Buffers file's.
const LANGUAGES: [&str; 6] = ["yaml", "json", "ts", "dotenv", "graphql", "proto"];

fn page_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../diagnostics/explain")
}

fn page(code: Code) -> Outcome<String> {
    Ok(fs::read_to_string(page_dir().join(format!("{code}.md")))?)
}

/// Every code with a page.
fn paged() -> impl Iterator<Item = Code> {
    Code::ALL.iter().copied()
}

/// The codes whose examples need an api `type` that has not landed (#90): `http` takes every
/// key, so V2213 is reported once `graphql` is. A code leaves the list when its example reports it.
const PENDING: [Code; 0] = [];

/// The codes reserved before the check that reports them lands (spec review P0): their pages show
/// the planned wrong and right spelling and are not held to `check`. A code leaves the list when
/// its package makes its wrong example report it. The model scores' codes (E6, #177) wait for
/// their link checks; V5148 also waits for `ai.budget` in the config.
const RESERVED: [Code; 7] = [Code::V2219, Code::V2220, Code::V2221, Code::V4025, Code::V5147, Code::V5148, Code::V5149];

/// The codes about what an `http.tls` file holds, which a page's project cannot write out.
const ON_DISK: [Code; 4] = [Code::V2011, Code::V2012, Code::V3107, Code::V3108];

/// The codes about what an installed plugin's manifest asks for and `vibranium.lock` grants, which
/// a page's project cannot hold: the engine e2e tests report them (`plugin_types`).
const INSTALLED: [Code; 2] = [Code::V2326, Code::V2327];

/// Whether `found` is about an `http.tls` file a page's project cannot hold: a `{$file}` that is
/// not in the project (V2004, D875), or one the run cannot read (V2011).
fn unheld(found: &Diagnostic) -> bool {
    matches!(found.code, Code::V2011 | Code::V2004)
}

/// The codes whose examples `check` can confirm.
fn explained() -> impl Iterator<Item = Code> {
    paged().filter(|code| {
        let held = !ON_DISK.contains(code) && !INSTALLED.contains(code);
        code.number() < 4000 && held && !PENDING.contains(code) && !RESERVED.contains(code)
    })
}

/// The files of the section headed `## <section>`.
fn project(page: &str, section: &str) -> Outcome<Vec<(String, String)>> {
    let blocks = support::blocks(page).into_iter().filter(|(heading, _, _)| heading == section);
    let file = |(_, _, block): (String, String, support::Block)| -> Outcome<(String, String)> {
        if !LANGUAGES.contains(&block.info.as_str()) {
            return Err(format!("the block at line {} in {section} is `{}`", block.line, block.info).into());
        }
        let path = block
            .first
            .strip_prefix("# file: ")
            .ok_or_else(|| format!("the block at line {} in {section} has no `# file:` line", block.line))?;
        Ok((path.to_owned(), block.body))
    };
    blocks.map(file).collect()
}

fn codes(diagnostics: &Diagnostics) -> Vec<Code> {
    diagnostics.iter().map(|diagnostic| diagnostic.code).collect()
}

#[test]
fn every_code_has_a_page_and_every_page_a_code() -> Outcome<()> {
    let entries = fs::read_dir(page_dir())?.collect::<Result<Vec<_>, _>>()?;
    let mut pages: Vec<String> = entries.iter().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    pages.sort();
    let expected: Vec<String> = paged().map(|code| format!("{code}.md")).collect();
    assert_eq!(pages, expected);
    Ok(())
}

#[test]
fn each_page_is_titled_with_its_code_and_built_in() -> Outcome<()> {
    for code in paged() {
        let page = page(code)?;
        assert_eq!(page.lines().next(), Some(format!("# {code}: {}", code.title()).as_str()));
        assert_eq!(code.explanation(), Some(page.as_str()), "{code} is in the binary");
    }
    Ok(())
}

/// What is wrong with `code`'s examples, if anything.
fn misfit(code: Code) -> Outcome<Option<String>> {
    let page = page(code)?;
    let wrong = support::check(&project(&page, "Wrong")?)?.diagnostics;
    if !codes(&wrong).contains(&code) {
        return Ok(Some(format!("{code}: the wrong example reports {:?}", codes(&wrong))));
    }
    let right = support::check(&project(&page, "Right")?)?.diagnostics;
    let bad = right.iter().any(|found| !unheld(found) && (found.code == code || found.severity == Severity::Error));
    Ok(bad.then(|| format!("{code}: the right example reports {:?}", codes(&right))))
}

#[test]
fn each_wrong_example_reports_its_code_and_each_right_example_does_not() -> Outcome<()> {
    let misfits: Vec<String> = explained().map(misfit).collect::<Outcome<Vec<_>>>()?.into_iter().flatten().collect();
    assert!(misfits.is_empty(), "{misfits:#?}");
    Ok(())
}

#[test]
fn a_pending_wrong_example_has_an_error_but_not_yet_its_code() -> Outcome<()> {
    for code in PENDING {
        let wrong = support::check(&project(&page(code)?, "Wrong")?)?.diagnostics;
        assert!(!codes(&wrong).contains(&code), "{code} is reported now; take it off PENDING");
        assert!(wrong.has_errors(), "{code}: the wrong example reports {:?}", codes(&wrong));
    }
    Ok(())
}

#[test]
fn an_on_disk_codes_examples_report_only_their_missing_files() -> Outcome<()> {
    for code in ON_DISK {
        for section in ["Wrong", "Right"] {
            let found = support::check(&project(&page(code)?, section)?)?.diagnostics;
            assert!(!found.is_empty() && found.iter().all(unheld), "{code} {section}: {:?}", codes(&found));
        }
    }
    Ok(())
}

/// The lints a right example must not trigger: it is the model of what to write, so it has no path
/// starting with `$` (V4016), no example column hidden by a var (V4019), and no `VIB_*` or unread
/// `VC_*` variable (V4018, V4020).
const LINTS: [Code; 4] = [Code::V4016, Code::V4018, Code::V4019, Code::V4020];

/// The lints among [`LINTS`] that `check` reports on `code`'s right example; none, and no check,
/// for a page whose right section is not a project (a V5 page shows a terminal).
fn lints_on_right(code: Code) -> Outcome<Option<Vec<Code>>> {
    let Ok(files) = project(&page(code)?, "Right") else { return Ok(None) };
    let right = support::check(&files)?.diagnostics;
    Ok(Some(codes(&right).into_iter().filter(|found| LINTS.contains(found)).collect()))
}

#[test]
fn no_right_example_triggers_a_name_or_variable_lint() -> Outcome<()> {
    let (mut found, mut checked) = (Vec::new(), 0);
    for code in paged() {
        let Some(lints) = lints_on_right(code)? else { continue };
        checked += 1;
        if !lints.is_empty() {
            found.push(format!("{code}: the right example reports {lints:?}"));
        }
    }
    assert!(checked > 100, "only {checked} right examples are projects");
    assert!(found.is_empty(), "{found:#?}");
    Ok(())
}

#[test]
fn the_lint_check_sees_a_right_example_that_hides_an_example_column() -> Outcome<()> {
    let files = [(
        "services/a/a.test.yaml".to_owned(),
        "tests:\n  - id: getsIt\n    call: a#x\n    vars: {n: 1}\n    examples:\n      - {n: 2}\n".to_owned(),
    )];
    let api = ("services/a/a.api.yaml".to_owned(), "apis:\n  - id: x\n    path: /x\n".to_owned());
    let found = codes(&support::check(&[api, files[0].clone()])?.diagnostics);
    assert!(found.contains(&Code::V4019), "{found:?}");
    Ok(())
}

/// What a page's project cannot hold, beyond the files of [`unheld`]: whether a plugin is approved
/// (V5120) is kept on the machine that runs, not in the project.
/// A missing `$file` or hook that is a root folder nested under `services/<service>/` is not
/// excused: it is the path written from the wrong folder, as in a page that gives a hook as
/// `hooks/checks.ts` from a test file.
fn unheld_on_a_v5_page(found: &Diagnostic) -> bool {
    let nested = found.primary.text.strip_prefix("no file at ").is_some_and(docs::nested_root_folder);
    (unheld(found) && !nested) || found.code == Code::V5120
}

/// The diagnostics `check` reports on `code`'s `section` project, when it is a project, but for
/// those its project cannot hold; none for a page whose section is not one.
fn reports_on(code: Code, section: &str) -> Outcome<Option<Vec<String>>> {
    let Ok(files) = project(&page(code)?, section) else { return Ok(None) };
    let report = support::check(&files)?.diagnostics;
    let kept = report.iter().filter(|found| !unheld_on_a_v5_page(found));
    Ok(Some(kept.map(|found| format!("{} {}", found.code, found.message)).collect()))
}

#[test]
fn a_v5_pages_projects_check_clean() -> Outcome<()> {
    let (mut found, mut checked) = (Vec::new(), 0);
    for code in paged().filter(|code| code.number() >= 5000 && !RESERVED.contains(code)) {
        for section in ["Wrong", "Right"] {
            let Some(said) = reports_on(code, section)? else { continue };
            checked += 1;
            if !said.is_empty() {
                found.push(format!("{code} {section}: {said:?}"));
            }
        }
    }
    assert!(checked > 20, "only {checked} V5 sections are projects");
    assert!(found.is_empty(), "a V5 page's project is wrong only when it runs, so `check` is clean:\n{found:#?}");
    Ok(())
}
