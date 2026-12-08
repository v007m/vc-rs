//! What an api call does to the service it calls, as an api may state it (D849).

use serde::{Deserialize, Serialize};

use crate::Method;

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

    /// The effect of an HTTP `method`: `GET`, `HEAD` and `OPTIONS` read, `POST`, `PUT` and `PATCH`
    /// change, `DELETE` deletes (D849).
    #[must_use]
    pub const fn of_method(method: Method) -> Self {
        match method {
            Method::Get | Method::Head | Method::Options => Self::Read,
            Method::Post | Method::Put | Method::Patch => Self::Change,
            Method::Delete => Self::Delete,
        }
    }

    /// The methods whose effect it is, in the order `GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS`.
    #[must_use]
    pub const fn methods(self) -> &'static [Method] {
        match self {
            Self::Read => &[Method::Get, Method::Head, Method::Options],
            Self::Change => &[Method::Post, Method::Put, Method::Patch],
            Self::Delete => &[Method::Delete],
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

    #[test]
    fn every_method_has_the_effect_whose_list_holds_it() {
        for effect in Effect::ALL {
            for &method in effect.methods() {
                assert_eq!(Effect::of_method(method), effect);
            }
        }
        let listed: usize = Effect::ALL.iter().map(|effect| effect.methods().len()).sum();
        assert_eq!(listed, crate::Method::NAMES.len());
    }
}
