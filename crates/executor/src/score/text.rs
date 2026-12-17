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

/// The most characters either side of a `similarity` comparison may hold (D1200).
const MOST_CHARACTERS: usize = 8192;

/// The most tokens either side of a `similarity` comparison may hold (D1200).
const MOST_TOKENS: usize = 4096;

/// `text`'s characters, lowercased.
///
/// # Errors
///
/// When it holds more than 8,192 characters.
pub fn characters(text: &str) -> Result<Vec<char>, String> {
    let characters: Vec<char> = text.to_lowercase().chars().collect();
    if characters.len() > MOST_CHARACTERS {
        return Err(too_long(characters.len(), MOST_CHARACTERS, "characters"));
    }
    Ok(characters)
}

/// `text`'s tokens: its words, lowercased, each punctuation mark a token of its own.
///
/// # Errors
///
/// When it holds more than 8,192 characters or 4,096 tokens.
pub fn tokens(text: &str) -> Result<Vec<String>, String> {
    let lower: String = characters(text)?.into_iter().collect();
    let pattern = Regex::new(r"\w+|[^\w\s]").map_err(|error| error.to_string())?;
    let tokens: Vec<String> = pattern.find_iter(&lower).map(|token| token.as_str().to_owned()).collect();
    if tokens.len() > MOST_TOKENS {
        return Err(too_long(tokens.len(), MOST_TOKENS, "tokens"));
    }
    Ok(tokens)
}

fn too_long(held: usize, most: usize, what: &str) -> String {
    format!("too long to compare: a side holds {held} {what}, at most {most}")
}

/// The length of the longest common subsequence of `left` and `right`.
pub fn lcs_len<T: PartialEq>(left: &[T], right: &[T]) -> usize {
    let mut row = vec![0; right.len() + 1];
    for item in left {
        let mut diagonal = 0;
        for (at, other) in right.iter().enumerate() {
            let above = row[at + 1];
            row[at + 1] = if item == other { diagonal + 1 } else { above.max(row[at]) };
            diagonal = above;
        }
    }
    row.last().copied().unwrap_or(0)
}

/// `part` over `whole` as a fraction; 0 when `whole` is 0.
#[expect(clippy::cast_precision_loss, reason = "the counts are capped far below f64's 52 bits")]
pub fn ratio(part: usize, whole: usize) -> f64 {
    if whole == 0 { 0.0 } else { part as f64 / whole as f64 }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
