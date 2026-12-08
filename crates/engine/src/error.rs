use crate::CheckReport;

/// Why the engine could not do what it was asked.
///
/// Every variant but [`EngineError::Internal`] is something the user can fix; the CLI shows
/// it as `error: …` with [`EngineError::help`] and exits 2.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EngineError {
    /// No folder at or above the start folder holds a `vibranium.config.yaml`.
    #[error("no vibranium.config.yaml in {start} or any folder above it")]
    NoProject {
        /// Where the search started.
        start: String,
        /// Whether a `vibranium.config.yml`, which is not read, is in a folder searched (D956).
        yml: bool,
    },
    /// The project's files cannot be searched at all.
    #[error("{reason}")]
    Sources {
        /// What went wrong.
        reason: String,
    },
    /// A path given to the check selects no definition file.
    #[error("{path}: no definition file is at or under this path")]
    NoFilesMatch {
        /// The path, relative to the project root.
        path: String,
    },
    /// The schemas could not be written as JSON.
    #[error("cannot write the schemas: {reason}")]
    Schema {
        /// What went wrong.
        reason: String,
    },
    /// The definitions have errors, so nothing can be planned or run; the report holds them.
    #[error("the project has {}; nothing ran", .0.summary().errors_text())]
    Invalid(Box<CheckReport>),
    /// The selectors or flags select nothing that can run.
    #[error("{reason}")]
    Selection {
        /// What is wrong.
        reason: String,
        /// What to do instead, when the engine knows.
        help: Option<String>,
    },
    /// The flags select no test, or the project has none (D960).
    #[error("{reason}")]
    NothingSelected {
        /// What matched nothing: "no test has the tag `nope`", "the project has no tests".
        reason: String,
        /// What to do instead.
        help: Option<String>,
    },
    /// `--changed` or `--changed-since` found no test touched by the changes. Not a failure:
    /// nothing ran and nothing is reported (D972).
    #[error("no test is touched by the changes since {since}")]
    NothingChanged {
        /// What the changes are counted from, as written for the user: "`HEAD`", "`7d`".
        since: String,
    },
    /// A setting from `.env`, `VIB_*`, `--set` or a flag is not one the run knows, or its
    /// value does not fit.
    #[error("{origin}: {reason}")]
    Setting {
        /// The layer that set it: `.env`, `VIB_PROFILE`, `--set`, `--concurrency`.
        origin: String,
        /// What is wrong.
        reason: String,
        /// What to do instead, when the engine knows.
        help: Option<String>,
    },
    /// A reporter name is unknown, not built yet, or given to the wrong flag.
    #[error("{reason}")]
    Reporter {
        /// What is wrong.
        reason: String,
        /// What to do instead.
        help: Option<String>,
    },
    /// The run history cannot be read or written, or holds no such run.
    #[error("history: {reason}")]
    History {
        /// What is wrong.
        reason: String,
        /// What to do instead, when the engine knows.
        help: Option<String>,
    },
    /// The cross-run cache has no key or cannot be opened or read.
    #[error("cache: {reason}")]
    Cache {
        /// What is wrong.
        reason: String,
        /// What to do instead, when the engine knows.
        help: Option<String>,
    },
    /// An authoring change was refused, so nothing was written: it would add an error, or it
    /// breaks a naming convention, or what it names does not exist.
    #[error("{reason}")]
    Edit {
        /// What is wrong.
        reason: String,
        /// What to do instead, when the engine knows.
        help: Option<String>,
    },
    /// An editor's save was refused, so nothing was written: the file changed, appeared or was
    /// removed since the editor opened it.
    #[error("{reason}")]
    Stale {
        /// The file and what happened to it.
        reason: String,
    },
    /// The agent policy refused an agent's call, or no one approved it in time (D195).
    #[error("refused: {reason}")]
    Refused {
        /// The rule, the denial or the wait that ran out.
        reason: String,
        /// What a person can change to let it through.
        help: Option<String>,
    },
    /// Version control could not give the git pane what it asked for, or refused a commit, push
    /// or pull (D546–D550). The reason never holds a URL's credentials.
    #[error("{reason}")]
    Vcs {
        /// What git said, or why it could not be asked.
        reason: String,
        /// What to do instead, when the engine knows.
        help: Option<String>,
    },
    /// `vc version --check` could not learn the latest release: GitHub could not be reached, or
    /// its answer names no version (D1021).
    #[error("cannot check for a newer release: {reason}")]
    Release {
        /// What went wrong.
        reason: String,
    },
    /// The feature is designed but not built yet.
    #[error("{feature} is not built yet")]
    NotBuilt {
        /// The command or method, such as `vc load`.
        feature: String,
    },
    /// Something inside the engine failed; this is a bug to report, not a user error.
    #[error("{reason}")]
    Internal {
        /// What went wrong.
        reason: String,
    },
}

impl EngineError {
    /// The `help:` line to show under the error, when there is one.
    #[must_use]
    pub fn help(&self) -> Option<String> {
        match self {
            Self::NoProject { yml: true, .. } => {
                Some(format!("{}; rename it to `vibranium.config.yaml`", vc_model::YML_NOT_READ))
            }
            Self::NoProject { .. } => {
                Some("run it inside a project, pass `--project <dir>`, or create one with `vc init`".to_owned())
            }
            Self::NoFilesMatch { path } if vc_model::yml_renamed(path).is_some() => {
                let right = vc_model::yml_renamed(path).unwrap_or_default();
                Some(format!("{}; rename it to `{right}`", vc_model::YML_NOT_READ))
            }
            Self::Selection { help, .. }
            | Self::NothingSelected { help, .. }
            | Self::Setting { help, .. }
            | Self::Reporter { help, .. }
            | Self::History { help, .. }
            | Self::Cache { help, .. }
            | Self::Edit { help, .. }
            | Self::Refused { help, .. }
            | Self::Vcs { help, .. } => help.clone(),
            Self::Release { .. } => {
                Some("check the network or the proxy, or see https://github.com/v007m/vc-rs/releases".to_owned())
            }
            Self::Stale { .. } => {
                Some("open the file again to see it as it is now, then make the change there".to_owned())
            }
            _ => None,
        }
    }

    /// The `nothingSelected` line a JSON run prints on stdout when it selects no test: one JSON
    /// object with the reason; `None` for any other error (D977).
    #[must_use]
    pub fn selection_event(&self) -> Option<String> {
        let (Self::NothingSelected { .. } | Self::NothingChanged { .. }) = self else { return None };
        Some(serde_json::json!({"event": "nothingSelected", "reason": self.to_string()}).to_string())
    }

    /// Whether this is a bug in the engine rather than something the user can fix.
    #[must_use]
    pub const fn is_internal(&self) -> bool {
        matches!(self, Self::Internal { .. })
    }
}
