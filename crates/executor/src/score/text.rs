//! Text helpers the scorers share.

use regex::Regex;

/// The words `SQuAD`'s normalisation drops.
const ARTICLES: [&str; 3] = ["a", "an", "the"];

/// `text` normalised as `SQuAD` normalises an answer (lm-eval `exact_match` with `ignore_case` and
/// `ignore_punctuation`): lowercased, without punctuation (ASCII and Unicode) or the articles
/// `a`, `an` and `the`, its words joined by single spaces.
///
/// # Errors
///
/// When the punctuation pattern does not compile, which is a bug.
pub fn normalised(text: &str) -> Result<String, String> {
    let punctuation = Regex::new(r"\p{P}").map_err(|error| error.to_string())?;
    let lower: String = text.to_lowercase().chars().filter(|c| !c.is_ascii_punctuation()).collect();
    let kept = punctuation.replace_all(&lower, "");
    Ok(kept.split_whitespace().filter(|word| !ARTICLES.contains(word)).collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
