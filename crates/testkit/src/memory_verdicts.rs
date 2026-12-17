use std::collections::BTreeMap;
use std::sync::mpsc::{self, Sender};

use serde_json::Value;
use vc_interfaces::{CacheStoreError, VerdictKey, VerdictStore};

/// The verdicts, by key.
type Verdicts = BTreeMap<VerdictKey, Value>;

/// A job the store's thread runs against its verdicts.
type Job = Box<dyn FnOnce(&mut Verdicts) + Send>;

/// A verdict cache held in memory, with no cap.
///
/// A small thread owns the verdicts, so the store is shared without a lock. Clones talk to the
/// same thread, so a test can keep one to look at what the executor kept.
#[derive(Clone, Debug)]
pub struct MemoryVerdictStore {
    jobs: Sender<Job>,
}

impl MemoryVerdictStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        let (jobs, inbox) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            let mut verdicts = Verdicts::new();
            for job in inbox {
                job(&mut verdicts);
            }
        });
        Self { jobs }
    }

    fn ask<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Verdicts) -> T + Send + 'static,
    ) -> Result<T, CacheStoreError> {
        let (reply, answer) = mpsc::channel();
        let sent = self.jobs.send(Box::new(move |verdicts| drop(reply.send(job(verdicts)))));
        sent.ok().and_then(|()| answer.recv().ok()).ok_or(CacheStoreError::Stopped)
    }
}

impl Default for MemoryVerdictStore {
    fn default() -> Self {
        Self::new()
    }
}

impl VerdictStore for MemoryVerdictStore {
    fn get(&self, key: &VerdictKey) -> Result<Option<Value>, CacheStoreError> {
        let key = *key;
        self.ask(move |verdicts| verdicts.get(&key).cloned())
    }

    fn put(&self, key: &VerdictKey, verdict: &Value) -> Result<(), CacheStoreError> {
        let (key, verdict) = (*key, verdict.clone());
        self.ask(move |verdicts| drop(verdicts.insert(key, verdict)))
    }

    fn clear(&self) -> Result<usize, CacheStoreError> {
        self.ask(|verdicts| std::mem::take(verdicts).len())
    }
}

#[cfg(test)]
mod tests {
    use super::MemoryVerdictStore;
    use crate::verdict_store_suite;

    #[test]
    fn passes_the_verdict_store_suite() {
        verdict_store_suite(&mut || Box::new(MemoryVerdictStore::new()));
    }
}
