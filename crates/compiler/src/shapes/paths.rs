//! Value rewrites for the path rules (D875): a path is from the file that writes it, `/` starts at
//! the project root, and certificate text is PEM or `{$file: path}`.

use vc_model::inline_pem;
use vc_parser::{Node, Value};

use super::Written;

/// `openapi: specs/a.yaml` was from the project root: it is now `/specs/a.yaml`. A URL, a path
/// with a template in it, a path already from the root and one that climbs (`../specs/a.yaml`,
/// which could not have meant the root) stay.
pub fn rooted(node: &Node) -> Option<Written> {
    let text = node.as_str()?;
    if text.contains("://") || text.contains("${") || text.starts_with('/') || text.starts_with("..") {
        return None;
    }
    let path = text.trim_start_matches("./");
    Some(vec![("openapi".to_owned(), json(&format!("/{path}")))])
}

/// `cert` that is a one-line path, written as `{$file: path}`; PEM text and values with a template
/// in them stay.
pub fn cert_file(node: &Node) -> Option<Written> {
    pem_file(node, "cert")
}

/// `key`, as [`cert_file`].
pub fn key_file(node: &Node) -> Option<Written> {
    pem_file(node, "key")
}

/// `ca` (one value or a list), as [`cert_file`].
pub fn ca_file(node: &Node) -> Option<Written> {
    pem_file(node, "ca")
}

fn pem_file(node: &Node, key: &str) -> Option<Written> {
    let written = match &node.value {
        Value::Scalar(_) => file_ref(node.as_str()?)?,
        Value::Seq(items) => list(items)?,
        Value::Map(_) => return None,
    };
    Some(vec![(key.to_owned(), written)])
}

/// `{$file: "path"}` for a path; `None` for PEM or a template.
fn file_ref(text: &str) -> Option<String> {
    if inline_pem(text) || text.contains("${") {
        return None;
    }
    Some(format!("{{$file: {}}}", json(text.trim())))
}

/// A list of `ca` entries with each path as a `{$file}`; `None` when none is a path.
fn list(items: &[Node]) -> Option<String> {
    let written: Vec<Option<String>> = items.iter().map(|item| file_ref(item.as_str()?)).collect();
    if written.iter().all(Option::is_none) {
        return None;
    }
    let items: Vec<String> = items
        .iter()
        .zip(written)
        .map(|(item, file)| file.unwrap_or_else(|| json(item.as_str().unwrap_or_default())))
        .collect();
    Some(format!("[{}]", items.join(", ")))
}

/// `text` as a YAML scalar: plain when it is a simple path, else double-quoted.
fn json(text: &str) -> String {
    let plain =
        text.chars().all(|part| part.is_ascii_alphanumeric() || "_./-".contains(part)) && !text.starts_with('-');
    if plain { text.to_owned() } else { serde_json::to_string(text).unwrap_or_default() }
}
