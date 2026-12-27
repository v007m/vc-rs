//! The memo's key is what the link read (D1764, D1765): another day or another listed file hits
//! unless one of the link's reads would answer differently, and a hit always equals a fresh link.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use vc_model::{Date, SourcePath};

use super::{Outcome, base, hits, misses, serialized, settled, source, warm};
use crate::{CompileCache, CompileInput, compile};

const TESTS: &str = "services/users/crud.test.yaml";

/// [`base`] with a test file skipped until `until`, compiled on `today`.
fn skipped(until: &str, today: &str) -> CompileInput {
    let mut input = base();
    let text =
        format!("tests:\n  - id: getsUser\n    call: users#getUser\n    skip: {{reason: down, until: {until}}}\n");
    input.files.push(source(TESTS, &text, 5));
    input.today = Date::parse(today);
    input
}

/// Whether the cache a compile of `first` leaves hits for `then`, and the compile it gives
/// equals one with no cache.
fn hit_after(first: &CompileInput, then: &CompileInput) -> bool {
    let warm = compile(first.clone());
    let cold = compile(then.clone());
    let again = compile(CompileInput { previous: warm.cache.clone(), ..then.clone() });
    assert_eq!(serialized(&again), serialized(&cold));
    hits(&warm.cache, &cold, then)
}

#[test]
fn another_day_hits_unless_a_dated_setting_reads_it_otherwise() {
    let previous = warm();
    for today in [Date::parse("2027-01-01"), None] {
        let input = CompileInput { today, ..base() };
        assert!(hits(&previous, &compile(input.clone()), &input), "nothing is dated: {today:?}");
    }
    let pending = skipped("2026-11-10", "2026-11-03");
    let cases = [("2026-11-09", true), ("2026-11-10", true), ("2026-11-11", false)];
    for (today, hit) in cases {
        assert_eq!(hit_after(&pending, &skipped("2026-11-10", today)), hit, "a skip until 11-10 on {today}");
    }
    assert!(hit_after(&pending, &CompileInput { today: None, ..pending.clone() }), "no date expires nothing");
    let expired = skipped("2026-11-01", "2026-11-03");
    let cases = [("2026-11-03", true), ("2026-11-04", false), ("2026-11-02", false)];
    for (today, hit) in cases {
        assert_eq!(hit_after(&expired, &skipped("2026-11-01", today)), hit, "an expired skip names {today}");
    }
}

#[test]
fn an_unrelated_file_hits_and_one_the_link_reads_misses() {
    let previous = warm();
    let listed = |extra: &[&str]| {
        let mut assets = base().assets.unwrap_or_default();
        assets.extend(extra.iter().map(|path| SourcePath::new(path).unwrap()));
        CompileInput { assets: Some(assets), ..base() }
    };
    for unrelated in [&["reports/run.html", "notes.txt.swp"][..], &[]] {
        let input = listed(unrelated);
        assert!(hits(&previous, &compile(input.clone()), &input), "{unrelated:?}");
    }
    let removed = CompileInput { assets: Some(BTreeSet::new()), ..base() };
    assert!(hits(&previous, &compile(removed.clone()), &removed), "the unread data/users.csv is gone");
    misses(|input| input.assets = None);
    misses(|input| input.assets = listed(&["datasets/cities.csv"]).assets);
    misses(|input| input.assets = listed(&["rubrics/tone.yaml"]).assets);
}

/// How many variations of a case hit, of how many.
type Counted = Result<(usize, usize), Box<dyn std::error::Error>>;

/// A file no case names, added to the listing.
const UNRELATED: &str = "zz-unrelated/report.html";

/// For the project at `dir`, with a file added to the listing and with each listed file taken
/// out: a hit gives what a fresh link gives. How many of the variations hit, of how many.
fn perturbed_hits_equal_a_fresh_link(dir: &Path) -> Counted {
    let (input, fresh) = settled(dir)?;
    let Some(assets) = input.assets.clone().filter(|_| fresh.program.is_some()) else { return Ok((0, 0)) };
    let mut variations = vec![assets.iter().cloned().chain([SourcePath::new(UNRELATED)?]).collect::<BTreeSet<_>>()];
    variations.extend(assets.iter().map(|out| assets.iter().filter(|path| *path != out).cloned().collect()));
    let mut hit = 0;
    for listed in &variations {
        let then = CompileInput { assets: Some(listed.clone()), previous: CompileCache::new(), ..input.clone() };
        let cold = compile(then.clone());
        let again = compile(CompileInput { previous: fresh.cache.clone(), ..then.clone() });
        assert_eq!(serialized(&again), serialized(&cold), "{} listing {listed:?}", dir.display());
        hit += usize::from(hits(&fresh.cache, &cold, &then));
    }
    Ok((hit, variations.len()))
}

#[test]
fn a_hit_after_a_listing_change_equals_a_fresh_link_for_every_golden_case() -> Outcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cases = fs::read_dir(root.join("tests/cases"))?
        .map(|entry| entry.map(|entry| entry.path().join("project")))
        .collect::<Result<Vec<_>, _>>()?;
    cases.sort();
    let (mut hit, mut tried) = (0, 0);
    for case in cases {
        let (found, made) = perturbed_hits_equal_a_fresh_link(&case)?;
        (hit, tried) = (hit + found, tried + made);
    }
    assert!(tried > 0 && hit > 0, "{hit} of {tried} variations hit");
    Ok(())
}
