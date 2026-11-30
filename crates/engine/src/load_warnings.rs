//! The warnings a load run's iterations raise (V5108, V5128, V5129, …), counted by code and
//! message for the run's notices (#128, D770).

use std::collections::BTreeMap;

use tokio::sync::mpsc::Receiver;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use vc_diagnostics::escape;
use vc_executor::EventBus;
use vc_model::{Event, Feed};

/// Warnings the bus may queue before the tally takes them; more are counted as missed.
const ROOM: usize = 1024;

/// Distinct warnings the tally keeps apart; any others only add to its `others` count.
const KEPT: usize = 100;

/// Distinct warnings the notices name, most frequent first.
const SHOWN: usize = 10;

/// A warning's code and its masked message.
type Key = (Option<String>, String);

/// The warnings counted so far.
#[derive(Debug, Default)]
struct Tally {
    counts: BTreeMap<Key, u64>,
    /// Warnings past the first [`KEPT`] distinct ones.
    others: u64,
    /// Warnings the bus dropped because the tally fell behind.
    missed: u64,
}

/// Counts a load run's warnings while it runs.
#[derive(Debug)]
pub struct Watch {
    stop: oneshot::Sender<()>,
    task: JoinHandle<(Tally, Receiver<Feed>)>,
}

impl Watch {
    /// Starts counting the warnings published on `bus` from now on.
    pub fn start(bus: &EventBus) -> Self {
        let feed = bus.subscribe_to(ROOM, |event| matches!(event, Event::Warned { .. }));
        let (stop, stopped) = oneshot::channel();
        Self { stop, task: tokio::spawn(tally(feed, stopped)) }
    }

    /// Once everything published on `bus` so far is counted: one notice per distinct warning,
    /// `V5128: The response has GraphQL errors: … (312 times)`, most frequent first.
    ///
    /// The bus hands over a missed count only where the feed has room, so it is flushed again
    /// once the tally has emptied the feed, and the count it was still owed is taken last.
    pub async fn notices(self, bus: &EventBus) -> Vec<String> {
        bus.flush().await;
        self.stop.send(()).ok();
        let Ok((mut tally, mut feed)) = self.task.await else { return Vec::new() };
        bus.flush().await;
        tally.drain(&mut feed);
        tally.notices()
    }
}

/// Counts what `feed` brings until `stopped`, then what it still holds, and gives the feed back.
async fn tally(mut feed: Receiver<Feed>, mut stopped: oneshot::Receiver<()>) -> (Tally, Receiver<Feed>) {
    let mut tally = Tally::default();
    loop {
        tokio::select! {
            biased;
            Some(item) = feed.recv() => tally.add(item),
            _ = &mut stopped => break,
        }
    }
    tally.drain(&mut feed);
    (tally, feed)
}

impl Tally {
    /// Counts what `feed` holds now, without waiting.
    fn drain(&mut self, feed: &mut Receiver<Feed>) {
        while let Ok(item) = feed.try_recv() {
            self.add(item);
        }
    }

    fn add(&mut self, item: Feed) {
        match item {
            Feed::Event(sequenced) => {
                if let Event::Warned { warning, .. } = sequenced.event {
                    self.count((warning.code, warning.message));
                }
            }
            Feed::Missed { count } => self.missed += count,
        }
    }

    fn count(&mut self, key: Key) {
        if let Some(count) = self.counts.get_mut(&key) {
            *count += 1;
        } else if self.counts.len() < KEPT {
            self.counts.insert(key, 1);
        } else {
            self.others += 1;
        }
    }

    fn notices(self) -> Vec<String> {
        let mut counted: Vec<(Key, u64)> = self.counts.into_iter().collect();
        counted.sort_by(|((code, _), first), ((other, _), second)| {
            second.cmp(first).then_with(|| code.is_none().cmp(&other.is_none()))
        });
        let unnamed = counted.iter().skip(SHOWN).map(|(_, count)| count).sum::<u64>() + self.others;
        let named = counted.into_iter().take(SHOWN).map(|((code, message), count)| line(code, &message, count));
        let unnamed = (unnamed > 0).then(|| format!("{unnamed} more {} like these", warnings(unnamed)));
        let missed = (self.missed > 0).then(|| {
            format!(
                "{} {} not counted: they came faster than the run could tally them",
                self.missed,
                warnings(self.missed)
            )
        });
        named.chain(unnamed).chain(missed).collect()
    }
}

/// `V5128: <message> (312 times)`, the message made safe to print.
fn line(code: Option<String>, message: &str, count: u64) -> String {
    let often = if count == 1 { "once".to_owned() } else { format!("{count} times") };
    let message = escape(message);
    code.map_or_else(|| format!("{message} ({often})"), |code| format!("{code}: {message} ({often})"))
}

/// `warning` for one, `warnings` for any other count.
const fn warnings(count: u64) -> &'static str {
    if count == 1 { "warning" } else { "warnings" }
}

#[cfg(test)]
#[path = "load_warnings_tests.rs"]
mod tests;
