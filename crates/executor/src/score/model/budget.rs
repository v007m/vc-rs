//! A run's judge budget (D1246), its simulated users' (D1372) and its rewriters' (D1465): one
//! actor task each counts the calls booked and what they cost, so every score, conversation or
//! paraphrase in the run, whatever task it runs on, draws on one budget without a lock. The three
//! are the same code, named by a label.

use tokio::sync::{mpsc, oneshot};
use vc_model::{AiBudget, PoolBudget};

use crate::ai::usd_text;

/// What the actor is told.
enum Ask {
    /// Book `calls`, all of a score's at once, and say whether they fit.
    Book(u64, oneshot::Sender<Booking>),
    /// Count what one call cost, in picodollars.
    Spend(u64),
    /// Give back booked calls that were not made.
    Release(u64),
}

/// Whether a score's calls fit the budget.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Booking {
    /// They fit, and are counted.
    Booked,
    /// They do not: the reason, and whether this is the run's first refusal (V5148).
    Spent { reason: String, first: bool },
}

/// A run's budget. Clones talk to the same actor, which stops with the last of them.
#[derive(Clone, Debug)]
pub struct Budget {
    asks: mpsc::UnboundedSender<Ask>,
}

/// What a budget allows, and the label its refusals name it by: `judge`.
struct Limit {
    label: &'static str,
    calls: u32,
    cost: Option<u64>,
}

/// The actor's counts.
struct Counts {
    limit: Limit,
    calls: u64,
    cost: u64,
    refused: bool,
}

impl Budget {
    /// Starts the judges' actor on the current tokio runtime, allowing `limit` (D1246).
    #[must_use]
    pub fn spawn(limit: AiBudget) -> Self {
        Self::start(Limit { label: "judge", calls: limit.calls, cost: limit.cost })
    }

    /// Starts the simulated users' actor, allowing `limit` (D1372).
    #[must_use]
    pub fn users(limit: PoolBudget) -> Self {
        Self::start(Limit { label: "simulated-user", calls: limit.calls, cost: limit.cost })
    }

    /// Starts the `paraphrase` pipes' actor, allowing `limit` (D1465).
    #[must_use]
    pub fn paraphrase(limit: PoolBudget) -> Self {
        Self::start(Limit { label: "paraphrase", calls: limit.calls, cost: limit.cost })
    }

    fn start(limit: Limit) -> Self {
        let (asks, mut queue) = mpsc::unbounded_channel::<Ask>();
        tokio::spawn(async move {
            let mut counts = Counts { limit, calls: 0, cost: 0, refused: false };
            while let Some(ask) = queue.recv().await {
                match ask {
                    Ask::Book(calls, reply) => drop(reply.send(counts.book(calls))),
                    Ask::Spend(cost) => counts.cost = counts.cost.saturating_add(cost),
                    Ask::Release(calls) => counts.calls = counts.calls.saturating_sub(calls),
                }
            }
        });
        Self { asks }
    }

    /// Books `calls`, all a score or a conversation may send; refused once the calls or the
    /// cost are spent, or the actor has stopped.
    pub async fn book(&self, calls: usize) -> Booking {
        let (reply, answer) = oneshot::channel();
        let calls = u64::try_from(calls).unwrap_or(u64::MAX);
        let stopped = || Booking::Spent { reason: "the run's budget has stopped".to_owned(), first: false };
        if self.asks.send(Ask::Book(calls, reply)).is_err() {
            return stopped();
        }
        answer.await.unwrap_or_else(|_| stopped())
    }

    /// Counts what one call cost, in picodollars.
    pub fn spend(&self, cost: u64) {
        drop(self.asks.send(Ask::Spend(cost)));
    }

    /// Gives back `calls` booked but not made: a conversation's unused user turns.
    pub fn release(&self, calls: u32) {
        drop(self.asks.send(Ask::Release(u64::from(calls))));
    }
}

impl Counts {
    fn book(&mut self, calls: u64) -> Booking {
        let reason = self.spent(calls);
        let Some(reason) = reason else {
            self.calls += calls;
            return Booking::Booked;
        };
        let first = !self.refused;
        self.refused = true;
        Booking::Spent { reason, first }
    }

    /// Why `calls` more do not fit; `None` when they do. The cost is a soft cap: calls in
    /// flight may pass it (D1246).
    fn spent(&self, calls: u64) -> Option<String> {
        let (label, limit) = (self.limit.label, u64::from(self.limit.calls));
        if self.calls.saturating_add(calls) > limit {
            return Some(format!("the run's {label} budget is spent: {} of {limit} calls", self.calls));
        }
        let cost = self.limit.cost.filter(|cost| self.cost >= *cost)?;
        Some(format!("the run's {label} budget is spent: ${} of ${}", usd_text(self.cost), usd_text(cost)))
    }
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
