//! The page's unsaved edits (D1823). Before the window leaves a page, for a view or because the
//! server stops, the shell asks the page through the webview's native eval, which the page's
//! CSP does not govern and the page cannot call back through: the web UI answers from
//! `window.__vcUnsaved`, which the screens with edits keep. A page that does not answer in time
//! counts as having none, so a hung page never holds a quit up.

use std::time::Duration;

/// Asks the page whether it holds unsaved edits; it answers `true` or `false`.
pub const ASK: &str = "(() => { try { return window.__vcUnsaved?.() === true; } catch { return false; } })()";

/// Tells the page its edits were discarded, so it does not ask again as it unloads.
pub const DISCARDED: &str = "window.__vcDiscard?.()";

/// How long the page has to answer.
pub const WAIT: Duration = Duration::from_secs(1);

/// Whether the window's page is the running server's, so its edits can still be saved: it was
/// shown for bind `shown`, the latest is `latest`, and the server is `serving` (D1832).
pub const fn live(shown: u64, latest: u64, serving: bool) -> bool {
    serving && shown == latest
}

/// Whether the page's `reply` (its answer as JSON) says it holds unsaved edits.
pub fn unsaved(reply: &str) -> bool {
    reply.trim() == "true"
}

#[cfg(test)]
mod tests {
    use super::{ASK, live, unsaved};

    #[test]
    fn only_the_running_server_s_shown_page_is_asked() {
        assert!(live(2, 2, true));
        assert!(!live(1, 2, true), "a server bound after it has not shown its page");
        assert!(!live(2, 2, false), "its server has stopped");
    }

    #[test]
    fn only_a_true_answer_is_unsaved_edits() {
        assert!(unsaved("true"));
        assert!(unsaved(" true\n"));
        for reply in ["false", "", "null", "\"true\"", "1", "undefined"] {
            assert!(!unsaved(reply), "{reply}");
        }
    }

    #[test]
    fn the_question_asks_the_page_s_own_check_and_never_throws() {
        assert!(ASK.contains("window.__vcUnsaved?.() === true"));
        assert!(ASK.contains("catch { return false; }"));
    }
}
