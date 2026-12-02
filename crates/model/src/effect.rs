//! What an api call does to the service it calls, as an api may state it (D849).

use serde::{Deserialize, Serialize};

/// The `effect` an api states: what a call changes on the server. The agents policy asks about it
/// per effect (D849); an api that states none has it derived from its method or operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Effect {
    /// `read`: the call changes nothing.
    Read,
    /// `change`: the call creates or updates something.
    Change,
    /// `delete`: the call removes something.
    Delete,
}

impl Effect {
    /// Every effect, least to most destructive.
    pub const ALL: [Self; 3] = [Self::Read, Self::Change, Self::Delete];

    /// The `effect` value it is written as: `read`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Change => "change",
            Self::Delete => "delete",
        }
    }

    /// The effect written as `key`, as [`Effect::key`] gives it.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effect| effect.key() == key)
    }
}

#[cfg(test)]
mod tests {
    use super::Effect;

    #[test]
    fn every_effect_reads_back_from_its_key() {
        for effect in Effect::ALL {
            assert_eq!(Effect::from_key(effect.key()), Some(effect));
        }
        assert_eq!(Effect::from_key("write"), None);
    }
}
