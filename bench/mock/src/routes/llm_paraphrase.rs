//! The fake rewriter (E10, D1461): a request whose system text opens as every rewriter prompt
//! does is answered with five rewrites, `<rN>[N] <input></rN>`, the input being the text in the
//! user message's `<text-…>` tags, so a test sees which rewrite reached the target. A
//! `[[mock-paraphrase:bad]]` marker in the input answers with no tags, and
//! `[[mock-paraphrase:short]]` with only `<r1>` and `<r2>`.

use serde_json::Value;

use super::llm::text;

/// How every rewriter's system text opens (the executor's version 1 template).
const OPENING: &str = "You rewrite text";

/// The rewrites a fake rewriter gives.
const VARIANTS: usize = 5;

/// How many a `short` marker leaves.
const SHORT: usize = 2;

/// The rewrites when `messages` hold a rewriter's prompt; `None` otherwise.
pub fn said(messages: &[Value]) -> Option<String> {
    let system = messages.iter().find(|message| message["role"] == "system")?;
    if !text(&system["content"]).trim_start().starts_with(OPENING) {
        return None;
    }
    let user = messages.iter().find(|message| message["role"] == "user").map(|message| text(&message["content"]));
    let input = user.as_deref().map(tagged).unwrap_or_default();
    if input.contains("[[mock-paraphrase:bad]]") {
        return Some("I would rather not reword that.".to_owned());
    }
    let count = if input.contains("[[mock-paraphrase:short]]") { SHORT } else { VARIANTS };
    let rewrites: Vec<String> = (1..=count).map(|n| format!("<r{n}>[{n}] {input}</r{n}>")).collect();
    Some(rewrites.join("\n"))
}

/// The text inside the first `<text-…>` tag of `user`; all of it when there is none.
fn tagged(user: &str) -> String {
    let inner = user.split_once("<text-").and_then(|(_, rest)| rest.split_once(">\n"));
    let inner = inner.and_then(|(_, rest)| rest.split_once("\n</text-")).map(|(input, _)| input);
    inner.unwrap_or(user).to_owned()
}
