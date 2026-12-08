//! A message that carries its code as text, printed the way a diagnostic is.

/// `text` as a `severity` line with its code in brackets: `error[V3104]: …`.
///
/// The code is the first `V` and four digits followed by `: `, at the start of `text` or after the
/// `origin: ` that leads it, and moves out of the text: `secrets: V5114: no value` is
/// `error[V5114]: secrets: no value`. Text with no such code is `severity: text`.
#[must_use]
pub fn coded_line(severity: &str, text: &str) -> String {
    match split(text) {
        Some((code, origin, rest)) => format!("{severity}[{code}]: {origin}{rest}"),
        None => format!("{severity}: {text}"),
    }
}

/// The code, the `origin: ` before it (empty when none) and the text after it.
fn split(text: &str) -> Option<(&str, &str, &str)> {
    if let Some((code, rest)) = code_at(text) {
        return Some((code, "", rest));
    }
    let (head, tail) = text.split_once(": ")?;
    let (code, rest) = code_at(tail).filter(|_| !head.contains(char::is_whitespace))?;
    Some((code, &text[..head.len() + 2], rest))
}

/// `V` and four digits, then `: ` and the rest of `text`.
fn code_at(text: &str) -> Option<(&str, &str)> {
    let (code, rest) = text.split_once(": ")?;
    let digits = code.strip_prefix('V')?;
    (digits.len() == 4 && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some((code, rest))
}

#[cfg(test)]
mod tests {
    use super::coded_line;

    #[test]
    fn a_leading_code_moves_into_the_brackets() {
        assert_eq!(coded_line("warning", "V5118: plugin `report` failed"), "warning[V5118]: plugin `report` failed");
    }

    #[test]
    fn a_code_after_its_origin_moves_in_front_of_it() {
        assert_eq!(coded_line("error", "secrets: V5114: no value"), "error[V5114]: secrets: no value");
        assert_eq!(coded_line("warning", "cache: V5113: no key"), "warning[V5113]: cache: no key");
    }

    #[test]
    fn text_without_a_code_keeps_its_words() {
        assert_eq!(coded_line("warning", "history: locked"), "warning: history: locked");
        assert_eq!(coded_line("warning", "V51x8: odd"), "warning: V51x8: odd");
        assert_eq!(coded_line("error", "see V5114: later"), "error: see V5114: later");
    }
}
