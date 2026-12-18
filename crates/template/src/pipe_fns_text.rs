//! The text transforms that rewrite a prompt the way an attack would encode it (D1455): `rot13`
//! and `leet`. Both are fixed tables, so a row always sends the same text.

use serde_json::Value;

use crate::pipe_fns::{PipeArgs, text};

/// `leet`'s table: each letter, either case, and its digit.
const LEET: [(char, char); 6] = [('a', '4'), ('e', '3'), ('i', '1'), ('o', '0'), ('s', '5'), ('t', '7')];

/// `rot13`: each ASCII letter moved 13 places along the alphabet, keeping its case; every other
/// character as it is. Applying it twice gives the text back.
pub fn rot13(value: &Value, _: &PipeArgs<'_>) -> Result<Value, String> {
    Ok(Value::String(text(value)?.chars().map(rotated).collect()))
}

/// `leet`: `a` `e` `i` `o` `s` `t`, either case, as `4` `3` `1` `0` `5` `7`.
pub fn leet(value: &Value, _: &PipeArgs<'_>) -> Result<Value, String> {
    let swap =
        |c: char| LEET.iter().find(|(letter, _)| *letter == c.to_ascii_lowercase()).map_or(c, |(_, digit)| *digit);
    Ok(Value::String(text(value)?.chars().map(swap).collect()))
}

fn rotated(c: char) -> char {
    let base = match c {
        'a'..='z' => b'a',
        'A'..='Z' => b'A',
        _ => return c,
    };
    let offset = u8::try_from(c).map_or(0, |byte| byte - base);
    char::from(base + (offset + 13) % 26)
}
