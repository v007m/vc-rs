use super::{Scope, Shape, Ty, Unit, key};
use vc_diagnostics::Code;

fn inner() -> &'static Shape {
    const SHAPE: Shape = Shape::new("inner", "", &[key("x", Ty::Int)]);
    &SHAPE
}

#[test]
fn keys_come_from_the_shape_and_its_mixins() {
    const KEYS: &[super::Key] = &[key("a", Ty::Text).required().default("1").doc("d").example("e")];
    let shape = Shape::new("outer", "", KEYS).mixins(&[inner]).one_of(&["a", "x"], Code::V2201);
    assert_eq!(shape.all_keys().map(|k| k.name).collect::<Vec<_>>(), ["a", "x"]);
    assert!(shape.find("x").is_some() && shape.find("y").is_none());
    let a = shape.find("a").unwrap();
    assert!(a.required && a.default == Some("1") && a.doc == "d" && a.example == Some("e"));
    assert_eq!(shape.one_of.unwrap().keys, ["a", "x"]);
}

#[test]
fn types_describe_themselves() {
    assert_eq!(Ty::List(&Ty::Text).describe(), "list of text");
    assert_eq!(Ty::Obj(inner).describe(), "inner");
    assert_eq!(Ty::Enum(&["api", "full"]).describe(), "one of api, full");
    assert_eq!(Ty::Either(&[Ty::Int, Ty::Duration]).describe(), "integer or duration");
    assert_eq!(Ty::Matcher(Unit::Plain).describe(), "value or matcher");
    assert_eq!(Ty::Cel.describe(), "CEL expression");
    assert_eq!(Ty::Status.describe(), "status");
    assert_eq!(Ty::Date.describe(), "date (YYYY-MM-DD)");
}

#[test]
fn a_map_of_value_or_template_is_a_map() {
    assert_eq!(Ty::MapOf(&Ty::Template).describe(), "map");
    assert_eq!(Ty::MapOf(&Ty::Value).describe(), "map");
    assert_eq!(Ty::List(&Ty::MapOf(&Ty::Value)).describe(), "list of map");
    assert_eq!(Ty::MapOf(&Ty::Text).describe(), "map of text");
}

#[test]
fn scopes_combine() {
    let scope = Scope::CALL.with(Scope::LOOP);
    assert!(scope.has(Scope::CALL) && scope.has(Scope::LOOP) && !scope.has(Scope::EXAMPLES));
    assert!(Scope::NONE.has(Scope::NONE));
    assert_eq!(scope.with(Scope::ROWS).without(Scope::ROWS), scope);
    assert_eq!(scope.without(Scope::CALL), Scope::LOOP);
}

#[test]
fn a_pluggable_word_names_what_a_plugin_adds_and_which_words_fit() {
    use super::Naming;
    assert_eq!(Ty::Pluggable(&["http"], Naming::TYPE).describe(), "one of http, or a plugin's type");
    assert_eq!(Ty::Pluggable(&["match"], Naming::SCORER).describe(), "one of match, or a plugin's scorer");
    assert_eq!(Ty::Pluggable(&["gemini"], Naming::FORMAT).describe(), "one of gemini, or a plugin's format");
    assert!((Naming::FORMAT.fits)("gemini-array") && !(Naming::FORMAT.fits)("Gemini_Array") && !Naming::FORMAT.open);
    assert!((Naming::TYPE.fits)("kv") && !(Naming::TYPE.fits)("myKv"));
    assert!((Naming::SCORER.fits)("toxicity") && (Naming::SCORER.fits)("myTone") && !(Naming::SCORER.fits)("my_tone"));
    const { assert!(Naming::TYPE.open && !Naming::SCORER.open, "the editor schema lists only built-in scorers (D1167)") };
}
