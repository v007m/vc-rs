//! A plugin score's `scorer/score` params (D1402): `{scorer, of, config, timeoutMs}`, with `of`
//! as the scorer's kind sends it, and nothing else. Params over the plugin message cap are not
//! sent.

use serde_json::{Map, Value, json};
use vc_interfaces::PluginScorer;
use vc_model::PluginScorerOf;

use super::super::read;
use super::media;

/// The largest params a plugin is sent: the host's 16 MiB message cap, less room for the
/// JSON-RPC envelope.
pub const PARAMS_CAP: usize = 16 * 1024 * 1024 - 64 * 1024;

/// How one kind of scorer is sent its rendered `of`.
type Send = fn(&Value) -> Result<Value, String>;

/// How each kind of scorer is sent `of`.
const SENT: [(PluginScorerOf, Send); 5] = [
    (PluginScorerOf::Text, |of| read::text(of).map(Value::String)),
    (PluginScorerOf::ToolCalls, tool_calls),
    (PluginScorerOf::Value, |of| Ok(of.clone())),
    (PluginScorerOf::Image, |of| media::sent(PluginScorerOf::Image, of)),
    (PluginScorerOf::Audio, |of| media::sent(PluginScorerOf::Audio, of)),
];

/// The params of `scorer/score` for an entry of `scorer`, whose `of` and own keys rendered to
/// `of` and `config`.
///
/// # Errors
///
/// Why the entry cannot be sent: an `of` its kind does not take, or params over [`PARAMS_CAP`].
pub fn params(scorer: &PluginScorer, (of, config): (&Value, &Map<String, Value>)) -> Result<Value, String> {
    let sending = SENT.iter().find(|(kind, _)| *kind == scorer.of);
    let sent = sending.map_or_else(|| Ok(of.clone()), |(_, send)| send(of))?;
    let timeout = u64::try_from(scorer.timeout.as_millis()).unwrap_or(u64::MAX);
    let params = json!({"scorer": scorer.name, "of": sent, "config": config, "timeoutMs": timeout});
    let size = params.to_string().len();
    if size > PARAMS_CAP {
        return Err(format!("the score's params are {size} bytes, over the plugin message cap of {PARAMS_CAP}"));
    }
    Ok(params)
}

/// A tool-calls scorer's `of`: a list.
fn tool_calls(of: &Value) -> Result<Value, String> {
    if of.is_array() {
        Ok(of.clone())
    } else {
        Err(format!("`of` is {}; a tool-calls scorer reads a list", read::kind(of)))
    }
}

#[cfg(test)]
#[path = "request_tests.rs"]
mod tests;
