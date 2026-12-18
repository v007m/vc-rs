//! What the recorder files under an action until the action ends, and then, for an action of a
//! test instance, under the instance until the test ends: exchanges and conversations.

use std::collections::HashMap;

use vc_model::{ActionId, InstanceId, OwnerKey};

/// Items filed by action, then by instance.
#[derive(Debug)]
pub struct Filing<T> {
    pending: HashMap<(OwnerKey, ActionId), Vec<T>>,
    open: HashMap<InstanceId, Vec<T>>,
}

impl<T> Default for Filing<T> {
    fn default() -> Self {
        Self { pending: HashMap::new(), open: HashMap::new() }
    }
}

impl<T> Filing<T> {
    /// Files `item` under `owner`'s `action`.
    pub fn add(&mut self, (owner, action): (OwnerKey, ActionId), item: T) {
        self.pending.entry((owner, action)).or_default().push(item);
    }

    /// The items of `action`, which ended: an instance's are filed under it and none returned;
    /// the run's or a file's are returned.
    pub fn settle(&mut self, (owner, action): (OwnerKey, ActionId)) -> Vec<T> {
        let items = self.pending.remove(&(owner, action)).unwrap_or_default();
        let OwnerKey::Instance(instance) = owner else { return items };
        self.open.entry(instance).or_default().extend(items);
        Vec::new()
    }

    /// The items filed under `instance`, which ended.
    pub fn close(&mut self, instance: Option<InstanceId>) -> Vec<T> {
        instance.and_then(|instance| self.open.remove(&instance)).unwrap_or_default()
    }
}
