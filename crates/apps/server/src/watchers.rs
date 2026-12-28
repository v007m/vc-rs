//! The open file watches of one server (D1818): at most [`WATCHERS`] at once, as each holds an
//! engine watcher and one of the browser's few connections to the host. A task of its own counts
//! them, so no state is shared; a watch holds its [`Slot`] until it ends.

use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};

/// The most file watches a server keeps open at once.
pub const WATCHERS: usize = 4;

/// The keeper of the open watches.
pub struct Watchers {
    asks: mpsc::UnboundedSender<Ask>,
}

/// A watch's place among the open ones; dropping it frees the place.
pub struct Slot {
    _held: oneshot::Receiver<()>,
}

/// A watch asking for a place: `held` closes when it ends, `reply` says whether it has one.
struct Ask {
    held: oneshot::Sender<()>,
    reply: oneshot::Sender<bool>,
}

impl Watchers {
    /// The keeper, as a task on `runtime`.
    pub fn spawn(runtime: &Handle) -> Self {
        let (asks, inbox) = mpsc::unbounded_channel();
        drop(runtime.spawn(keep(inbox)));
        Self { asks }
    }

    /// A place for one more watch; `None` when all are taken or the keeper has gone.
    pub async fn take(&self) -> Option<Slot> {
        let (held, slot) = oneshot::channel();
        let (reply, granted) = oneshot::channel();
        self.asks.send(Ask { held, reply }).ok()?;
        granted.await.ok()?.then_some(Slot { _held: slot })
    }
}

/// Grants places while fewer than [`WATCHERS`] watches are open.
async fn keep(mut asks: mpsc::UnboundedReceiver<Ask>) {
    let mut open: Vec<oneshot::Sender<()>> = Vec::new();
    while let Some(Ask { held, reply }) = asks.recv().await {
        open.retain(|slot| !slot.is_closed());
        let room = open.len() < WATCHERS;
        if room {
            open.push(held);
        }
        let _ = reply.send(room);
    }
}

#[cfg(test)]
mod tests {
    use tokio::runtime::Handle;

    use super::{WATCHERS, Watchers};

    #[tokio::test]
    async fn four_watches_get_a_place_and_a_fifth_waits_for_one_to_end() {
        let watchers = Watchers::spawn(&Handle::current());
        let mut open = Vec::new();
        for _ in 0..WATCHERS {
            open.push(watchers.take().await.expect("a place"));
        }
        assert_eq!(WATCHERS, 4);
        assert!(watchers.take().await.is_none(), "no fifth place");
        drop(open.pop());
        assert!(watchers.take().await.is_some(), "the ended watch's place is free");
    }
}
