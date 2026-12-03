//! The edits of a fix as a JSON file can take them (D18, D892): see [`for_syntax`].

use vc_diagnostics::{Fix, TextEdit};
use vc_model::{SourceFileId, SourceFiles};
use vc_parser::{Document, Syntax};

/// The edits of `fix` as the files they touch take them: as they are for YAML, and for a JSON
/// file only when every edit replaces one span of text with other text (a key or value renamed;
/// text that is not a JSON value is written as a string) and the file still parses as JSON. A
/// line delete, an insertion or anything else could corrupt JSON, so such a fix is left to be
/// done by hand; it stays in the diagnostic as help.
pub(crate) fn for_syntax(fix: &Fix, files: &SourceFiles) -> Option<Vec<TextEdit>> {
    let mut edits = Vec::with_capacity(fix.edits.len());
    for edit in &fix.edits {
        let file = files.get(edit.file)?;
        if Syntax::of(&file.path) == Syntax::Json {
            edits.push(json_edit(file.text.as_str(), edit)?);
        } else {
            edits.push(edit.clone());
        }
    }
    let mut ids: Vec<SourceFileId> = edits.iter().map(|edit| edit.file).collect();
    ids.dedup();
    let parses = |id: SourceFileId| {
        let file = files.get(id).filter(|file| Syntax::of(&file.path) == Syntax::Json);
        let mine: Vec<TextEdit> = edits.iter().filter(|edit| edit.file == id).cloned().collect();
        file.is_none_or(|file| {
            Document::parse(id, Syntax::Json, file.text.as_str()).and_then(|doc| doc.apply(&mine)).is_ok()
        })
    };
    ids.into_iter().all(parses).then_some(edits)
}

/// `edit` for a JSON file: a replacement of some text by other text, the new text written as a
/// JSON string unless it already is a JSON value; `None` for any other edit.
fn json_edit(text: &str, edit: &TextEdit) -> Option<TextEdit> {
    let replaced = text.get(edit.range.clone()).filter(|replaced| !replaced.is_empty())?;
    if edit.new_text.is_empty() || replaced == edit.new_text {
        return None;
    }
    let value = serde_json::from_str::<serde_json::Value>(&edit.new_text).is_ok();
    let new_text = if value { edit.new_text.clone() } else { serde_json::to_string(&edit.new_text).ok()? };
    Some(TextEdit { new_text, ..edit.clone() })
}
