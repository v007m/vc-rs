//! The fake judge (E6, D1253): a request whose system text opens as every judge prompt does is
//! answered with a critique and a `Verdict:` line instead of the echo. `?judge=` picks the
//! verdict, and a `[[mock-verdict:<choice>]]` marker in the user text overrides it per call;
//! `?logprobs=spread` adds the verdict token's top logprobs.

use serde_json::Value;

use super::llm::{LlmQuery, text};

/// How every judge prompt's system text opens (the executor's `PROMPT_VERSION` 1 template).
const OPENING: &str = "You are grading";

/// The marker a subject's answer can carry to choose the verdict of the judge that grades it.
const MARKER: &str = "[[mock-verdict:";

/// What `?judge=marked` prefers: the answer that holds this.
const BEST: &str = "[[mock-best]]";

/// The choices that are not a verdict word: `bad` answers no `Verdict:` line, `first` always
/// prefers answer A, `marked` the answer holding [`BEST`].
const NAMED: [(&str, Choose); 3] =
    [("bad", |_| None), ("first", |_| Some("a".to_owned())), ("marked", |user| Some(marked(user)))];

/// How a named choice picks its verdict from the user text; `None` for no verdict.
type Choose = fn(&str) -> Option<String>;

/// A token of the judge's answer with its logprob and top alternatives.
pub struct TokenLogprob {
    pub token: String,
    pub logprob: f64,
    pub top: Vec<(String, f64)>,
}

/// The judge's answer: its tokens, and their logprobs under `?logprobs=spread`.
pub struct Judged {
    pub tokens: Vec<String>,
    pub logprobs: Option<Vec<TokenLogprob>>,
}

impl Judged {
    /// The answer to `messages` when their system text is a judge prompt; `None` otherwise.
    pub fn of(messages: &[Value], query: &LlmQuery) -> Option<Self> {
        let system = messages.iter().find(|message| message["role"] == "system")?;
        if !text(&system["content"]).trim_start().starts_with(OPENING) {
            return None;
        }
        let user: Vec<String> = messages
            .iter()
            .filter(|message| message["role"] == "user")
            .map(|message| text(&message["content"]))
            .collect();
        let user = user.join("\n");
        let choice = marker(&user).or(query.judge.as_deref()).unwrap_or("pass");
        let Some(word) = verdict(choice, &user) else {
            return Some(Self { tokens: split("I think it is fine."), logprobs: None });
        };
        let tokens: Vec<String> = ["Critique:", " mock", " judge.", "\nVerdict:"]
            .into_iter()
            .map(str::to_owned)
            .chain([format!(" {word}")])
            .collect();
        let logprobs = (query.logprobs.as_deref() == Some("spread")).then(|| spread(&tokens, &word));
        Some(Self { tokens, logprobs })
    }
}

/// The choice a `[[mock-verdict:<choice>]]` marker in `user` makes.
fn marker(user: &str) -> Option<&str> {
    let (_, rest) = user.split_once(MARKER)?;
    rest.split_once("]]").map(|(choice, _)| choice)
}

/// The verdict word `choice` gives: a named choice's, `label:<word>`'s and `scale:<n>`'s word,
/// or the choice itself; `None` for an answer with no verdict.
fn verdict(choice: &str, user: &str) -> Option<String> {
    if let Some((_, answer)) = NAMED.iter().find(|(name, _)| *name == choice) {
        return answer(user);
    }
    let word = choice.strip_prefix("label:").or_else(|| choice.strip_prefix("scale:")).unwrap_or(choice);
    Some(word.to_owned())
}

/// `a` when [`BEST`] sits in answer A's tag, else `b`.
fn marked(user: &str) -> String {
    let at = |needle: &str| user.find(needle);
    let in_a = matches!((at(BEST), at("<answer-b-")), (Some(best), Some(b)) if best < b);
    if in_a { "a" } else { "b" }.to_owned()
}

/// `text` a word a token: `I`, ` think`, ` it`.
fn split(text: &str) -> Vec<String> {
    text.split(' ').enumerate().map(|(at, word)| if at == 0 { word.to_owned() } else { format!(" {word}") }).collect()
}

/// Each token sure of itself, and the verdict token spread: a number `n` over ` n` 0.6 and
/// ` n-1`, ` n+1` 0.2 each, so a scale's weighted score is `n`; a word over itself 0.8 and
/// ` unknown` 0.2.
fn spread(tokens: &[String], word: &str) -> Vec<TokenLogprob> {
    let sure = |token: &String| TokenLogprob { token: token.clone(), logprob: 0.0, top: vec![(token.clone(), 0.0)] };
    let mut logprobs: Vec<TokenLogprob> = tokens.iter().map(sure).collect();
    let top: Vec<(String, f64)> = word.parse::<i64>().map_or_else(
        |_| vec![(format!(" {word}"), 0.8), (" unknown".to_owned(), 0.2)],
        |n| {
            let near = |m: i64, p: f64| (format!(" {m}"), p);
            vec![near(n, 0.6), near(n.saturating_sub(1), 0.2), near(n.saturating_add(1), 0.2)]
        },
    );
    if let Some(last) = logprobs.last_mut() {
        last.logprob = top.first().map_or(0.0, |(_, p)| p.ln());
        last.top = top.into_iter().map(|(token, p)| (token, p.ln())).collect();
    }
    logprobs
}
