//! The old spelling of the load file's check scope (D882): read as `expect`, reported as V1019,
//! and the fix gives a file with none.

use vc_model::FileKind;

use crate::shapes::migrated_tests::{fixed, migrated};

const BODY: &str = "mix:\n  - {test: users.crud#getsUser, weight: 1}\nstages:\n  - {duration: 2s, users: 1}\n";

#[test]
fn checks_full_is_expect_all() {
    let (text, left) = fixed(FileKind::Load, &format!("{BODY}checks: full\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("expect: all") && !text.contains("checks"), "{text}");
}

#[test]
fn checks_api_is_expect_api() {
    let (text, left) = fixed(FileKind::Load, &format!("{BODY}checks: api\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("expect: api"), "{text}");
}

#[test]
fn the_new_spelling_is_not_old() {
    assert!(
        migrated(FileKind::Load, &format!("{BODY}expect: all\nthresholds:\n  iterations: {{$gte: 1}}\n")).1.is_empty()
    );
}
