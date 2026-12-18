//! The run's rewrite desk (D1463): one actor task holds every rewrite the run has asked for, by
//! key, so concurrent asks for the same text send one call and see the same rewrites, even with
//! `--no-cache`. The first asker gets a ticket to send; later ones wait. A dropped ticket, from
//! an action cancelled part way, passes to the next asker waiting. One task owns the map.

use std::collections::{HashMap, VecDeque};

use tokio::sync::{mpsc, oneshot};
use vc_interfaces::VerdictKey;

use super::Rewrites;

/// What an asker is given: a ticket to send, or the rewrites the run already has.
#[derive(Debug)]
pub enum Turn {
    /// Nobody has the rewrites: send for them, and hand them in with the ticket.
    Send(Ticket),
    /// What the run got for the key, or why it got nothing.
    Done(Result<Rewrites, String>),
}

/// The right to send for a key's rewrites. Handing it in answers every asker waiting; dropping it
/// unanswered passes it on.
#[derive(Debug)]
pub struct Ticket {
    key: VerdictKey,
    desk: mpsc::UnboundedSender<Note>,
    answered: bool,
}

/// What the actor is told.
enum Note {
    Ask(VerdictKey, oneshot::Sender<Turn>),
    Done(VerdictKey, Result<Rewrites, String>),
    Dropped(VerdictKey),
}

/// A key's state: being sent for, with the askers waiting, or done.
enum Slot {
    Sending(VecDeque<oneshot::Sender<Turn>>),
    Done(Result<Rewrites, String>),
}

/// The run's desk. Clones talk to the same actor, which stops with the last of them.
#[derive(Clone, Debug)]
pub struct Desk {
    notes: mpsc::UnboundedSender<Note>,
}

impl Desk {
    /// Starts the actor on the current tokio runtime.
    #[must_use]
    pub fn spawn() -> Self {
        let (notes, mut queue) = mpsc::unbounded_channel::<Note>();
        let desk = notes.downgrade();
        tokio::spawn(async move {
            let mut slots = HashMap::new();
            while let Some(note) = queue.recv().await {
                handle(&mut slots, note, &desk);
            }
        });
        Self { notes }
    }

    /// The turn of an asker for `key`; a ticket of its own when the actor has stopped.
    pub async fn ask(&self, key: VerdictKey) -> Turn {
        let (reply, turn) = oneshot::channel();
        let alone = || Turn::Send(Ticket { key, desk: self.notes.clone(), answered: true });
        if self.notes.send(Note::Ask(key, reply)).is_err() {
            return alone();
        }
        turn.await.unwrap_or_else(|_| alone())
    }
}

impl Ticket {
    /// Hands in what was got for the key, answering every asker waiting.
    pub fn done(mut self, result: Result<Rewrites, String>) {
        self.answered = true;
        drop(self.desk.send(Note::Done(self.key, result)));
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if !self.answered {
            drop(self.desk.send(Note::Dropped(self.key)));
        }
    }
}

/// What the actor does with `note`; `desk` is how a ticket it gives out reaches it again. It is
/// weak, so the actor stops once no desk or ticket is left.
fn handle(slots: &mut HashMap<VerdictKey, Slot>, note: Note, desk: &mpsc::WeakUnboundedSender<Note>) {
    let ticket = |key| {
        let desk = desk.upgrade()?;
        Some(Turn::Send(Ticket { key, desk, answered: false }))
    };
    match note {
        Note::Ask(key, reply) => match slots.get_mut(&key) {
            Some(Slot::Done(result)) => drop(reply.send(Turn::Done(result.clone()))),
            Some(Slot::Sending(waiting)) => waiting.push_back(reply),
            None => {
                if let Some(turn) = ticket(key) {
                    drop(slots.insert(key, Slot::Sending(VecDeque::new())));
                    drop(reply.send(turn));
                }
            }
        },
        Note::Done(key, result) => {
            if let Some(Slot::Sending(waiting)) = slots.insert(key, Slot::Done(result.clone())) {
                for reply in waiting {
                    drop(reply.send(Turn::Done(result.clone())));
                }
            }
        }
        Note::Dropped(key) => passed(slots, key, &ticket),
    }
}

/// The ticket for `key` given to the next asker still waiting; with none, the key is free again.
fn passed(slots: &mut HashMap<VerdictKey, Slot>, key: VerdictKey, ticket: &dyn Fn(VerdictKey) -> Option<Turn>) {
    let Some(Slot::Sending(waiting)) = slots.get_mut(&key) else { return };
    while let Some(reply) = waiting.pop_front() {
        let Some(turn) = ticket(key) else { break };
        match reply.send(turn) {
            Ok(()) => return,
            Err(Turn::Send(mut lost)) => lost.answered = true,
            Err(Turn::Done(_)) => {}
        }
    }
    drop(slots.remove(&key));
}

#[cfg(test)]
#[path = "desk_tests.rs"]
mod tests;
