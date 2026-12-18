//! The format of each `ai.format` name (D1173).

use std::collections::BTreeMap;
use std::sync::Arc;

use vc_model::{AiFormatName, AiSpec};

use super::AiFormat;
use super::anthropic::Anthropic;
use super::custom::Custom;
use super::gemini::Gemini;
use super::openai_chat::OpenaiChat;
use super::openai_embeddings::OpenaiEmbeddings;
use super::openai_responses::OpenaiResponses;
use super::plugin::Pending;

/// Makes the format an api's block names; it takes the block because `custom` reads its `paths`.
pub type AiFormatFactory = fn(&AiSpec) -> Arc<dyn AiFormat>;

/// Every format by its `ai.format` name; every format plugin's is the one `plugin` entry, read
/// by its plugin in the call (D1432).
#[derive(Clone, Debug, Default)]
pub struct AiFormats {
    factories: BTreeMap<&'static str, AiFormatFactory>,
}

impl AiFormats {
    /// The built-in formats.
    #[must_use]
    pub fn standard() -> Self {
        Self::default()
            .with(AiFormatName::OpenaiChat.key(), |_| Arc::new(OpenaiChat))
            .with(AiFormatName::OpenaiResponses.key(), |_| Arc::new(OpenaiResponses))
            .with(AiFormatName::Anthropic.key(), |_| Arc::new(Anthropic))
            .with(AiFormatName::Gemini.key(), |_| Arc::new(Gemini))
            .with(AiFormatName::Custom.key(), |spec| Arc::new(Custom::new(spec)))
            .with(AiFormatName::OpenaiEmbeddings.key(), |_| Arc::new(OpenaiEmbeddings))
            .with(AiFormatName::Plugin.key(), |_| Arc::new(Pending))
    }

    /// These formats and `name`, made by `factory`, in place of any format of that name.
    #[must_use]
    pub fn with(mut self, name: &'static str, factory: AiFormatFactory) -> Self {
        let _: Option<AiFormatFactory> = self.factories.insert(name, factory);
        self
    }

    /// The format `spec` names; `None` when none is registered under its name.
    #[must_use]
    pub fn format(&self, spec: &AiSpec) -> Option<Arc<dyn AiFormat>> {
        self.factories.get(spec.format.key()).map(|factory| factory(spec))
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
