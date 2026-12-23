use std::collections::HashMap;

/// The Digest nonces `/digest/…` issued: how many answers each took and the highest count seen.
#[derive(Default)]
pub struct Nonces {
    issued: HashMap<String, Issued>,
}

#[derive(Default)]
struct Issued {
    answers: u64,
    count: u64,
}

/// What one answer to a nonce is.
#[derive(Debug, PartialEq, Eq)]
pub enum Use {
    /// The nonce was never issued.
    Unknown,
    /// The nonce took all the answers it allows.
    Stale,
    /// The count is not above the last one: a replay.
    Replayed,
    /// Taken.
    Fresh,
}

impl Nonces {
    pub fn issue(&mut self, nonce: String) {
        self.issued.insert(nonce, Issued::default());
    }

    /// Takes one answer to `nonce` with `count` (none in the RFC 2069 form), if the nonce has
    /// taken fewer than `limit` answers and the count is above the last.
    pub fn answer(&mut self, nonce: &str, count: Option<u64>, limit: Option<u64>) -> Use {
        let Some(issued) = self.issued.get_mut(nonce) else { return Use::Unknown };
        if limit.is_some_and(|limit| issued.answers >= limit) {
            return Use::Stale;
        }
        let count = count.unwrap_or(issued.count + 1);
        if count <= issued.count {
            return Use::Replayed;
        }
        (issued.answers, issued.count) = (issued.answers + 1, count);
        Use::Fresh
    }
}
