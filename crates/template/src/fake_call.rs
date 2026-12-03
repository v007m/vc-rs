//! The `fake:` text of a named generator: a Faker call such as `number.int(1, 5)`, read with the
//! template grammar's reference, so its arguments are the literals a `${fake.…}` takes.

use serde_json::Value;
use vc_model::Segment;

use crate::grammar::{self, ArgProblem, RawPart};

/// The generator's dotted name and its literal arguments, or why `text` is no call.
pub fn parse(text: &str) -> Result<(String, Vec<Value>), String> {
    let wrapped = format!("${{fake.{}}}", text.trim());
    let parts = grammar::template(&wrapped).map_err(|error| grammar::describe(error.inner()))?;
    let [RawPart::Ref(call)] = parts.as_slice() else {
        return Err("expected a call such as `number.int(1, 5)`".to_owned());
    };
    if call.root != "fake" || !call.pipes.is_empty() {
        return Err("a generator is one call, without pipes".to_owned());
    }
    let mut args = Vec::new();
    for arg in call.args.iter().flatten() {
        match arg.problem {
            None => args.push(arg.value.clone()),
            Some(ArgProblem::Null) => return Err("`null` is not an argument".to_owned()),
            Some(ArgProblem::DoubleQuoted) => return Err("text arguments take single quotes".to_owned()),
        }
    }
    let keys = call.path.iter().filter_map(|segment| match segment {
        Segment::Key(key) => Some(key.as_str()),
        Segment::Index(_) | Segment::All => None,
    });
    Ok((keys.collect::<Vec<_>>().join("."), args))
}
