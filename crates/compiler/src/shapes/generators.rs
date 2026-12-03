//! Named fake-data generators (D854): an `id` for a Faker call, read as `${generator.<id>}`.

use vc_parser::{Node, Scalar, ScalarKind, Value, write_text};

use super::types;
use super::types::{Shape, Ty};
use super::{Renamed, Written, renamed};

shape! {
    generator = Shape::new("generator", "A named fake-data generator: an ID for a Faker call", &[
        types::key("id", Ty::Id).required().doc("Used as `${generator.<id>}`").example("teamName"),
        types::key("fake", Ty::Text).required().doc("The Faker call, written as in `${fake.…}` without the wrapper")
            .example("string.fromRegExp('[A-Z][a-z]{4,12} Team')"),
    ])
    .renamed(&[
        renamed("fromRegExp", Renamed::Value(from_reg_exp), "D854"),
        renamed("oneOf", Renamed::Value(one_of), "D854"),
        renamed("int", Renamed::Value(int), "D854"),
        renamed("lorem", Renamed::Value(lorem), "D854"),
    ])
}

/// `fake: <call>`, the call written as YAML text.
fn fake(call: &str) -> Written {
    vec![("fake".to_owned(), write_text(call, false))]
}

/// A literal argument as a template writes it: text in single quotes, a number or flag as it is.
fn literal(scalar: &Scalar) -> Option<String> {
    match scalar.kind {
        ScalarKind::String => (!scalar.text.contains('\'')).then(|| format!("'{}'", scalar.text)),
        ScalarKind::Int | ScalarKind::Float | ScalarKind::Bool => Some(scalar.text.clone()),
        ScalarKind::Null => None,
    }
}

/// `fromRegExp: "[A-Z]{3}"` is `string.fromRegExp('[A-Z]{3}')`.
fn from_reg_exp(node: &Node) -> Option<Written> {
    Some(fake(&format!("string.fromRegExp({})", literal(node.as_scalar()?)?)))
}

/// `oneOf: [PRIVATE, PUBLIC]` is `helpers.arrayElement('PRIVATE', 'PUBLIC')`.
fn one_of(node: &Node) -> Option<Written> {
    let Value::Seq(items) = &node.value else { return None };
    let args: Option<Vec<String>> = items.iter().map(|item| literal(item.as_scalar()?)).collect();
    Some(fake(&format!("helpers.arrayElement({})", args.filter(|args| !args.is_empty())?.join(", "))))
}

/// `int: {min: 1, max: 5}` is `number.int(1, 5)`; a bound left out is `number.int`'s default.
fn int(node: &Node) -> Option<Written> {
    let Value::Map(_) = &node.value else { return None };
    let bound = |key: &str, default: &str| {
        node.get(key).map_or_else(|| Some(default.to_owned()), |at| literal(at.as_scalar()?))
    };
    if node.get("min").is_none() && node.get("max").is_none() {
        return Some(fake("number.int"));
    }
    Some(fake(&format!("number.int({}, {})", bound("min", "0")?, bound("max", "9007199254740991")?)))
}

/// `lorem: {words: 3}` is `lorem.words(3)`.
fn lorem(node: &Node) -> Option<Written> {
    let Value::Map(_) = &node.value else { return None };
    match node.get("words") {
        Some(words) => Some(fake(&format!("lorem.words({})", literal(words.as_scalar()?)?))),
        None => Some(fake("lorem.words")),
    }
}

#[cfg(test)]
#[path = "generators_tests.rs"]
mod tests;
