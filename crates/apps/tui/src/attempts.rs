//! The steps, checks and conversations of each test instance's attempt in progress, kept until
//! the instance finishes.

use std::collections::HashMap;

use vc_engine::{ActionId, OwnerKey};

use crate::check_line::CheckLine;
use crate::run_model::{ConversationLine, RequestLine};
use crate::step_line::StepLine;

/// What a test instance's last attempt left.
#[derive(Debug, Default)]
pub struct Left {
    /// Its steps, in the order they started.
    pub steps: Vec<StepLine>,
    /// Its checks, in the order they ran.
    pub checks: Vec<CheckLine>,
    /// Its looped calls' conversations.
    pub conversations: Vec<ConversationLine>,
}

/// What each test instance's attempt in progress has done. A retry runs the instance again from
/// its first action, so that action starting again begins a new attempt. Only test instances'
/// are kept: no test shows those of `beforeRun` and `beforeAll`.
#[derive(Debug, Default)]
pub struct Attempts {
    first: HashMap<OwnerKey, u32>,
    left: HashMap<OwnerKey, Left>,
}

impl Attempts {
    /// The action `action`, named `name`, started in `owner`'s frame.
    pub fn started(&mut self, owner: OwnerKey, action: ActionId, name: String) {
        if !matches!(owner, OwnerKey::Instance(_)) {
            return;
        }
        if *self.first.entry(owner).or_insert_with(|| action.index()) == action.index() {
            self.left.remove(&owner);
        }
        self.left.entry(owner).or_default().steps.push(StepLine::started(action, name));
    }

    /// The last step `action` of `owner` sent `request`.
    pub fn exchanged(&mut self, owner: OwnerKey, action: ActionId, request: &RequestLine) {
        if let Some(step) = self.step(owner, action) {
            (step.request, step.status, step.millis) =
                (Some(request.request.clone()), Some(request.status), Some(request.millis));
        }
    }

    /// The last step `action` of `owner` ended, `failed` or not.
    pub fn finished(&mut self, owner: OwnerKey, action: ActionId, failed: bool) {
        if let Some(step) = self.step(owner, action) {
            step.failed = Some(failed);
        }
    }

    /// A check of an action in `owner`'s frame.
    pub fn push(&mut self, owner: OwnerKey, line: CheckLine) {
        if let Some(left) = self.of(owner) {
            left.checks.push(line);
        }
    }

    /// A looped call's conversation in `owner`'s frame.
    pub fn converse(&mut self, owner: OwnerKey, line: ConversationLine) {
        if let Some(left) = self.of(owner) {
            left.conversations.push(line);
        }
    }

    /// What the instance's last attempt left, which is over.
    pub fn take(&mut self, owner: OwnerKey) -> Left {
        self.first.remove(&owner);
        self.left.remove(&owner).unwrap_or_default()
    }

    /// What `owner`'s attempt has left so far, when it is a test instance.
    fn of(&mut self, owner: OwnerKey) -> Option<&mut Left> {
        matches!(owner, OwnerKey::Instance(_)).then(|| self.left.entry(owner).or_default())
    }

    /// The last step `action` of `owner`, when it started.
    fn step(&mut self, owner: OwnerKey, action: ActionId) -> Option<&mut StepLine> {
        self.left.get_mut(&owner)?.steps.iter_mut().rev().find(|step| step.action == action)
    }
}
