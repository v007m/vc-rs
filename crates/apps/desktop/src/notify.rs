//! Run notices as native notifications (D1600). A person's run that ends while the window is
//! not focused is posted, and a scheduled run always is. The text is the outcome, the label and
//! the duration: the label is a selector, a scenario or a schedule ID, never a value. Every
//! notice is also counted, so the tray, quit and switch know how many runs are in flight.

use std::time::Duration;

use tauri::{AppHandle, Manager as _};
use tauri_plugin_notification::NotificationExt as _;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use vc_server::{RunKind, RunNotice, RunOutcome};

use crate::lifecycle::Input;
use crate::state::Place;
use crate::window::MAIN;

/// Where the notices of one server are counted.
pub struct Counter {
    /// The lifecycle's inputs.
    pub inputs: UnboundedSender<Input>,
    /// The server's bind number, so a stopped server's late notices are not counted.
    pub generation: u64,
}

impl Counter {
    /// The input that counts `notice`.
    pub const fn input(&self, notice: &RunNotice) -> Input {
        match notice {
            RunNotice::Started { .. } => Input::RunStarted(self.generation),
            RunNotice::Ended { .. } => Input::RunEnded(self.generation),
        }
    }

    /// The input that says this server serves `project`. The shell sends it before the
    /// notices are posted, so the lifecycle counts this server's first run (D1812).
    pub const fn bound(&self, project: Place) -> Input {
        Input::Bound { project, generation: self.generation }
    }
}

/// A notification's text.
#[derive(Debug, PartialEq, Eq)]
pub struct Message {
    /// What ended and how, such as "Run failed".
    pub title: String,
    /// The label and how long it took.
    pub body: String,
}

/// Counts the notices on `notices` and posts the ones a person should see, until the server
/// stops sending them.
pub fn post(app: AppHandle, mut notices: UnboundedReceiver<RunNotice>, counter: Counter) {
    tauri::async_runtime::spawn(async move {
        while let Some(notice) = notices.recv().await {
            drop(counter.inputs.send(counter.input(&notice)));
            let focused = app.get_webview_window(MAIN).and_then(|window| window.is_focused().ok()).unwrap_or(false);
            if let Some(message) = message(&notice, focused) {
                drop(app.notification().builder().title(message.title).body(message.body).show());
            }
        }
    });
}

/// Posts a notice of the shell's own, such as a link it dropped; `body` never holds a value.
pub fn note(app: &AppHandle, title: &str, body: &str) {
    drop(app.notification().builder().title(title).body(body).show());
}

/// What to post for `notice`, if anything, with the window `focused` or not.
pub fn message(notice: &RunNotice, focused: bool) -> Option<Message> {
    let RunNotice::Ended { kind, label, outcome, duration, .. } = notice else { return None };
    if focused && *kind != RunKind::Scheduled {
        return None;
    }
    let what = if label.is_empty() { "All tests" } else { label.as_str() };
    Some(Message {
        title: format!("{} {}", kind_word(*kind), outcome_words(*outcome)),
        body: format!("{what} · {}", took(*duration)),
    })
}

const fn kind_word(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Run => "Run",
        RunKind::Load => "Load test",
        RunKind::Scheduled => "Scheduled run",
    }
}

const fn outcome_words(outcome: RunOutcome) -> &'static str {
    match outcome {
        RunOutcome::Passed => "passed",
        RunOutcome::Failed => "failed",
        RunOutcome::NothingRan => "ran nothing",
        RunOutcome::Breached => "breached a threshold",
        RunOutcome::Cancelled => "was cancelled",
        RunOutcome::Error => "stopped with an error",
    }
}

/// `duration` as a person reads it: 850 ms, 4.2 s, 3 min 12 s.
fn took(duration: Duration) -> String {
    let millis = duration.as_millis();
    match millis {
        0..1_000 => format!("{millis} ms"),
        1_000..60_000 => format!("{}.{} s", millis / 1_000, millis % 1_000 / 100),
        _ => format!("{} min {} s", millis / 60_000, millis % 60_000 / 1_000),
    }
}

#[cfg(test)]
#[path = "notify_tests.rs"]
mod tests;
