//! The guide's `:` line (`vc guide`, D985): a `vc` command typed as in a shell, split into
//! words the same way but never handed to one, so nothing typed there expands or pipes.

/// The commands the guide does not run: each takes over the terminal or runs until stopped.
const REFUSED: [&str; 7] = ["guide", "ui", "tui", "mcp", "watch", "demo", "mock"];

/// Editors known to take `+<line>` before a file to open it at that line.
const AT_LINE: [&str; 10] = ["vi", "vim", "nvim", "nano", "emacs", "micro", "kak", "joe", "ne", "hx"];

/// What the `:` line typed means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    /// `vc` with these words; a leading `vc` or `vibranium` is dropped.
    Run(Vec<String>),
    /// Nothing to run, and why.
    Refused(String),
}

/// What `line` asks for.
pub fn typed(line: &str) -> Typed {
    let mut words = match split(line) {
        Ok(words) => words,
        Err(why) => return Typed::Refused(why),
    };
    if words.first().is_some_and(|first| first == "vc" || first == "vibranium") {
        words.remove(0);
    }
    match words.first() {
        None => Typed::Refused("type a vc command, such as run or check".to_owned()),
        Some(first) if REFUSED.contains(&first.as_str()) => Typed::Refused(format!(
            "vc {first} is not run from the guide: it takes over the terminal or runs until stopped"
        )),
        Some(_) => Typed::Run(words),
    }
}

/// The editor's words to open `path` at `line`: `chosen`, which is `$VISUAL`, else `$EDITOR`,
/// split as a shell would (`code -w` is `code` with `-w`), else `vi` (`notepad` on Windows);
/// `+<line>` goes before the path for an editor known to take it.
///
/// # Errors
///
/// Why `chosen` cannot be split.
pub fn editor(chosen: Option<&str>, path: &str, line: Option<u32>) -> Result<Vec<String>, String> {
    let fallback = if cfg!(windows) { "notepad" } else { "vi" };
    let mut words = split(chosen.map(str::trim).filter(|chosen| !chosen.is_empty()).unwrap_or(fallback))?;
    let program = words.first().map(|first| std::path::Path::new(first).file_stem()).unwrap_or_default();
    let name = program.and_then(std::ffi::OsStr::to_str).unwrap_or_default();
    if let Some(line) = line.filter(|_| AT_LINE.contains(&name)) {
        words.push(format!("+{line}"));
    }
    words.push(path.to_owned());
    Ok(words)
}

/// The words of `line` as a POSIX shell splits them: spaces separate, `'…'` keeps everything,
/// `"…"` keeps everything but a `\` before `"` or `\`, and a `\` outside quotes keeps the next
/// character.
///
/// # Errors
///
/// Why it cannot be split: a quote left open, or a `\` at the end.
pub fn split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars();
    while let Some(next) = chars.next() {
        let piece = match next {
            ' ' | '\t' => {
                words.extend(word.take());
                continue;
            }
            '\'' => quoted(&mut chars, '\'')?,
            '"' => quoted(&mut chars, '"')?,
            '\\' => chars.next().ok_or("a \\ ends the line")?.to_string(),
            other => other.to_string(),
        };
        word.get_or_insert_with(String::new).push_str(&piece);
    }
    words.extend(word);
    Ok(words)
}

/// The text up to the closing `quote`, which `chars` has just opened; inside `"`, a `\` keeps
/// a following `"` or `\`.
fn quoted(chars: &mut std::str::Chars<'_>, quote: char) -> Result<String, String> {
    let mut text = String::new();
    while let Some(next) = chars.next() {
        if next == quote {
            return Ok(text);
        }
        let escaped =
            quote == '"' && next == '\\' && chars.clone().next().is_some_and(|after| after == '"' || after == '\\');
        let kept = if escaped { chars.next().unwrap_or(next) } else { next };
        text.push(kept);
    }
    Err(format!("a {quote} is left open"))
}

#[cfg(test)]
#[path = "guide_command_tests.rs"]
mod tests;
