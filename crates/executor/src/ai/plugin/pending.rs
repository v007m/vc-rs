//! The format a plugin's `ai.format` reads as until its plugin has read the answer: it reads
//! nothing, so a response its plugin did not read has `ai: null`, and it cannot converse.

use serde_json::{Map, Value};
use vc_model::AiFormatName;

use super::super::{AiAnswer, AiFormat, AiMismatch, AiStreamed};

/// Stands for every plugin's format in the registry; the plugin reads the answer instead.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pending;

impl AiFormat for Pending {
    fn name(&self) -> &'static str {
        AiFormatName::Plugin.key()
    }

    fn whole(&self, _body: &Value) -> Result<AiAnswer, AiMismatch> {
        Err(unread())
    }

    fn stream(&self, _messages: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        Err(unread())
    }
}

/// What a response its plugin has not read fails with.
fn unread() -> AiMismatch {
    AiMismatch::new("body", "an answer its format plugin reads")
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod tests;
