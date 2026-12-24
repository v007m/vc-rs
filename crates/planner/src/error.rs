//! Why a plan could not be made.

use vc_diagnostics::Diagnostic;

/// Why [`plan`](crate::plan) refused a selection or a program.
///
/// Selector problems carry the user's own text and no span: they come from the command line,
/// not from a definition file. The CLI shows them as `error: …` with [`PlanError::help`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlanError {
    /// Problems found in the definitions themselves, with their codes and spans.
    #[error("the definitions have {} problem(s)", .0.len())]
    Diagnostics(Vec<Diagnostic>),
    /// A positional selector matched nothing and names no file: "unknown test or test file
    /// `users.nope`", or for a glob "no test or test file matches `users.*`".
    #[error("{}", unmatched(.items, .selector))]
    UnknownSelector {
        /// The selector as given.
        selector: String,
        /// What it was asked to match: `test or test file`, `api or api file`, `definition file`.
        items: &'static str,
        /// Test and file IDs close to it, closest first.
        suggestions: Vec<String>,
    },
    /// The flags select no test, or the project has none; nothing would run (D960).
    #[error("{reason}")]
    NothingSelected {
        /// What matched nothing: "no test has the tag `nope`", "the project has no tests".
        reason: String,
        /// The tag closest to a lone `--tag` no test has: `sample` for `Sample` (D1632).
        suggestion: Option<String>,
    },
    /// `--changed` or `--changed-since` found no test touched by the changes; the engine adds the
    /// ref (D972). Not a failure: nothing ran, and nothing is reported.
    #[error("no test is touched by the changes")]
    NothingChanged,
    /// A positional selector picks only tests with `reuseOnly: true`, which run only when a
    /// `test:` action reuses them.
    #[error("`{selector}` picks only tests with `reuseOnly: true`, which run only when a `test:` action reuses them")]
    ReuseOnly {
        /// The selector as given.
        selector: String,
        /// The first test it picks, by its full ID.
        test: String,
    },
    /// A `:n` selector asked for an instance the test does not have.
    #[error("`{selector}` asks for an instance the test does not have; it has {count}")]
    NoSuchInstance {
        /// The selector as given.
        selector: String,
        /// How many instances the test has.
        count: u32,
    },
    /// `--var` asked for matrix values no cell of a test has (D1316).
    #[error("no cell of `{test}` has {asked}")]
    NoSuchCell {
        /// The test's full ID.
        test: String,
        /// The values asked for, `model=claude · temperature=0`.
        asked: String,
        /// Every cell's name.
        cells: Vec<String>,
    },
    /// A `--tag` expression could not be read.
    #[error("cannot read the tag expression `{expr}`: {reason}")]
    BadTagExpr {
        /// The expression as given.
        expr: String,
        /// What is wrong with it.
        reason: String,
    },
    /// A glob selector could not be compiled.
    #[error("cannot read the glob `{pattern}`: {reason}")]
    BadGlob {
        /// The glob as given.
        pattern: String,
        /// What is wrong with it.
        reason: String,
    },
    /// A selected test reads its examples from a file or a template the engine did not preload.
    #[error("the example rows of `{test}` were not loaded")]
    RowsNotLoaded {
        /// The test's full ID.
        test: String,
    },
    /// A profile was named that the project does not define.
    #[error("unknown profile `{name}`")]
    UnknownProfile {
        /// The name as given.
        name: String,
        /// The project's profiles, comma-separated.
        known: String,
    },
    /// The project has profiles, none is `default: true`, and none was named.
    #[error("no profile is active")]
    NoProfile {
        /// The project's profiles, comma-separated.
        known: String,
    },
}

/// The message for a selector that matched nothing: a glob matches, a name is unknown.
fn unmatched(items: &str, selector: &str) -> String {
    if selector.contains(['*', '?', '[']) {
        format!("no {items} matches `{selector}`")
    } else {
        format!("unknown {items} `{selector}`")
    }
}

impl PlanError {
    /// The `help:` line to show under the error, when there is one.
    #[must_use]
    pub fn help(&self) -> Option<String> {
        match self {
            Self::UnknownSelector { selector, .. } if vc_model::yml_renamed(selector).is_some() => {
                let right = vc_model::yml_renamed(selector).unwrap_or_default();
                Some(format!("{}; rename it to `{right}`", vc_model::YML_NOT_READ))
            }
            Self::UnknownSelector { suggestions, .. } => suggestions.first().map(|best| {
                if best.contains('*') { format!("did you mean `'{best}'`?") } else { format!("did you mean `{best}`?") }
            }),
            Self::NothingSelected { suggestion: Some(tag), .. } => Some(format!("did you mean the tag `{tag}`?")),
            Self::NothingSelected { .. } => Some("`vc list tests` lists the tests and their tags".into()),
            Self::ReuseOnly { test, .. } => {
                Some(format!("run a test that has a `test: {test}` action, or remove `reuseOnly: true`"))
            }
            Self::NoSuchInstance { count, .. } => Some(format!("pick an instance from 1 to {count}")),
            Self::NoSuchCell { cells, .. } => Some(format!("the cells are {}", cells.join(", "))),
            Self::BadTagExpr { .. } => {
                Some("`,` means or, `&` means and, `!` excludes: `smoke,checkout & !slow`".into())
            }
            Self::UnknownProfile { known, .. } => Some(format!("the profiles are {known}")),
            Self::NoProfile { known } => Some(format!("pass `--profile <id>`; the profiles are {known}")),
            Self::NothingChanged | Self::Diagnostics(_) | Self::BadGlob { .. } | Self::RowsNotLoaded { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PlanError;

    #[test]
    fn help_suggests_the_closest_id() {
        let unknown = PlanError::UnknownSelector {
            selector: "users.crd".into(),
            items: "test",
            suggestions: vec!["users.crud".into()],
        };
        assert_eq!(unknown.help().as_deref(), Some("did you mean `users.crud`?"));
        let none = PlanError::UnknownSelector { selector: "zzz".into(), items: "test", suggestions: Vec::new() };
        assert_eq!(none.help(), None);
        let folder = PlanError::UnknownSelector {
            selector: "sample".into(),
            items: "test",
            suggestions: vec!["sample.*".into()],
        };
        assert_eq!(folder.help().as_deref(), Some("did you mean `'sample.*'`?"));
        let yml = PlanError::UnknownSelector {
            selector: "services/sample/j.test.yml".into(),
            items: "test or test file",
            suggestions: Vec::new(),
        };
        assert_eq!(
            yml.help().as_deref(),
            Some(
                "definition files end in `.yaml` or `.json`; a `.yml` file is not read; rename it to `services/sample/j.test.yaml`"
            )
        );
        let row = PlanError::NoSuchInstance { selector: "a.b#c:4".into(), count: 3 };
        assert_eq!(row.help().as_deref(), Some("pick an instance from 1 to 3"));
        assert!(PlanError::BadTagExpr { expr: "!".into(), reason: "empty".into() }.help().is_some());
        assert_eq!(PlanError::RowsNotLoaded { test: "a.b#c".into() }.help(), None);
        let reuse = PlanError::ReuseOnly { selector: "a.b".into(), test: "a.b#c".into() };
        assert_eq!(
            reuse.help().as_deref(),
            Some("run a test that has a `test: a.b#c` action, or remove `reuseOnly: true`")
        );
    }
}
