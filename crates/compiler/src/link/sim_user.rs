//! A loop's simulated user (D1371). `loop.user.api` names an api literally: a template is V2302,
//! an unknown api V2003. That api is asked as a model score's is, so `model_scores` holds it to
//! the same rules (V2219), and one whose format reads no text (`openai-embeddings`) is V2219
//! here. A `max` below `turns + 1` cannot hold every user turn and the model's answer to it
//! (V4027), and an empty `stop` would end every conversation at once (V2302).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{AiFormatName, LoopLimits};
use vc_parser::Node;

use super::build;
use super::model_scores::templated;
use super::project::{self, Project, Source};
use super::{protocol_keys, refs};

/// The full ID of every api a `loop.user` names literally.
pub fn user_apis(project: &Project<'_>) -> Vec<String> {
    let mut found = Vec::new();
    for source in &project.sources {
        for (user, _) in users(project, source) {
            let written = project::text(user, "api").filter(|api| !api.contains("${"));
            found.extend(written.map(|api| source.resolve(api)));
        }
    }
    found
}

pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        for (user, looped) in users(project, source) {
            diagnostics.extend(api(project, (source, user)));
            diagnostics.extend(spent(looped, user));
            diagnostics.extend(stop(user));
        }
    }
    diagnostics
}

/// Each `loop.user` of `source`'s calls, with its `loop`.
fn users<'n>(project: &Project<'n>, source: &Source<'n>) -> Vec<(&'n Node, &'n Node)> {
    let calls = protocol_keys::calls_with(project, source, "loop").into_iter().map(|(call, _)| call);
    calls.filter_map(|call| call.get("loop")).filter_map(|looped| Some((looped.get("user")?, looped))).collect()
}

/// V2302 at a templated `api`, V2003 at an unknown one, V2219 at one that answers no text.
fn api(project: &Project<'_>, (source, user): (&Source<'_>, &Node)) -> Option<Diagnostic> {
    let written = user.get("api")?;
    let text = written.as_str()?;
    if text.contains("${") {
        return Some(templated(written));
    }
    if let Some(unknown) = refs::api(project, (source, written)) {
        return Some(unknown);
    }
    let item = project.apis.get(&source.resolve(text))?;
    let format = build::ai_spec(project, project.source(*item), item.node)?.format;
    (format == AiFormatName::OpenaiEmbeddings).then(|| {
        Diagnostic::new(Code::V2219, written.span, format!("`{text}` answers vectors, not a user's message"))
            .label("reads no text")
            .help("name an api with a chat format, such as `ai: {format: openai-chat}`")
    })
}

/// V4027 at `turns` (or `user`) when `max` model calls cannot answer every user turn.
fn spent(looped: &Node, user: &Node) -> Option<Diagnostic> {
    let max = read_number(looped, "max").unwrap_or(LoopLimits::DEFAULT_MAX);
    let turns = read_number(user, "turns").unwrap_or(LoopLimits::DEFAULT_USER_TURNS);
    if max > turns {
        return None;
    }
    let at = user.entry("turns").map_or(user.span, |entry| entry.key_span);
    let message = format!("`loop.max: {max}` is too few model calls for the opening and {turns} simulated-user turns");
    let diagnostic = Diagnostic::new(Code::V4027, at, message).label("the loop stops at `max` first");
    Some(diagnostic.help(format!("raise `loop.max` to at least {}, or lower `user.turns`", turns + 1)))
}

/// The whole number `key` of `node` writes.
fn read_number(node: &Node, key: &str) -> Option<u32> {
    project::text(node, key)?.parse().ok()
}

/// V2302 at an empty `stop`.
fn stop(user: &Node) -> Option<Diagnostic> {
    let written = user.get("stop").filter(|stop| stop.as_str().is_some_and(|text| text.trim().is_empty()))?;
    let diagnostic = Diagnostic::new(Code::V2302, written.span, "`stop` is empty").label("every reply would stop");
    Some(diagnostic.help(format!("write the word that ends the conversation, such as `{}`", LoopLimits::DEFAULT_STOP)))
}

#[cfg(test)]
#[path = "sim_user_tests.rs"]
mod tests;
