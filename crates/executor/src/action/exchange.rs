//! The pure core of a stream call's `exchange` (D377, D378): which written item comes next, and
//! which message each `receive` entry paired with. The stream driver does the I/O and judges
//! each message against the waiting group's checks; the cursor only keeps the place.

use crate::pairing::Pairing;

/// One written `exchange` item, as the cursor sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A `send`: the driver sends its rendered value.
    Send,
    /// A `receive` with this many entries: 1 for one check, the list's length for a group.
    Receive(usize),
}

/// What one message did to the exchange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fed {
    /// It adds nothing to the `receive` that waits, or none waits.
    Skipped,
    /// It fits an entry of item `item`, whose group still waits for more.
    Held {
        /// The written item.
        item: usize,
    },
    /// It completed item `item`.
    Met {
        /// The written item.
        item: usize,
        /// The message each entry paired with, as its index among the messages fed, in written
        /// order.
        pairs: Vec<usize>,
    },
}

/// The `receive` still waiting when the stream ends or the time limit passes (V5130).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmet {
    /// The written item.
    pub item: usize,
    /// Its entries with no message of their own yet.
    pub entries: Vec<usize>,
    /// The index of the first message fed since the last item was met.
    pub since: usize,
}

/// The place in one call's exchange. Messages are numbered in the order they are fed.
#[derive(Debug)]
pub struct ExchangeCursor {
    items: Vec<Item>,
    at: usize,
    fed: usize,
    since: usize,
    /// The messages kept for the waiting group, by their index among the messages fed.
    kept: Vec<usize>,
    /// The waiting group's entries paired with the kept messages, grown one message at a time.
    pairing: Pairing,
}

impl ExchangeCursor {
    /// A cursor before the first of `items`.
    #[must_use]
    pub fn new(items: Vec<Item>) -> Self {
        let mut cursor =
            Self { items, at: 0, fed: 0, since: 0, kept: Vec::new(), pairing: Pairing::new(Vec::new(), 0) };
        cursor.pass_empty_groups();
        cursor
    }

    /// The `send` item to send now, if the exchange is at one; the cursor moves past it.
    pub fn next_send(&mut self) -> Option<usize> {
        let item = self.at;
        (self.items.get(item) == Some(&Item::Send)).then(|| {
            self.advance();
            item
        })
    }

    /// The `receive` item that waits for messages, if the exchange is at one.
    #[must_use]
    pub fn receiving(&self) -> Option<usize> {
        self.group().map(|_| self.at)
    }

    /// Feeds the next message, given the entries of the waiting group it fits.
    ///
    /// A message is kept while one entry it fits holds fewer messages than the group has
    /// entries: such an entry can always take one of those it holds, so later ones add nothing,
    /// and the pairing stays bounded on an endless stream.
    pub fn feed(&mut self, fits: &[usize]) -> Fed {
        let message = self.fed;
        self.fed += 1;
        let Some(size) = self.group() else { return Fed::Skipped };
        if !fits.iter().any(|&entry| self.pairing.fitting(entry).is_some_and(|held| held < size)) {
            return Fed::Skipped;
        }
        self.kept.push(message);
        self.pairing.push(fits);
        let item = self.at;
        if !self.pairing.is_full() {
            return Fed::Held { item };
        }
        let messages = self.pairing.matched().iter().map(|slot| slot.and_then(|slot| self.kept.get(slot).copied()));
        let pairs: Option<Vec<usize>> = messages.collect();
        debug_assert!(pairs.is_some(), "a full pairing names a kept message for every entry");
        let Some(pairs) = pairs else { return Fed::Held { item } };
        self.advance();
        self.since = self.fed;
        Fed::Met { item, pairs }
    }

    /// The `receive` still waiting, with its open entries, or `None` once none waits.
    #[must_use]
    pub fn unmet(&self) -> Option<Unmet> {
        self.group()?;
        let slots = self.pairing.matched().iter().enumerate();
        let entries = slots.filter_map(|(entry, slot)| slot.is_none().then_some(entry)).collect();
        Some(Unmet { item: self.at, entries, since: self.since })
    }

    /// Whether every item is done.
    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.at >= self.items.len()
    }

    /// Whether a `send` item is still ahead, so the client has more to send (D829).
    #[must_use]
    pub fn sends_ahead(&self) -> bool {
        self.items.get(self.at..).is_some_and(|ahead| ahead.contains(&Item::Send))
    }

    /// Whether the exchange has no `receive` with an entry, so the call reads until the server
    /// closes.
    #[must_use]
    pub fn reads_to_end(&self) -> bool {
        !self.items.iter().any(|item| matches!(item, Item::Receive(entries) if *entries > 0))
    }

    /// The waiting group's size.
    fn group(&self) -> Option<usize> {
        match self.items.get(self.at) {
            Some(&Item::Receive(size)) => Some(size),
            _ => None,
        }
    }

    fn advance(&mut self) {
        self.at += 1;
        self.pass_empty_groups();
    }

    /// Moves past `receive` groups with no entries: they wait for nothing. The exchange shape
    /// is to refuse an empty list, so this only guards the cursor. The group it stops at starts
    /// with no messages kept.
    fn pass_empty_groups(&mut self) {
        while self.items.get(self.at) == Some(&Item::Receive(0)) {
            self.at += 1;
        }
        self.kept.clear();
        self.pairing = Pairing::new(vec![Vec::new(); self.group().unwrap_or(0)], 0);
    }
}

#[cfg(test)]
#[path = "exchange_tests.rs"]
mod tests;
