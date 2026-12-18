//! A looped call's conversation as the snapshot keeps it (D1368): the action and its frame, as
//! the steps name them, and the transcript, masked by the run's redactor, its texts kept only
//! where `history.bodies` keeps bodies (D1367).

use serde::{Deserialize, Serialize};
use vc_model::{ActionId, Names, OwnerKey, Transcript};

use crate::encode;
use crate::view::OwnerView;

/// One conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(clippy::exhaustive_structs, reason = "snapshot data the engine reads; every user is in this repo (D160)")]
pub struct ConversationView {
    pub action: String,
    pub owner: OwnerView,
    pub transcript: Transcript,
}

impl ConversationView {
    /// `owner`'s `action`'s conversation, as `names` name them.
    #[must_use]
    pub fn of(names: &Names, (owner, action): (OwnerKey, ActionId), transcript: &Transcript) -> Self {
        Self { action: names.action(action), owner: encode::owner(names, owner), transcript: transcript.clone() }
    }

    /// The conversations of `all` that ran in test instance `instance`; none for a test that never
    /// ran.
    #[must_use]
    pub fn of_instance(all: &[Self], instance: Option<u32>) -> Vec<&Self> {
        let ran = |view: &&Self| matches!((&view.owner, instance), (OwnerView::Instance { instance: ran }, Some(wanted)) if *ran == wanted);
        all.iter().filter(ran).collect()
    }

    /// The conversations of `all` that ran in the run's or a file's lifecycle.
    #[must_use]
    pub fn of_lifecycle(all: &[Self]) -> Vec<&Self> {
        all.iter().filter(|view| !matches!(view.owner, OwnerView::Instance { .. })).collect()
    }

    /// The conversation with its texts when `texts` says, else without them.
    #[must_use]
    pub fn kept(self, texts: bool) -> Self {
        if texts { self } else { Self { transcript: self.transcript.without_texts(), ..self } }
    }
}
