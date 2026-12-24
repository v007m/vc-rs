//! Where each request a run sent goes in the Requests pane once the run is done (D1565, #113):
//! in plan order, so a finished run's pane is the same however its files and instances were
//! scheduled. While the run goes, the pane keeps arrival order.

use std::collections::{HashMap, HashSet};

use vc_engine::{InstanceId, Names, OwnerKey};

/// A request's place in plan order: its group (`beforeRun`, a file, `afterRun`), the file's plan
/// position, its part of the file (`beforeAll`, an instance by plan position, `afterAll`), then
/// its order within its owner.
pub type Place = (u8, usize, u8, usize, u32);

/// The plan's positions, and which owners have sent requests so far.
#[derive(Debug, Default)]
pub struct RequestOrder {
    files: HashMap<String, usize>,
    instances: HashMap<InstanceId, (usize, usize)>,
    begun: HashSet<usize>,
    run_begun: bool,
    sent: HashMap<OwnerKey, u32>,
}

impl RequestOrder {
    /// The positions of the run `names` names, each file at its first instance's place.
    pub fn new(names: &Names) -> Self {
        let mut order = Self::default();
        for (position, planned) in names.planned().iter().enumerate() {
            let next = order.files.len();
            let file = *order.files.entry(names.file_of(planned.test)).or_insert(next);
            order.instances.insert(planned.instance, (file, position));
        }
        order
    }

    /// `instance`'s position in the plan, when it is planned.
    pub fn position(&self, instance: InstanceId) -> Option<usize> {
        self.instances.get(&instance).map(|(_, position)| *position)
    }

    /// The place of the next request sent in `owner`'s frame. A run's or file's request sent
    /// once a test instance of it has sent one is its `afterRun` or `afterAll`.
    pub fn place(&mut self, names: &Names, owner: OwnerKey) -> Place {
        let count = self.sent.entry(owner).or_insert(0);
        let within = *count;
        *count += 1;
        match owner {
            OwnerKey::Run => (if self.run_begun { 2 } else { 0 }, 0, 0, 0, within),
            OwnerKey::File(file) => {
                self.run_begun = true;
                let rank = self.files.get(names.file(file)).copied().unwrap_or(usize::MAX);
                (1, rank, if self.begun.contains(&rank) { 2 } else { 0 }, 0, within)
            }
            OwnerKey::Instance(instance) => {
                self.run_begun = true;
                let (file, position) = self.instances.get(&instance).copied().unwrap_or((usize::MAX, usize::MAX));
                self.begun.insert(file);
                (1, file, 1, position, within)
            }
        }
    }
}
