//! Logprobs (D1242): each answer token with its log probability and the top alternatives the
//! provider sent, read from `openai-chat`, `openai-responses` and `gemini`, and G-Eval's weighting
//! of a verdict over them.

use serde_json::Value;

/// Marks a judge may wrap a verdict in, left out when finding and reading it.
const MARKS: [char; 5] = ['*', '_', '`', '"', '\''];

/// One answer token and the alternatives the provider ranked at its place.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct TokenLogprob {
    /// The token, as sent.
    pub token: String,
    /// Its natural log probability.
    pub logprob: f64,
    /// The top alternatives at its place, each a token and its log probability; it may hold the
    /// token itself.
    pub top: Vec<(String, f64)>,
}

/// An `OpenAI` list, chat's `choices[0].logprobs.content` or a Responses text part's `logprobs`:
/// `[{token, logprob, top_logprobs: [{token, logprob}]}]`; `None` when it is not one, or empty.
pub fn openai(list: &Value) -> Option<Vec<TokenLogprob>> {
    let pair = |item: &Value| Some((item["token"].as_str()?.to_owned(), item["logprob"].as_f64()?));
    let token = |item: &Value| {
        let (token, logprob) = pair(item)?;
        let top = item["top_logprobs"].as_array().map_or_else(Vec::new, |top| top.iter().filter_map(pair).collect());
        Some(TokenLogprob { token, logprob, top })
    };
    list.as_array().filter(|list| !list.is_empty())?.iter().map(token).collect()
}

/// Gemini's `logprobsResult`: `chosenCandidates` paired in order with `topCandidates`; `None`
/// when it is not one, or empty.
pub fn gemini(result: &Value) -> Option<Vec<TokenLogprob>> {
    let pair = |item: &Value| Some((item["token"].as_str()?.to_owned(), item["logProbability"].as_f64()?));
    let tops = result["topCandidates"].as_array().map_or(&[][..], Vec::as_slice);
    let token = |(at, chosen): (usize, &Value)| {
        let (token, logprob) = pair(chosen)?;
        let top = tops.get(at).and_then(|top| top["candidates"].as_array());
        let top = top.map_or_else(Vec::new, |top| top.iter().filter_map(pair).collect());
        Some(TokenLogprob { token, logprob, top })
    };
    let chosen = result["chosenCandidates"].as_array().filter(|chosen| !chosen.is_empty())?;
    chosen.iter().enumerate().map(token).collect()
}

/// G-Eval's score: at the token holding the verdict, after the last `Verdict:`, each alternative
/// that is one of `words` weighs its score by its probability, renormalised over those words.
/// `None` when no token follows `Verdict:`, the one that does is not the whole `verdict` the text
/// gives (the `1` of a `10` split into digits), or no alternative is a word.
pub fn weighted(logprobs: &[TokenLogprob], words: &[(String, f64)], verdict: &str) -> Option<f64> {
    let chosen = verdict_token(logprobs)?;
    let score = |token: &str| words.iter().find(|(word, _)| *word == plain(token)).map(|(_, score)| *score);
    if plain(&chosen.token) != verdict {
        return None;
    }
    score(&chosen.token)?;
    let listed = chosen.top.iter().any(|(token, _)| *token == chosen.token);
    let own = (!listed).then(|| (chosen.token.clone(), chosen.logprob));
    let (mut mass, mut sum) = (0.0, 0.0);
    for (token, logprob) in chosen.top.iter().cloned().chain(own) {
        if let Some(score) = score(&token) {
            let probability = logprob.exp();
            mass += probability;
            sum = probability.mul_add(score, sum);
        }
    }
    (mass > 0.0 && sum.is_finite()).then(|| sum / mass)
}

/// The token holding the first character after the last `verdict:` in the answer, read without
/// case or Markdown marks.
fn verdict_token(logprobs: &[TokenLogprob]) -> Option<&TokenLogprob> {
    let (mut text, mut owners) = (String::new(), Vec::new());
    for (at, token) in logprobs.iter().enumerate() {
        for c in token.token.chars().filter(|c| !MARKS.contains(c)) {
            let lower = c.to_ascii_lowercase();
            text.push(lower);
            owners.extend(std::iter::repeat_n(at, lower.len_utf8()));
        }
    }
    let after = text.rfind("verdict:")? + "verdict:".len();
    let (offset, _) = text.get(after..)?.char_indices().find(|(_, c)| !c.is_whitespace())?;
    logprobs.get(*owners.get(after + offset)?)
}

/// A token as a verdict word: lower case, without spaces, marks, `:` or a full stop around it.
fn plain(token: &str) -> String {
    token.trim_matches(|c: char| c.is_whitespace() || MARKS.contains(&c) || c == ':' || c == '.').to_lowercase()
}

#[cfg(test)]
#[path = "logprobs_tests.rs"]
mod tests;
