#![cfg(test)]

use vc_diagnostics::Code;
use vc_model::{Namespace, Part, Pos, Reference, ScalarSource, ScalarStyle, SourceFileId, SourceSpan, StringTable};
use vc_template::{Roots, parse};

/// The first reference of `text`.
fn first(text: &str, strings: &mut StringTable) -> Reference {
    let width = u32::try_from(text.len()).unwrap();
    let span = SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::new(1, 1 + width, text.len()));
    let template = parse(text, ScalarSource { span, style: ScalarStyle::Plain }, strings).unwrap();
    let Some(Part::Ref(reference)) = template.parts.first() else { panic!("no reference in {text}") };
    reference.clone()
}

/// The first reference of `text`, checked against `roots`.
fn checked(text: &str, roots: &Roots) -> Result<(), Box<vc_diagnostics::Diagnostic>> {
    let mut strings = StringTable::new();
    roots.check(&first(text, &mut strings), &strings)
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

#[test]
fn only_a_bare_body_where_every_root_is_read_is_a_close_root() {
    let mut strings = StringTable::new();
    let (bare, under_step) = (first("${body.id}", &mut strings), first("${step.body.id}", &mut strings));
    let roots = Roots::new().with_call();
    let found = roots.close_root(&bare, &strings).expect("a bare body is the reply's");
    assert_eq!((found.code, found.message.as_str()), (Code::V2105, "`body` is not available here"));
    assert!(roots.close_root(&under_step, &strings).is_none(), "`step.body` names a step");
    let only = roots.only(&[Namespace::Var], "read before the run");
    assert!(only.close_root(&bare, &strings).is_none(), "a spot read before the run has no reply");
}
