//! Named fake-data generators.

use super::types;
use super::types::{Shape, Ty};

shape! {
    generator = Shape::new("generator", "A named fake-data generator; write one kind key", &[
        types::key("id", Ty::Id).required().doc("Used as `${fake.<id>}`").example("teamName"),
        types::key("fromRegExp", Ty::Text).doc("Text matching a pattern").example("\"[A-Z][a-z]{4,12} Team\""),
        types::key("oneOf", Ty::List(&Ty::Value)).doc("One of the values").example("[PRIVATE, PUBLIC]"),
        types::key("int", Ty::Obj(int_range)).doc("A whole number in a range"),
        types::key("lorem", Ty::Obj(lorem)).doc("Placeholder text"),
    ])
}

shape! {
    int_range = Shape::new("intRange", "A range of whole numbers", &[
        types::key("min", Ty::Int).doc("Smallest value"),
        types::key("max", Ty::Int).doc("Largest value"),
    ])
}

shape! {
    lorem = Shape::new("lorem", "Placeholder text", &[types::key("words", Ty::Int).doc("How many words")])
}
