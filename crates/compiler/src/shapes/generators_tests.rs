//! The four old kinds of a named generator are read as `fake:` calls (D854), reported as V1019,
//! and the fix gives a config with none; each lowers to a call that draws in range.

use vc_diagnostics::Code;
use vc_model::FileKind;
use vc_template::{Chance, FakeCx, FakeRegistry};

use crate::shapes::migrated_tests::{fixed, migrated};

const HEAD: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";

struct Counting(std::cell::Cell<u64>);

impl Chance for Counting {
    fn next_u64(&self) -> u64 {
        self.0.set(self.0.get().wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407));
        self.0.get() >> 7
    }
}

/// The text of the generator `id` after the fix, and what it draws on 40 draws.
fn drawn(old: &str, id: &str) -> (String, Vec<serde_json::Value>) {
    let (text, left) = fixed(FileKind::Config, &format!("{HEAD}generators:\n  - id: {id}\n    {old}\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    let call = text.lines().find_map(|line| line.trim().strip_prefix("fake: ")).expect("a fake key");
    let call = call.trim_matches('"');
    let fakes = FakeRegistry::builtin();
    let call = fakes.call(call).expect("a call");
    let chance = Counting(std::cell::Cell::new(7));
    let cx = FakeCx::new(&chance, 0);
    let values = (0..40).map(|_| fakes.generate(&call.name, &call.args, &cx).expect("draws")).collect();
    (text, values)
}

#[test]
fn from_reg_exp_is_string_from_reg_exp() {
    let (text, values) = drawn("fromRegExp: \"[A-Z]{3}-[0-9]{2}\"", "code");
    assert!(text.contains("fake: string.fromRegExp('[A-Z]{3}-[0-9]{2}')") && !text.contains("fromRegExp:"), "{text}");
    let shaped = |value: &serde_json::Value| {
        let text = value.as_str().unwrap_or_default();
        text.len() == 6 && text.as_bytes().get(3) == Some(&b'-')
    };
    assert!(values.iter().all(shaped), "{values:?}");
}

#[test]
fn one_of_is_array_element() {
    let (text, values) = drawn("oneOf: [PRIVATE, PUBLIC, 3]", "visibility");
    assert!(text.contains("helpers.arrayElement('PRIVATE', 'PUBLIC', 3)"), "{text}");
    let allowed = |value: &serde_json::Value| value == "PRIVATE" || value == "PUBLIC" || value == 3;
    assert!(values.iter().all(allowed), "{values:?}");
}

#[test]
fn int_is_number_int_with_its_bounds_or_defaults() {
    let (text, values) = drawn("int: {min: 3, max: 9}", "quantity");
    assert!(text.contains("fake: number.int(3, 9)"), "{text}");
    assert!(values.iter().all(|value| value.as_i64().is_some_and(|n| (3..=9).contains(&n))), "{values:?}");
    let (text, _) = drawn("int: {max: 5}", "upTo");
    assert!(text.contains("number.int(0, 5)"), "{text}");
    let (text, _) = drawn("int: {}", "any");
    assert!(text.contains("fake: number.int"), "{text}");
}

#[test]
fn lorem_is_lorem_words() {
    let (text, values) = drawn("lorem:\n      words: 4", "bio");
    assert!(text.contains("fake: lorem.words(4)"), "{text}");
    assert!(values.iter().all(|value| value.as_str().is_some_and(|text| text.split(' ').count() == 4)), "{values:?}");
}

#[test]
fn a_call_that_is_already_new_is_not_old_and_a_pattern_with_a_quote_is_left() {
    let new = format!("{HEAD}generators:\n  - id: quantity\n    fake: number.int(1, 5)\n");
    assert!(migrated(FileKind::Config, &new).1.is_empty());
    let quoted = format!("{HEAD}generators:\n  - id: odd\n    fromRegExp: \"it's\"\n");
    assert!(migrated(FileKind::Config, &quoted).1.iter().all(|found| found.code != Code::V1019));
}
