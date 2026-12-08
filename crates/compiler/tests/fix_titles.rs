//! D962: a fix title is one of four verbs with its text in backticks: ``Write `x` ``,
//! ``Rename `a` to `b` ``, ``Drop `x` `` or ``Add `x` ``. Every fix of every golden case says so.

use std::error::Error;
use std::path::Path;

#[path = "common/compile.rs"]
mod compile;
#[path = "common/tree.rs"]
mod tree;

use compile::compile;
use tree::read_tree;

const VERBS: [&str; 4] = ["Write ", "Rename ", "Drop ", "Add "];

#[test]
fn a_fix_title_uses_one_of_four_verbs_and_quotes_its_text() -> Result<(), Box<dyn Error>> {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases");
    let (mut seen, mut bad) = (0, Vec::new());
    for entry in std::fs::read_dir(cases)? {
        let dir = entry?.path();
        let project = dir.join("project");
        let mut read = Vec::new();
        read_tree(&project, &project, &mut read)?;
        let compiled = compile(read);
        for diagnostic in compiled.diagnostics.iter() {
            for fix in &diagnostic.fixes {
                seen += 1;
                if !VERBS.iter().any(|verb| fix.title.starts_with(verb)) || !fix.title.contains('`') {
                    bad.push(format!("{}: {}", diagnostic.code, fix.title));
                }
            }
        }
    }
    assert!(seen > 0, "no golden case has a fix");
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{seen} fixes swept:\n{}", bad.join("\n"));
    Ok(())
}
