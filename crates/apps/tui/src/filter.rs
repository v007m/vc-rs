//! The filter line (D1563, D1585): `/` then terms, every one of which a test must match. A word
//! matches the test's ID, ignoring case; `#tag` matches one of its tags, and `#owasp-*` any tag
//! that starts so, as `-t` reads it; `@failed` and the like match how it stands.

use vc_engine::TestStatus;

/// How a test stands, as `@` terms name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Planned, not begun.
    Waiting,
    /// Begun, not finished.
    Running,
    /// Finished so.
    Done(TestStatus),
}

/// What a filter looks at in a test.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    /// The test's full ID: `users.crud#createsUser`.
    pub id: &'a str,
    /// Its tags, the file's first.
    pub tags: &'a [String],
    /// How it stands.
    pub state: State,
}

/// The `@` words and the state each names.
const STATES: [(&str, State); 8] = [
    ("waiting", State::Waiting),
    ("running", State::Running),
    ("passed", State::Done(TestStatus::Passed)),
    ("failed", State::Done(TestStatus::Failed)),
    ("blocked", State::Done(TestStatus::Blocked)),
    ("flaky", State::Done(TestStatus::Flaky)),
    ("skipped", State::Done(TestStatus::Skipped)),
    ("allowed", State::Done(TestStatus::AllowedFailure)),
];

/// One term of the filter.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Term {
    /// Part of the ID, lowercased.
    Word(String),
    /// A tag, or with `prefix` the start of one.
    Tag { tag: String, prefix: bool },
    /// A state; `None` for an `@` word that names none, which matches nothing.
    State(Option<State>),
}

/// A parsed filter line; the empty one matches every test.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    text: String,
    terms: Vec<Term>,
}

impl Filter {
    /// The filter `text` gives, its terms split on whitespace.
    pub fn parse(text: &str) -> Self {
        Self { text: text.to_owned(), terms: text.split_whitespace().map(term).collect() }
    }

    /// The line as typed.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether it has no terms, so every test matches.
    pub const fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Whether `subject` matches every term.
    pub fn matches(&self, subject: &Subject<'_>) -> bool {
        self.terms.iter().all(|term| holds(term, subject))
    }
}

/// The term a word of the line is.
fn term(word: &str) -> Term {
    if let Some(tag) = word.strip_prefix('#') {
        let (tag, prefix) = tag.strip_suffix('*').map_or((tag, false), |start| (start, true));
        return Term::Tag { tag: tag.to_owned(), prefix };
    }
    if let Some(state) = word.strip_prefix('@') {
        let named = STATES.iter().find(|(name, _)| name.eq_ignore_ascii_case(state));
        return Term::State(named.map(|(_, state)| *state));
    }
    Term::Word(word.to_lowercase())
}

/// Whether `subject` matches `term`.
fn holds(term: &Term, subject: &Subject<'_>) -> bool {
    match term {
        Term::Word(word) => subject.id.to_lowercase().contains(word.as_str()),
        Term::Tag { tag, prefix: false } => subject.tags.iter().any(|has| has == tag),
        Term::Tag { tag, prefix: true } => subject.tags.iter().any(|has| has.starts_with(tag.as_str())),
        Term::State(state) => *state == Some(subject.state),
    }
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;
