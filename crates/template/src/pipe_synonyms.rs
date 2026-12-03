//! Words other tools use for a pipe, and the pipe they mean (D952, D962).

/// A written word and the pipe it stands for. Each is a suggestion: it is not an old spelling.
pub const PIPE_SYNONYMS: [(&str, &str); 4] =
    [("integer", "int"), ("boolean", "bool"), ("uppercase", "upper"), ("str", "string")];

/// The pipe `written` stands for, when it is a synonym.
pub fn pipe_for(written: &str) -> Option<&'static str> {
    PIPE_SYNONYMS.iter().find(|(word, _)| *word == written).map(|(_, pipe)| *pipe)
}
