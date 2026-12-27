//! One action's answers to its asking pipes (D1448): what its rounds were given, and, while it
//! collects, the questions its render put that have no answer yet.

use std::cell::Cell;

use serde_json::Value;
use vc_template::{Answers, Ask};

/// The answers an action's render reads. A collecting memo answers a new question with its
/// input unchanged, so the render completes, and notes it; an answering one has no answer for a
/// new question, which fails the pipe (V5159).
#[derive(Default)]
pub struct AskMemo {
    given: Vec<(Ask, Value)>,
    collecting: bool,
    /// The questions put that have no answer, in order, once each; read like `values::Reads`.
    asked: Cell<Vec<Ask>>,
}

impl AskMemo {
    /// The same answers, collecting new questions.
    #[must_use]
    pub fn collecting(&self) -> Self {
        Self { given: self.given.clone(), collecting: true, asked: Cell::default() }
    }

    /// The same answers, in the same mode, with nothing noted yet.
    #[must_use]
    pub fn copied(&self) -> Self {
        Self { given: self.given.clone(), collecting: self.collecting, asked: Cell::default() }
    }

    /// The same answers, answering only what was given.
    #[must_use]
    pub fn answering(self) -> Self {
        Self { collecting: false, asked: Cell::default(), ..self }
    }

    /// Keeps `answer` as the answer to `ask`.
    pub fn give(&mut self, ask: Ask, answer: Value) {
        self.given.push((ask, answer));
    }

    /// The questions put that have no answer, and forgets them.
    pub fn take_asked(&self) -> Vec<Ask> {
        self.asked.take()
    }

    /// Whether it holds none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.given.is_empty()
    }

    fn note(&self, ask: &Ask) {
        let mut asked = self.asked.take();
        if !asked.contains(ask) {
            asked.push(ask.clone());
        }
        self.asked.set(asked);
    }
}

impl std::fmt::Debug for AskMemo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AskMemo")
            .field("given", &self.given)
            .field("collecting", &self.collecting)
            .finish_non_exhaustive()
    }
}

impl Answers for AskMemo {
    fn answer(&self, ask: &Ask) -> Option<Value> {
        if let Some((_, answer)) = self.given.iter().find(|(given, _)| given == ask) {
            return Some(answer.clone());
        }
        if !self.collecting {
            return None;
        }
        self.note(ask);
        Some(ask.input.clone())
    }
}

#[cfg(test)]
#[path = "answers_tests.rs"]
mod tests;
