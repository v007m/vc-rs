//! The exchanges a run keeps for the Exchange view (D1567): every failing instance's, and the
//! newest passing ones', up to a cap on the bytes they hold in all. The oldest go first.

use std::collections::{HashMap, VecDeque};

use crate::exchange_model::KeptExchange;

/// How many exchanges the store keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most passing instances whose exchanges are kept, the newest.
    pub passing: usize,
    /// The most bytes kept in all, failing instances' included.
    pub bytes: usize,
}

impl Default for Limits {
    /// The newest 200 passing instances, and 32 MiB in all.
    fn default() -> Self {
        Self { passing: 200, bytes: 32 * 1024 * 1024 }
    }
}

/// An instance whose exchanges are kept, in the order it finished.
#[derive(Clone, Copy, Debug)]
struct Entry {
    key: usize,
    bytes: usize,
    failing: bool,
}

/// The kept exchanges by finished instance.
#[derive(Debug, Default)]
pub struct ExchangeStore {
    limits: Limits,
    kept: HashMap<usize, Vec<KeptExchange>>,
    order: VecDeque<Entry>,
    bytes: usize,
    passing: usize,
}

impl ExchangeStore {
    /// Keeps the exchanges of the instance finished as `key`, then drops the oldest over the
    /// limits.
    pub fn keep(&mut self, key: usize, exchanges: Vec<KeptExchange>, failing: bool) {
        if exchanges.is_empty() {
            return;
        }
        let bytes = exchanges.iter().map(KeptExchange::bytes).sum();
        self.kept.insert(key, exchanges);
        self.order.push_back(Entry { key, bytes, failing });
        self.bytes += bytes;
        self.passing += usize::from(!failing);
        while self.passing > self.limits.passing {
            self.drop_oldest(|entry| !entry.failing);
        }
        while self.bytes > self.limits.bytes && !self.order.is_empty() {
            self.drop_oldest(|_| true);
        }
    }

    /// The exchange at `index` of the instance finished as `key`, when it is still kept.
    pub fn get(&self, key: usize, index: usize) -> Option<&KeptExchange> {
        self.kept.get(&key)?.get(index)
    }

    /// Drops the oldest instance's exchanges that `which` picks.
    fn drop_oldest(&mut self, which: impl Fn(&Entry) -> bool) {
        let Some(at) = self.order.iter().position(which) else { return };
        let Some(entry) = self.order.remove(at) else { return };
        self.kept.remove(&entry.key);
        self.bytes -= entry.bytes;
        self.passing -= usize::from(!entry.failing);
    }
}

#[cfg(test)]
#[path = "exchange_store_tests.rs"]
mod tests;
