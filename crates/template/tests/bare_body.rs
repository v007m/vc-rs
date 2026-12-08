#![cfg(test)]

use vc_diagnostics::Code;
use vc_model::{Part, Pos, ScalarSource, ScalarStyle, SourceFileId, SourceSpan, StringTable};
use vc_template::{Roots, parse};

/// The first reference of `text`, checked against `roots`.
fn checked(text: &str, roots: &Roots) -> Result<(), Box<vc_diagnostics::Diagnostic>> {
    let width = u32::try_from(text.len()).unwrap();
    let span = SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::new(1, 1 + width, text.len()));
    let mut strings = StringTable::new();
    let template = parse(text, ScalarSource { span, style: ScalarStyle::Plain }, &mut strings).unwrap();
    let Some(Part::Ref(reference)) = template.parts.first() else { panic!("no reference in {text}") };
    roots.check(reference, &strings)
}

#[test]
fn a_bare_body_in_save_is_response_body() {
    let found = checked("${body.id}", &Roots::new().with_call()).unwrap_err();
    assert_eq!(found.code, Code::V2105);
    assert!(found.help.iter().any(|help| help.contains("read under `response`")), "{:?}", found.help);
    let [fix] = found.fixes.as_slice() else { panic!("one fix: {:?}", found.fixes) };
    assert!(fix.certain);
    assert_eq!(fix.title, "Write `response.body`");
}

#[test]
fn a_bare_body_without_a_response_stays_unknown_without_a_fix() {
    let found = checked("${body.id}", &Roots::new()).unwrap_err();
    assert_eq!(found.fixes.len(), 0, "{:?}", found.fixes);
}
