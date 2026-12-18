//! An api's `ai` block (D1173): its own keys over its file's, key by key, as `sse` merges. Only
//! an `http` or `sse` api reads one, and only an `http` or `sse` file's block is a default.

use vc_model::{AiFormatName, AiPaths, AiSpec, PROTOCOL_KEYS, PluginFormatRef, Protocol, ToolCallPaths, UsagePaths};
use vc_parser::Node;

use super::{expect, read};
use crate::link::project;
use crate::link::project::{Project, Source};

/// The `ai` blocks an api reads, its own first, then its file's; `None` when its type takes no
/// `ai` or it writes `ai: false`. A file whose type takes none has its block read by none.
pub fn blocks<'n>(project: &Project<'_>, source: &Source<'n>, api: &'n Node) -> Option<[Option<&'n Node>; 2]> {
    let root = source.root;
    if !takes_ai(project.protocol(root, api)) {
        return None;
    }
    let own = api.get("ai");
    if own.is_some_and(|block| block.as_scalar().is_some()) {
        return None;
    }
    Some([own, root.get("ai").filter(|_| takes_ai(project.protocol(root, root)))])
}

/// Whether an api of type `protocol` reads an `ai` block: `http` and `sse` (D1173).
pub fn takes_ai(protocol: Protocol) -> bool {
    let keys = PROTOCOL_KEYS.iter().find(|(listed, _)| *listed == protocol).map(|(_, keys)| keys);
    keys.is_some_and(|keys| keys.takes(|keys| keys.api, "ai"))
}

/// The api's [`AiSpec`]: `None` without a block or a known `format`, a built-in one or one a
/// plugin adds (D1430). `paths` is read only for `custom`, so an api that names another format
/// does not take its file's.
pub fn spec(project: &Project<'_>, source: &Source<'_>, api: &Node) -> Option<AiSpec> {
    let blocks = blocks(project, source, api)?;
    let pick = |key: &str| blocks.iter().flatten().find_map(|block| block.get(key));
    let (format, plugin) = format(project, pick("format")?.as_str()?)?;
    let price = pick("price").and_then(|node| read::template(source, node));
    let paths = pick("paths").filter(|_| format == AiFormatName::Custom).and_then(paths);
    Some(AiSpec { format, price, paths, plugin })
}

/// The format `written` names, and the plugin that adds it when no built-in is called so.
fn format(project: &Project<'_>, written: &str) -> Option<(AiFormatName, Option<PluginFormatRef>)> {
    if let Some(format) = AiFormatName::from_key(written) {
        return Some((format, None));
    }
    let added = project.plugin_formats.get(written)?;
    Some((AiFormatName::Plugin, Some(PluginFormatRef { plugin: added.plugin.clone(), name: written.to_owned() })))
}

/// A `custom` block's `paths`; `None` without `text`.
fn paths(node: &Node) -> Option<AiPaths> {
    Some(AiPaths {
        text: path(node, "text")?,
        finish_reason: path(node, "finishReason"),
        contexts: path(node, "contexts"),
        model: path(node, "model"),
        vectors: path(node, "vectors"),
        tool_calls: node.get("toolCalls").and_then(tool_calls),
        usage: node.get("usage").map(usage).unwrap_or_default(),
    })
}

fn tool_calls(node: &Node) -> Option<ToolCallPaths> {
    Some(ToolCallPaths {
        each: path(node, "each")?,
        name: path(node, "name")?,
        args: path(node, "args")?,
        id: path(node, "id"),
    })
}

fn usage(node: &Node) -> UsagePaths {
    UsagePaths {
        input_tokens: path(node, "inputTokens"),
        output_tokens: path(node, "outputTokens"),
        cached_tokens: path(node, "cachedTokens"),
        cache_write_tokens: path(node, "cacheWriteTokens"),
        reasoning_tokens: path(node, "reasoningTokens"),
    }
}

/// The path written at `key`, read as a `body.match` key is.
fn path(node: &Node, key: &str) -> Option<vc_model::Path> {
    project::text(node, key).map(expect::path)
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
