use indexmap::IndexMap;

use super::{Namespace, Part, Path, Reference, StatusPattern, Template, TemplateValue};
use crate::{Pos, SourceFileId, SourceSpan};

fn reference() -> Reference {
    let span = SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::START);
    Reference {
        ns: Namespace::Var,
        path: Path::default(),
        args: Vec::new(),
        pipes: Vec::new(),
        span,
        root_span: span,
        bare: false,
    }
}

#[test]
fn only_a_lone_reference_preserves_type() {
    let lone = Template { parts: vec![Part::Ref(reference())] };
    assert!(lone.preserves_type());
    assert_eq!(lone.single_ref(), Some(&reference()));
    let mixed = Template { parts: vec![Part::Literal("u-".into()), Part::Ref(reference())] };
    assert!(!mixed.preserves_type());
    assert_eq!(mixed.single_ref(), None);
    assert!(!Template::default().preserves_type());
}

#[test]
fn a_value_gives_the_references_anywhere_inside_it_in_order() {
    let mut env = reference();
    env.ns = Namespace::Env;
    let read = |reference: &Reference| TemplateValue::String(Template { parts: vec![Part::Ref(reference.clone())] });
    let map = IndexMap::from([("a".to_owned(), read(&env)), ("b".to_owned(), TemplateValue::Null)]);
    let changes = Box::new(TemplateValue::List(vec![read(&reference()), TemplateValue::Map(map)]));
    let base = Template { parts: vec![Part::Literal("x".into()), Part::Ref(env)] };
    let value = TemplateValue::Extend { base, changes, remove: Vec::new() };
    let namespaces: Vec<Namespace> = value.references().iter().map(|reference| reference.ns).collect();
    assert_eq!(namespaces, [Namespace::Env, Namespace::Var, Namespace::Env]);
    assert_eq!(TemplateValue::Bool(true).references(), Vec::<&Reference>::new());
}

#[test]
fn only_a_template_without_references_is_literal() {
    let written = Template { parts: vec![Part::Literal("data/a.csv".into())] };
    assert_eq!(written.as_literal(), Some("data/a.csv"));
    assert_eq!(Template::default().as_literal(), Some(""));
    let mixed = Template { parts: vec![Part::Literal("u-".into()), Part::Ref(reference())] };
    assert_eq!(mixed.as_literal(), None);
}

#[test]
fn status_patterns_match_codes_and_classes() {
    assert!(StatusPattern::Code(201).matches(201));
    assert!(!StatusPattern::Code(201).matches(200));
    assert!(StatusPattern::Class(2).matches(299));
    assert!(!StatusPattern::Class(2).matches(300));
    assert!(!StatusPattern::Class(2).matches(199));
    assert_eq!(
        (StatusPattern::Class(2).to_string(), StatusPattern::Code(101).to_string()),
        ("2xx".into(), "101".into())
    );
}

#[test]
fn grpc_codes_read_by_name_or_number_and_never_as_http() {
    let read = [
        ("NOT_FOUND", Some(StatusPattern::Grpc(5))),
        ("0", Some(StatusPattern::Grpc(0))),
        ("16", Some(StatusPattern::Grpc(16))),
    ];
    let refused = ["17", "05", "-1", "ok", "Ok", "+5", "", "OK "].map(|text| (text, None));
    for (text, pattern) in read.into_iter().chain(refused).chain([("200", Some(StatusPattern::Code(200)))]) {
        assert_eq!(StatusPattern::parse(text), pattern, "{text}");
    }
}

#[test]
fn a_grpc_code_matches_only_its_own_number_and_shows_its_name() {
    assert_eq!((StatusPattern::Grpc(5).matches(5), StatusPattern::Grpc(5).matches(500)), (true, false));
    assert_eq!((StatusPattern::Grpc(0).is_grpc(), StatusPattern::Code(200).is_grpc()), (true, false));
    assert_eq!(
        (StatusPattern::Grpc(14).to_string(), StatusPattern::Grpc(40).to_string()),
        ("UNAVAILABLE".to_owned(), "40".to_owned())
    );
}
