//! Tier-3 callbacks (D340, D1070): `callback:<id>` written where a `path#export` function goes,
//! naming a function the SDK that wrote the overlay keeps in its own runtime.

use std::fmt;
use std::time::Duration;

use crate::HookRef;

/// What starts a callback in place of a hook file's function.
pub const CALLBACK_PREFIX: &str = "callback:";
/// Why a callback fails V5115 in a run with no channel to the SDK that wrote it (D1071).
pub const CALLBACK_ELSEWHERE: &str = "it runs only in the test runner of the SDK that wrote it";
/// How long a callback waits for the SDK's answer, from when its request goes out, when no
/// `timeout:` is written or the one written is zero (D1073, D1137).
pub const CALLBACK_WAIT: Duration = Duration::from_secs(30);
/// The most characters a callback id has.
const MOST_ID: usize = 64;

impl HookRef {
    /// The callback `id` names, as the compiler keeps it: the whole `callback:<id>` as the file,
    /// and no export.
    #[must_use]
    pub fn callback(id: &str) -> Self {
        Self { file: format!("{CALLBACK_PREFIX}{id}"), export: String::new() }
    }

    /// The id of the callback this names; `None` for a hook file's function.
    #[must_use]
    pub fn callback_id(&self) -> Option<&str> {
        self.file.strip_prefix(CALLBACK_PREFIX).filter(|_| self.export.is_empty())
    }
}

/// `callback:cb1` for a callback, `hooks/users.ts#makeUser` for a hook file's function.
impl fmt::Display for HookRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.callback_id() {
            Some(_) => f.write_str(&self.file),
            None => write!(f, "{}#{}", self.file, self.export),
        }
    }
}

/// Whether `id` may name a callback: 1 to 64 letters, digits, `_`, `.` or `-`.
#[must_use]
pub fn is_callback_id(id: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    (1..=MOST_ID).contains(&id.len()) && id.chars().all(allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_callback_keeps_its_id_and_shows_as_written() {
        let callback = HookRef::callback("cb1");
        assert_eq!(callback.callback_id(), Some("cb1"));
        assert_eq!(callback.to_string(), "callback:cb1");
        let function = HookRef { file: "hooks/users.ts".to_owned(), export: "makeUser".to_owned() };
        assert_eq!(function.callback_id(), None);
        assert_eq!(function.to_string(), "hooks/users.ts#makeUser");
    }

    #[test]
    fn a_callback_id_is_short_and_plain() {
        assert!(is_callback_id("cb1"));
        assert!(is_callback_id("users.make-user_2"));
        assert!(!is_callback_id(""));
        assert!(!is_callback_id("cb 1"));
        assert!(!is_callback_id("../x"));
        assert!(!is_callback_id(&"c".repeat(65)));
    }
}
