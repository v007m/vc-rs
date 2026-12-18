//! The simulated user's side of a conversation (E8b, D1371, D1372): its turns booked on the
//! run's users budget before the first ask, each of its messages asked of its api through the
//! call's nested sender, rendered in the api's isolated scope with `prompt` bound, and each reply
//! kept on the turn it answered. Its unused turns go back when the conversation ends.

use vc_model::{SimUser, UserLine};

use super::super::call::Nested;
use super::broke;
use super::shell::Shell;
use super::user::{Line, Talk};
use crate::machine::{ConversationInput, Heard};
use crate::score::{Booking, Budget, ModelScoring};
use crate::{Redactor, usd};

impl<'s> Shell<'s, '_> {
    /// Books `turns` on the run's simulated users' budget, all at once (D1372); a refusal
    /// breaks the conversation before the model is asked (V5156).
    pub async fn book(&mut self, turns: u32) -> ConversationInput {
        if let Some(budget) = self.users() {
            let wanted = usize::try_from(turns).unwrap_or(usize::MAX);
            if let Booking::Spent { reason, .. } = budget.book(wanted).await {
                return ConversationInput::Broke(broke(&format!("{reason}; raise `ai.budget.users`")));
            }
        }
        if let Some(user) = self.log.user.as_mut() {
            user.booked = turns;
        }
        ConversationInput::Booked
    }

    /// Asks the simulated user for its next message; an empty, failed or unreadable reply
    /// breaks the conversation (V5156).
    pub async fn ask_user(&mut self) -> ConversationInput {
        match self.hear().await {
            Ok(heard) => ConversationInput::UserSaid(heard),
            Err(why) => ConversationInput::Broke(broke(&format!("the simulated user gave no message: {why}"))),
        }
    }

    /// Gives `unused` booked user turns back to the run's budget.
    pub fn release(&self, unused: u32) {
        if let Some(budget) = self.users().filter(|_| unused > 0) {
            budget.release(unused);
        }
    }

    async fn hear(&mut self) -> Result<Heard, String> {
        let user = self.looped.spec.user.as_ref().ok_or("the call has no `loop.user`")?;
        let nested = self.trip.nested().ok_or("the call makes no model calls")?;
        if let Some(log) = self.log.user.as_mut() {
            log.asked += 1;
        }
        if self.talk.lines.is_empty() {
            let scenario = self.render.text(&user.scenario).map_err(|error| format!("its `scenario`: {error}"))?;
            let opening = self.log.opening.clone().unwrap_or_default();
            self.talk = opened(nested.redactor(), user, (scenario, opening)).await;
        }
        let answer = self.log.last.as_ref().map(|last| last.answer.text.clone()).unwrap_or_default();
        self.talk.lines.push(Line::Agent(nested.redactor().masked_text(&answer).await));
        let reply = nested.send(nested.prepare(user.api, self.talk.prompt())?).await?;
        if let Some((cost, budget)) = reply.cost.zip(self.users()) {
            budget.spend(cost);
        }
        let text = reply.answer.text.trim().to_owned();
        if text.is_empty() {
            return Err("it wrote nothing".to_owned());
        }
        let usage = reply.answer.to_json()["usage"].clone();
        let cost = reply.cost.and_then(|cost| usd(cost).as_number().cloned());
        self.log.heard(UserLine { text: text.clone(), usage, cost }, reply.cost);
        self.talk.lines.push(Line::User(text.clone()));
        Ok(Heard { stop: user.stops(&text), text })
    }

    /// The run's simulated users' budget; `None` when their calls are not counted.
    fn users(&self) -> Option<&'s Budget> {
        self.trip.nested().and_then(Nested::scoring).and_then(ModelScoring::users)
    }
}

/// What the simulated user is shown first: its rendered `scenario` and the step's opening
/// message, both masked.
async fn opened(redactor: &Redactor, user: &SimUser, (scenario, opening): (String, String)) -> Talk {
    let (scenario, opening) = (redactor.masked_text(&scenario).await, redactor.masked_text(&opening).await);
    Talk { scenario, stop: user.stop.clone(), opening, lines: Vec::new() }
}

#[cfg(test)]
#[path = "hear_tests.rs"]
mod tests;
