//! Value rewrites for the config renames of D877 and D881: the run-wide caps move to `limits`, and
//! an alert's `on` words are participles.

use vc_parser::{Entry, Node, ScalarKind, Value, write_text};

use super::Written;

/// The words of an alert's `on` that changed, old to new (D881).
const ON_WORDS: &[(&str, &str)] =
    &[("failure", "failed"), ("recovery", "recovered"), ("threshold", "thresholdBreached")];

/// `defaults: {concurrency, perHost}` is `limits: {concurrency, connectionsPerHost}`; what else
/// `defaults` holds stays.
pub fn limits_from_defaults(node: &Node) -> Option<Written> {
    let (moved, kept): (Vec<&Entry>, Vec<&Entry>) =
        node.entries().iter().partition(|entry| matches!(entry.key.as_str(), "concurrency" | "perHost"));
    if moved.is_empty() {
        return None;
    }
    let limit = |entry: &&Entry| {
        let key = if entry.key == "perHost" { "connectionsPerHost" } else { entry.key.as_str() };
        format!("{key}: {}", flow(&entry.value))
    };
    let limits = ("limits".to_owned(), format!("{{{}}}", moved.iter().map(limit).collect::<Vec<_>>().join(", ")));
    if kept.is_empty() {
        return Some(vec![limits]);
    }
    let rest = kept.iter().map(|entry| format!("{}: {}", key(&entry.key), flow(&entry.value))).collect::<Vec<_>>();
    Some(vec![("defaults".to_owned(), format!("{{{}}}", rest.join(", "))), limits])
}

/// The entries of `defaults` that move to `limits`, with where each goes, for when the author has
/// written `limits` already (D963).
pub fn defaults_by_hand(node: &Node) -> Vec<(vc_model::SourceSpan, String)> {
    let moves = |entry: &&Entry| match entry.key.as_str() {
        "concurrency" => Some((entry.key_span, "`concurrency` is now `limits.concurrency`".to_owned())),
        "perHost" => Some((entry.key_span, "`perHost` is now `limits.connectionsPerHost`".to_owned())),
        _ => None,
    };
    node.entries().iter().filter_map(|entry| moves(&entry)).collect()
}

/// `hooks: {threads: 4}` is `limits: {hookThreads: 4}`.
pub fn limits_from_hooks(node: &Node) -> Option<Written> {
    let Value::Map(_) = &node.value else { return None };
    let threads = node.get("threads").map(flow);
    Some(threads.map(|threads| vec![("limits".to_owned(), format!("{{hookThreads: {threads}}}"))]).unwrap_or_default())
}

/// An alert's `on` with `failure`, `recovery` and `threshold` written as `failed`, `recovered` and
/// `thresholdBreached`, as one text or in a list; `None` when none is old.
pub fn alert_words(node: &Node) -> Option<Written> {
    if let Some(word) = node.as_str() {
        let new = ON_WORDS.iter().find(|(old, _)| *old == word).map(|(_, new)| *new)?;
        return Some(vec![("on".to_owned(), new.to_owned())]);
    }
    let words: Vec<&str> = node.items().iter().filter_map(Node::as_str).collect();
    if words.len() != node.items().len() || !words.iter().any(|word| ON_WORDS.iter().any(|(old, _)| old == word)) {
        return None;
    }
    let renamed = |word: &&str| -> String {
        ON_WORDS.iter().find(|(old, _)| old == word).map_or(*word, |(_, new)| new).to_owned()
    };
    let mut seen: Vec<String> = Vec::new();
    for word in words.iter().map(renamed) {
        if !seen.contains(&word) {
            seen.push(word);
        }
    }
    let list = seen.join(", ");
    Some(vec![("on".to_owned(), format!("[{list}]"))])
}

/// A `notify` list with `webhook` written as `url` inside each `slack` and `teams` channel (D879);
/// `None` when none is old. The list is written again as flow text.
pub fn notify_urls(node: &Node) -> Option<Written> {
    let mut changed = false;
    let mut notify = node.clone();
    let Value::Seq(items) = &mut notify.value else { return None };
    for channel in items.iter_mut().filter_map(|item| match &mut item.value {
        Value::Map(entries) => Some(entries),
        _ => None,
    }) {
        for entry in channel.iter_mut().filter(|entry| matches!(entry.key.as_str(), "slack" | "teams")) {
            changed |= webhook_to_url(&mut entry.value);
        }
    }
    changed.then(|| vec![("notify".to_owned(), flow(&notify))])
}

/// The first `webhook` key `notify_urls` renames, and what to say about it (D942).
pub fn webhook_span(node: &Node) -> Option<(vc_model::SourceSpan, String)> {
    let channels = node.items().iter().filter(|item| matches!(item.value, Value::Map(_)));
    let settings = channels
        .flat_map(|channel| channel.entries().iter())
        .filter(|entry| matches!(entry.key.as_str(), "slack" | "teams"));
    settings
        .filter(|entry| entry.value.get("url").is_none())
        .find_map(|entry| entry.value.entry("webhook"))
        .map(|entry| (entry.key_span, "`webhook` is now `url`".to_owned()))
}

/// Renames the `webhook` key of the map `settings` to `url`, unless it has a `url`.
fn webhook_to_url(settings: &mut Node) -> bool {
    let Value::Map(entries) = &mut settings.value else { return false };
    if entries.iter().any(|entry| entry.key == "url") {
        return false;
    }
    entries.iter_mut().find(|entry| entry.key == "webhook").is_some_and(|entry| {
        "url".clone_into(&mut entry.key);
        true
    })
}

/// `node` as one line of YAML flow text.
pub(super) fn flow(node: &Node) -> String {
    match &node.value {
        Value::Scalar(scalar) if scalar.kind == ScalarKind::String => write_text(&scalar.text, true),
        Value::Scalar(scalar) => scalar.text.clone(),
        Value::Seq(items) => format!("[{}]", items.iter().map(flow).collect::<Vec<_>>().join(", ")),
        Value::Map(entries) => {
            let one = |entry: &Entry| format!("{}: {}", key(&entry.key), flow(&entry.value));
            format!("{{{}}}", entries.iter().map(one).collect::<Vec<_>>().join(", "))
        }
    }
}

fn key(text: &str) -> String {
    write_text(text, true)
}
