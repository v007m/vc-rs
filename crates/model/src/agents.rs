//! A profile's `agents` rules: what an agent may do under it (D195, D849).

use serde::{Deserialize, Serialize};

use crate::Effect;

/// `profiles[].agents`: what an agent (MCP or the web UI's agents page) may do under the profile.
///
/// The default is a profile with no `agents` block: reads only (list, search, get, check, query
/// history), no runs, no calls and no definition writes (D195).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AgentPolicy {
    /// `run`: whether the agent may run tests, within `call` for what they send.
    pub run: Access,
    /// `write`: whether an agent may change definition files (D107).
    pub write: Access,
    /// `call`: what an agent's requests may do, by effect (D849).
    pub call: CallAccess,
}

/// `call`: the answer for each effect a request has (D849).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct CallAccess {
    /// `read`: requests that change nothing.
    pub read: Access,
    /// `change`: requests that create or update something.
    pub change: Access,
    /// `delete`: requests that remove something.
    pub delete: Access,
}

impl CallAccess {
    /// The answer for requests with `effect`.
    #[must_use]
    pub const fn of(&self, effect: Effect) -> Access {
        match effect {
            Effect::Read => self.read,
            Effect::Change => self.change,
            Effect::Delete => self.delete,
        }
    }
}

/// Whether an agent may do one thing: `allow`, `ask` or `deny`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Access {
    /// `deny`: never.
    #[default]
    Deny,
    /// `ask`: after a person approves it, through the approval flow (D195).
    Ask,
    /// `allow`: whenever it is asked for.
    Allow,
}

impl Access {
    /// The words a file writes, in the order of the variants.
    pub const WORDS: [&'static str; 3] = ["allow", "ask", "deny"];

    /// The access written as `word`; `None` for any other.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        [Self::Allow, Self::Ask, Self::Deny].into_iter().find(|access| access.word() == word)
    }

    /// The word a file writes for it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, AgentPolicy};
    use crate::Effect;

    #[test]
    fn no_agents_block_allows_only_reads() {
        let policy = AgentPolicy::default();
        assert_eq!((policy.run, policy.write), (Access::Deny, Access::Deny));
        assert!(Effect::ALL.iter().all(|&effect| policy.call.of(effect) == Access::Deny));
    }

    #[test]
    fn a_word_reads_back_as_the_access_it_names() {
        for word in Access::WORDS {
            assert_eq!(Access::from_word(word).map(Access::word), Some(word));
        }
        assert_eq!(Access::from_word("true"), None);
    }
}
