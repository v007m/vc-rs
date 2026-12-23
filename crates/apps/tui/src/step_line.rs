//! A step of a test instance's last attempt, as the Test view's timeline shows it (D1566): the
//! action, the request it sent, the response's status and time, and how it ended.

use std::time::Duration;

use vc_engine::ActionId;

/// One step of the attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepLine {
    /// The action.
    pub action: ActionId,
    /// How people know it: its `id`, else what it runs (`call users#create`); cleaned.
    pub name: String,
    /// Its last request: `POST /users`.
    pub request: Option<String>,
    /// Its last response's status code.
    pub status: Option<u16>,
    /// Its last exchange's time.
    pub millis: Option<u128>,
    /// Whether it failed; `None` while it runs.
    pub failed: Option<bool>,
    /// Its last exchange, as an index into the instance's kept exchanges.
    pub exchange: Option<usize>,
}

impl StepLine {
    /// The step `action`, named `name`, as it starts.
    pub const fn started(action: ActionId, name: String) -> Self {
        Self { action, name, request: None, status: None, millis: None, failed: None, exchange: None }
    }
}

/// `312ms` below a second, `2.1s` from one, as a duration is read at a glance.
pub fn millis_text(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis < 1_000 {
        return format!("{millis}ms");
    }
    format!("{}.{}s", millis / 1_000, millis % 1_000 / 100)
}

#[cfg(test)]
#[path = "step_line_tests.rs"]
mod tests;
