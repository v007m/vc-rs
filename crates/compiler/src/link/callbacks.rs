//! Tier-3 callbacks (D1070, D1071): `callback:<id>` stands where a `path#export` function goes,
//! and compiles only in an SDK's overlay file; anywhere else it is V2325.

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{CALLBACK_PREFIX, is_callback_id};
use vc_parser::Node;

const ID_HELP: &str = "a callback id is 1 to 64 letters, digits, `_`, `.` or `-`, as the SDK writes it";
const DISK_HELP: &str = "a callback calls back into the SDK test runner that compiled the file, so only \
     `vc sdk serve` compiles one; on disk, name a hook file's export: `script: hooks/<file>.ts#<export>`";
const REDACT_HELP: &str = "redaction also runs for reports after the SDK has gone: name a hook file's export: `script: hooks/<file>.ts#<export>`";

/// Where a function reference stands, as far as a callback cares.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// An api, test or load file an SDK sent as an overlay.
    Overlay,
    /// A redact rule, which runs after the SDK has gone.
    Redact,
    /// Anywhere else: a file on disk or the config.
    Disk,
}

/// The id `node` names when it is written as a callback.
pub fn written(node: &Node) -> Option<&str> {
    node.as_str()?.strip_prefix(CALLBACK_PREFIX)
}

/// V2325 for a callback named `id` at `node` in `place`, or `None` when it may stand there.
pub fn check(node: &Node, id: &str, place: Place) -> Option<Diagnostic> {
    let at = |message: String, label: &str| Diagnostic::new(Code::V2325, node.span, message).label(label.to_owned());
    if !is_callback_id(id) {
        return Some(
            at(format!("`{CALLBACK_PREFIX}…` names no callback id it may hold"), "not a callback id").help(ID_HELP),
        );
    }
    match place {
        Place::Overlay => None,
        Place::Redact => {
            let message = format!("a redact rule's script cannot be `{CALLBACK_PREFIX}{id}`");
            Some(at(message, "a callback").help(REDACT_HELP))
        }
        Place::Disk => {
            let message = format!("`{CALLBACK_PREFIX}{id}` is outside an SDK overlay");
            Some(at(message, "only an SDK compiles this").help(DISK_HELP))
        }
    }
}

#[cfg(test)]
#[path = "callbacks_tests.rs"]
mod tests;
