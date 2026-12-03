//! The edits of a fix as a JSON file can take them (D18, D892, D908): see [`for_syntax`].

use std::ops::Range;

use vc_diagnostics::{Diagnostics, Fix, TextEdit};
use vc_model::SourceFiles;
use vc_parser::Syntax;

/// The edits of `fix` as the files they touch take them: as they are for YAML, and for a JSON
/// file only when every edit replaces one whole JSON token (a key, string, number, `true`,
/// `false` or `null`) or text inside one string; the new text is written as a JSON string unless
/// it already is a JSON value (inside a string it is escaped). A line delete, an insertion or
/// the rewrite of a span that is more than one token could corrupt JSON, so such a fix is left to
/// be done by hand; it stays in the diagnostic as help.
pub fn for_syntax(fix: &Fix, files: &SourceFiles) -> Option<Vec<TextEdit>> {
    let mut edits = Vec::with_capacity(fix.edits.len());
    for edit in &fix.edits {
        let file = files.get(edit.file)?;
        if Syntax::of(&file.path) == Syntax::Json {
            edits.push(json_edit(file.text.as_str(), edit)?);
        } else {
            edits.push(edit.clone());
        }
    }
    Some(edits)
}

/// Marks each certain fix in `diagnostics` that [`for_syntax`] cannot take as suggested, so a check
/// does not print as certain what `--fix` leaves undone (D935).
pub fn demote_untakable(diagnostics: &mut Diagnostics, files: &SourceFiles) {
    for fix in diagnostics.iter_mut().flat_map(|found| found.fixes.iter_mut()) {
        fix.certain = fix.certain && for_syntax(fix, files).is_some();
    }
}

/// Where a span of a JSON text lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// It is exactly one token, a string with its quotes included.
    Token,
    /// It is text between the quotes of one string.
    InString,
}

/// `edit` for a JSON file: a replacement of one token, or of text inside a string, by other
/// text; `None` for any other edit.
fn json_edit(text: &str, edit: &TextEdit) -> Option<TextEdit> {
    let replaced = text.get(edit.range.clone()).filter(|replaced| !replaced.is_empty())?;
    if edit.new_text.is_empty() || replaced == edit.new_text {
        return None;
    }
    let new_text = match place(text, &edit.range)? {
        Place::Token => {
            let value = serde_json::from_str::<serde_json::Value>(&edit.new_text).is_ok();
            if value { edit.new_text.clone() } else { serde_json::to_string(&edit.new_text).ok()? }
        }
        Place::InString => {
            let quoted = serde_json::to_string(&edit.new_text).ok()?;
            quoted.get(1..quoted.len().checked_sub(1)?)?.to_owned()
        }
    };
    Some(TextEdit { new_text, ..edit.clone() })
}

/// Where `range` lies in the JSON `text`; `None` when it covers part of a token and more, or
/// starts or ends on a string's quote without being the whole string.
fn place(text: &str, range: &Range<usize>) -> Option<Place> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() && at < range.end {
        let byte = *bytes.get(at)?;
        if byte.is_ascii_whitespace() || matches!(byte, b'{' | b'}' | b'[' | b']' | b':' | b',') {
            at += 1;
            continue;
        }
        let end = token_end(bytes, at)?;
        if range.start >= end {
            at = end;
            continue;
        }
        return classify(bytes.get(at).copied()?, at..end, range);
    }
    None
}

/// How `range`, which starts inside or before the token `token`, sits against it.
fn classify(first: u8, token: Range<usize>, range: &Range<usize>) -> Option<Place> {
    if *range == token {
        return Some(Place::Token);
    }
    let inside = range.start > token.start && range.end < token.end;
    (first == b'"' && inside).then_some(Place::InString)
}

/// The offset after the token that starts at `from`: a string with its quotes, or a run of other
/// characters up to a space or a structural one.
fn token_end(bytes: &[u8], from: usize) -> Option<usize> {
    if bytes.get(from) == Some(&b'"') {
        let mut at = from + 1;
        while let Some(byte) = bytes.get(at) {
            match byte {
                b'\\' => at += 2,
                b'"' => return Some(at + 1),
                _ => at += 1,
            }
        }
        return None;
    }
    let len = bytes.get(from..)?.iter().take_while(|b| !b.is_ascii_whitespace() && !b",:{}[]".contains(b)).count();
    Some(from + len)
}

#[cfg(test)]
mod tests {
    use super::{Place, place};

    #[test]
    fn a_span_is_a_token_or_text_inside_a_string_and_nothing_else() {
        let text = r#"{"a": "x | json", "n": 12, "ok": true}"#;
        let at = |part: &str| text.find(part).map(|start| start..start + part.len()).unwrap_or(0..0);
        assert_eq!(place(text, &at("\"a\"")), Some(Place::Token));
        assert_eq!(place(text, &at("json")), Some(Place::InString));
        assert_eq!(place(text, &at("12")), Some(Place::Token));
        assert_eq!(place(text, &at("true")), Some(Place::Token));
        assert_eq!(place(text, &at("\"a\": \"x")), None);
        assert_eq!(place(text, &at("\"n\": 12")), None);
        assert_eq!(place(text, &at("1")), None);
    }
}
