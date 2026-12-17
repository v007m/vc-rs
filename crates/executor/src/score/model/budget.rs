//! A run's judge budget (D1246): one actor task counts the calls model scores book and what
//! their calls cost, so every score in the run, whatever task it runs on, draws on one budget
//! without a lock.

use tokio::sync::{mpsc, oneshot};
use vc_model::AiBudget;

use crate::ai::usd_text;

/// What the actor is told.
enum Ask {
    /// Book `calls`, all of a score's at once, and say whether they fit.
    Book(u64, oneshot::Sender<Booking>),
    /// Count what one call cost, in picodollars.
    Spend(u64),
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

/// The run's judge budget. Clones talk to the same actor, which stops with the last of them.
#[derive(Clone, Debug)]
pub struct Budget {
    asks: mpsc::UnboundedSender<Ask>,
}

/// The actor's counts.
struct Counts {
    limit: AiBudget,
    calls: u64,
    cost: u64,
    refused: bool,
}

impl Budget {
    /// Starts the actor on the current tokio runtime, allowing `limit`.
    #[must_use]
    pub fn spawn(limit: AiBudget) -> Self {
        let (asks, mut queue) = mpsc::unbounded_channel::<Ask>();
        tokio::spawn(async move {
            let mut counts = Counts { limit, calls: 0, cost: 0, refused: false };
            while let Some(ask) = queue.recv().await {
                match ask {
                    Ask::Book(calls, reply) => drop(reply.send(counts.book(calls))),
                    Ask::Spend(cost) => counts.cost = counts.cost.saturating_add(cost),
                }
            }
        });
        Self { asks }
    }

    /// Books `calls`, all a score sends; refused once the calls or the cost are spent, or the
    /// actor has stopped.
    pub async fn book(&self, calls: usize) -> Booking {
        let (reply, answer) = oneshot::channel();
        let calls = u64::try_from(calls).unwrap_or(u64::MAX);
        let stopped = || Booking::Spent { reason: "the run's judge budget has stopped".to_owned(), first: false };
        if self.asks.send(Ask::Book(calls, reply)).is_err() {
            return stopped();
        }
        answer.await.unwrap_or_else(|_| stopped())
    }

    /// Counts what one call cost, in picodollars.
    pub fn spend(&self, cost: u64) {
        drop(self.asks.send(Ask::Spend(cost)));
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
        let limit = u64::from(self.limit.calls);
        if self.calls + calls > limit {
            return Some(format!("the run's judge budget is spent: {} of {limit} calls", self.calls));
        }
        let cost = self.limit.cost.filter(|cost| self.cost >= *cost)?;
        Some(format!("the run's judge budget is spent: ${} of ${}", usd_text(self.cost), usd_text(cost)))
    }
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
