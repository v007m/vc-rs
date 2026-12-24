#![cfg(test)]

//! `CelCompiler::check_seen`: one parse per expression text across a compile (#160), with
//! every result the same as `check` gives.

use vc_model::{CelSource, Pos, ScalarStyle, SourceFileId, SourceSpan, StringTable};
use vc_template::{CelCompiler, CelMemo, Roots, TemplateError};

/// `text` written at byte `at` of line `line` in file `file`.
fn at(text: &str, (file, line, at): (u32, u32, usize)) -> CelSource {
    let width = u32::try_from(text.chars().count()).unwrap();
    let span =
        SourceSpan::new(SourceFileId::new(file), Pos::new(line, 7, at), Pos::new(line, 7 + width, at + text.len()));
    CelSource { text: text.into(), span, style: ScalarStyle::Plain }
}

#[test]
fn a_text_seen_before_gives_what_check_gives_with_its_own_spans() {
    let compiler = CelCompiler::new();
    let roots = Roots::new().with_call();
    let (mut strings, mut memo) = (StringTable::new(), CelMemo::default());
    let text = "size(response.body.items) <= var.page";
    for place in [(0, 3, 40), (1, 9, 120), (0, 3, 40)] {
        let source = at(text, place);
        let seen = compiler.check_seen(&source, &roots, (&mut strings, &mut memo)).unwrap();
        let fresh = compiler.check(&source, &roots, &mut strings).unwrap();
        assert_eq!(seen, fresh, "{place:?}");
        assert_eq!(seen.refs[0].span.start.offset, place.2 + 5, "{place:?}");
    }
}

#[test]
fn a_text_that_fails_fails_again_at_each_place_it_is_written() {
    let compiler = CelCompiler::new();
    let (mut strings, mut memo) = (StringTable::new(), CelMemo::default());
    let text = "response.body.id ==";
    for place in [(0, 1, 0), (2, 4, 30)] {
        let found = compiler.check_seen(&at(text, place), &Roots::new().with_call(), (&mut strings, &mut memo));
        let Err(TemplateError::Syntax(diagnostic)) = found else { panic!("{found:?}") };
        assert_eq!(diagnostic.primary.span.file, SourceFileId::new(place.0));
    }
}

#[test]
fn roots_are_judged_where_each_copy_is_written() {
    let compiler = CelCompiler::new();
    let (mut strings, mut memo) = (StringTable::new(), CelMemo::default());
    let text = "response.status == 200";
    let called = compiler.check_seen(&at(text, (0, 1, 0)), &Roots::new().with_call(), (&mut strings, &mut memo));
    assert!(called.is_ok(), "{called:?}");
    let before = compiler.check_seen(&at(text, (0, 2, 9)), &Roots::new(), (&mut strings, &mut memo));
    assert!(matches!(before, Err(TemplateError::Syntax(_))), "{before:?}");
}
