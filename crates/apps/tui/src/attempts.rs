//! The checks and conversations of each test instance's attempt in progress, kept until the
//! instance finishes.

use std::collections::HashMap;

use vc_engine::OwnerKey;

use crate::check_line::CheckLine;
use crate::run_model::ConversationLine;

/// What a test instance's last attempt left: its checks and its conversations.
pub type Left = (Vec<CheckLine>, Vec<ConversationLine>);

/// The checks of each test instance's attempt in progress. A retry runs the instance again
/// from its first action, so that action starting again begins a new attempt. Checks of
/// `beforeRun` and `beforeAll` are not kept: no test shows them.
#[derive(Debug, Default)]
pub struct Attempts {
    first: HashMap<OwnerKey, u32>,
    checks: HashMap<OwnerKey, Vec<CheckLine>>,
    conversations: HashMap<OwnerKey, Vec<ConversationLine>>,
}

impl Attempts {
    /// The action at `index` started in `owner`'s frame.
    pub fn started(&mut self, owner: OwnerKey, index: u32) {
        if matches!(owner, OwnerKey::Instance(_)) && *self.first.entry(owner).or_insert(index) == index {
            self.checks.remove(&owner);
            self.conversations.remove(&owner);
        }
    }

    /// A check of an action in `owner`'s frame.
    pub fn push(&mut self, owner: OwnerKey, line: CheckLine) {
        if matches!(owner, OwnerKey::Instance(_)) {
            self.checks.entry(owner).or_default().push(line);
        }
    }

    /// A looped call's conversation in `owner`'s frame.
    pub fn converse(&mut self, owner: OwnerKey, line: ConversationLine) {
        if matches!(owner, OwnerKey::Instance(_)) {
            self.conversations.entry(owner).or_default().push(line);
        }
    }

    /// The checks and conversations of the instance's last attempt, which is over.
    pub fn take(&mut self, owner: OwnerKey) -> Left {
        self.first.remove(&owner);
        (self.checks.remove(&owner).unwrap_or_default(), self.conversations.remove(&owner).unwrap_or_default())
    }
}
