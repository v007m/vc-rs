//! The text of the shell's native dialogs: the lifecycle's questions (D1594, D1602, D1603) and
//! what Check for Updates… found (D1604). Pure, so every wording is tested.

use std::path::Path;

use rfd::MessageDialogResult;

use crate::lifecycle::Question;

/// Where a release's page is, by tag.
const RELEASES: &str = "https://github.com/v007m/vc-rs/releases/tag/v";

/// A dialog's text and its buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// The bold first line.
    pub title: String,
    /// The text under it.
    pub description: String,
    /// The button that goes ahead.
    pub yes: &'static str,
    /// The button that does not, if the dialog has one.
    pub no: Option<&'static str>,
}

/// The dialog for `question`.
pub fn question(question: &Question) -> Prompt {
    match question {
        Question::StopRuns(runs) => Prompt {
            title: format!("Stop {}?", plural(*runs, "run")),
            description: "They are interrupted, and their cleanups run before the server stops.".to_owned(),
            yes: "Stop and Continue",
            no: Some("Cancel"),
        },
        Question::OpenUnknown(project) => Prompt {
            title: "Open a project from a link?".to_owned(),
            description: format!(
                "A link asks to open {}, which this app has not opened before. Open it only if you trust the \
                 link. Its schedules do not run until you open it from the app yourself.",
                shown(project)
            ),
            yes: "Open",
            no: Some("Cancel"),
        },
    }
}

/// What Check for Updates… says: `newer` is the newer release, `None` when this is the latest,
/// and `Err` holds why GitHub could not tell.
pub fn updates(newer: &Result<Option<String>, String>, current: &str) -> Prompt {
    match newer {
        Ok(Some(version)) => Prompt {
            title: format!("Vibranium {version} is available"),
            description: format!("You have {current}. The release page has the downloads and what changed."),
            yes: "Open the Release Page",
            no: Some("Later"),
        },
        Ok(None) => Prompt {
            title: "Vibranium is up to date".to_owned(),
            description: format!("{current} is the latest release."),
            yes: "OK",
            no: None,
        },
        Err(reason) => Prompt {
            title: "Cannot check for updates".to_owned(),
            description: format!("{reason}. Try again later, or see the releases on GitHub."),
            yes: "OK",
            no: None,
        },
    }
}

/// Whether `answer` is the yes button `yes`: its own label, or the platform's OK or Yes where a
/// custom label is not supported.
pub fn accepted(answer: &MessageDialogResult, yes: &str) -> bool {
    match answer {
        MessageDialogResult::Ok | MessageDialogResult::Yes => true,
        MessageDialogResult::Custom(label) => label == yes,
        MessageDialogResult::No | MessageDialogResult::Cancel => false,
    }
}

/// Asked before the window leaves a page that holds unsaved edits (D1823).
pub fn discard() -> Prompt {
    Prompt {
        title: "Discard unsaved changes?".to_owned(),
        description: "The editor has changes that are not saved. Leaving the page now loses them.".to_owned(),
        yes: "Discard",
        no: Some("Keep Editing"),
    }
}

/// Why the app cannot start, `reason`, before it exits: the project and the Scratch Pad could
/// not be opened, or the window could not (D1822).
pub fn cannot_start(reason: &str) -> Prompt {
    Prompt {
        title: "Vibranium cannot start".to_owned(),
        description: format!("{reason}. Quit, fix what it names, and open the app again."),
        yes: "Quit",
        no: None,
    }
}

/// The page of the release `version`.
pub fn release_page(version: &str) -> String {
    format!("{RELEASES}{version}")
}

/// A folder as a dialog shows it: its full path, so a look-alike name cannot hide where it is.
fn shown(project: &Path) -> String {
    format!("\u{201c}{}\u{201d}", project.display())
}

/// `count` and `noun`, with an `s` past one.
fn plural(count: usize, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rfd::MessageDialogResult;

    use super::{Prompt, accepted, question, release_page, updates};
    use crate::lifecycle::Question;

    #[test]
    fn stopping_runs_says_how_many_and_that_cleanups_run() {
        let one = question(&Question::StopRuns(1));
        assert_eq!(one.title, "Stop 1 run?");
        assert_eq!(question(&Question::StopRuns(3)).title, "Stop 3 runs?");
        assert!(one.description.contains("cleanups run"));
        assert_eq!((one.yes, one.no), ("Stop and Continue", Some("Cancel")));
    }

    #[test]
    fn a_link_for_a_new_project_shows_its_whole_path() {
        let prompt = question(&Question::OpenUnknown(PathBuf::from("/work/shop")));
        assert_eq!(prompt.title, "Open a project from a link?");
        let said = "A link asks to open \u{201c}/work/shop\u{201d}, which this app has not opened before. Open it only if \
                    you trust the link. Its schedules do not run until you open it from the app yourself.";
        assert_eq!(prompt.description, said);
        assert_eq!((prompt.yes, prompt.no), ("Open", Some("Cancel")));
    }

    #[test]
    fn check_for_updates_says_what_github_answered() {
        let newer = updates(&Ok(Some("0.4.0".to_owned())), "0.3.0");
        assert_eq!(newer.title, "Vibranium 0.4.0 is available");
        assert_eq!(newer.description, "You have 0.3.0. The release page has the downloads and what changed.");
        assert_eq!((newer.yes, newer.no), ("Open the Release Page", Some("Later")));
        let latest = Prompt {
            title: "Vibranium is up to date".to_owned(),
            description: "0.3.0 is the latest release.".to_owned(),
            yes: "OK",
            no: None,
        };
        assert_eq!(updates(&Ok(None), "0.3.0"), latest);
        let failed = updates(&Err("GitHub answered 503".to_owned()), "0.3.0");
        assert_eq!(failed.title, "Cannot check for updates");
        assert!(failed.description.starts_with("GitHub answered 503. "));
    }

    #[test]
    fn only_the_yes_button_goes_ahead() {
        assert!(accepted(&MessageDialogResult::Custom("Open".to_owned()), "Open"));
        assert!(!accepted(&MessageDialogResult::Custom("Cancel".to_owned()), "Open"));
        assert!(accepted(&MessageDialogResult::Ok, "Open"));
        assert!(accepted(&MessageDialogResult::Yes, "Open"));
        assert!(!accepted(&MessageDialogResult::Cancel, "Open"));
        assert!(!accepted(&MessageDialogResult::No, "Open"));
    }

    #[test]
    fn the_release_page_is_the_tags_page_on_github() {
        assert_eq!(release_page("0.4.0"), "https://github.com/v007m/vc-rs/releases/tag/v0.4.0");
    }

    #[test]
    fn leaving_unsaved_edits_asks_with_keep_editing_as_the_way_back() {
        let prompt = super::discard();
        assert_eq!(prompt.title, "Discard unsaved changes?");
        assert_eq!(prompt.description, "The editor has changes that are not saved. Leaving the page now loses them.");
        assert_eq!((prompt.yes, prompt.no), ("Discard", Some("Keep Editing")));
    }

    #[test]
    fn an_app_that_cannot_start_says_why_and_only_quits() {
        let prompt = super::cannot_start("cannot open the project: the Scratch Pad folder is read-only");
        assert_eq!(prompt.title, "Vibranium cannot start");
        let said = "cannot open the project: the Scratch Pad folder is read-only. Quit, fix what it names, and open the app again.";
        assert_eq!(prompt.description, said);
        assert_eq!((prompt.yes, prompt.no), ("Quit", None));
    }
}
