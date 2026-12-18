//! Plugin scorers (D1395, D1398, D1407): the kind of value a scorer plugin's scorer scores, as
//! its manifest's `of` names it, and the plugin and scorer an entry names.

use serde::{Deserialize, Serialize};

/// What a plugin scorer scores (D1398): text and tool calls default to the call's `ai` answer,
/// as the built-in scorers' do (D1196); a value, an image or an audio clip needs `of` written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum PluginScorerOf {
    /// `text`: the answer's text, or a number or a bool as its JSON text.
    #[default]
    Text,
    /// `toolCalls`: a list of tool calls.
    ToolCalls,
    /// `value`: any JSON.
    Value,
    /// `image`: a data URL, an http(s) URL or base64.
    Image,
    /// `audio`: a data URL, an http(s) URL or base64.
    Audio,
}

impl PluginScorerOf {
    /// Every kind, in the order the docs list them.
    pub const ALL: [Self; 5] = [Self::Text, Self::ToolCalls, Self::Value, Self::Image, Self::Audio];

    /// The word a manifest's `of` writes: `toolCalls`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::ToolCalls => "toolCalls",
            Self::Value => "value",
            Self::Image => "image",
            Self::Audio => "audio",
        }
    }

    /// The kind written as `word`, as [`PluginScorerOf::word`] gives it.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.word() == word)
    }

    /// The `response` field scored when the entry writes no `of`, `ai.text` or `ai.toolCalls`;
    /// none for a kind whose `of` is required.
    #[must_use]
    pub const fn field(self) -> Option<&'static str> {
        match self {
            Self::Text => Some("ai.text"),
            Self::ToolCalls => Some("ai.toolCalls"),
            Self::Value | Self::Image | Self::Audio => None,
        }
    }
}

/// The scorer plugin and scorer a [`crate::ScorerName::Plugin`] entry names (D1407): the run
/// finds the plugin's host by `plugin`, asks it to score as `name`, and sends `of` as its kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct PluginScoreRef {
    /// The plugin's ID: `toxicity`.
    pub plugin: String,
    /// The scorer's name, as the entry's `scorer` writes it.
    pub name: String,
    /// The kind of value it scores, from its manifest.
    pub of: PluginScorerOf,
}

#[cfg(test)]
mod tests {
    use super::PluginScorerOf;

    #[test]
    fn a_kind_is_read_from_its_word_and_only_text_and_tool_calls_have_a_default() {
        for kind in PluginScorerOf::ALL {
            assert_eq!(PluginScorerOf::from_word(kind.word()), Some(kind));
        }
        assert_eq!(PluginScorerOf::from_word("video"), None);
        let defaults: Vec<_> = PluginScorerOf::ALL.iter().map(|kind| kind.field()).collect();
        assert_eq!(defaults, [Some("ai.text"), Some("ai.toolCalls"), None, None, None]);
        assert_eq!(PluginScorerOf::default(), PluginScorerOf::Text);
        assert_eq!(serde_json::to_value(PluginScorerOf::ToolCalls).unwrap(), "toolCalls");
    }
}
