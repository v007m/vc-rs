//! The guide's files (`vc guide`, D987): the project it writes, the backups of what it replaces,
//! and the progress it saves in `.vibranium/guide.json`.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf, StripPrefixError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::TuiError;
use crate::guide_lesson::{Lesson, base_files};

/// Where the progress is saved, under the guide's project.
const PROGRESS: &str = ".vibranium/guide.json";
/// Where replaced files are copied, each write in a folder named by its time.
const BACKUP: &str = ".vibranium/guide/backup";

/// Where the guide is: a lesson's ID and a step of it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Progress {
    lesson: String,
    step: usize,
}

impl Progress {
    /// Step `step` (from 0) of `lesson`.
    pub(crate) fn at(lesson: &Lesson, step: usize) -> Self {
        Self { lesson: lesson.id().to_owned(), step }
    }

    /// The lesson's ID.
    #[must_use]
    pub fn lesson(&self) -> &str {
        &self.lesson
    }

    /// The step, from 0.
    #[must_use]
    pub const fn step(&self) -> usize {
        self.step
    }

    /// The progress saved in `dir`, when it names a step of one of `lessons`.
    #[must_use]
    pub fn load(dir: &Path, lessons: &[Lesson]) -> Option<Self> {
        let text = fs::read_to_string(dir.join(PROGRESS)).ok()?;
        let saved: serde_json::Value = serde_json::from_str(&text).ok()?;
        let lesson = lessons.iter().find(|lesson| saved["lesson"].as_str() == Some(lesson.id()))?;
        let step = usize::try_from(saved["step"].as_u64()?.checked_sub(1)?).ok()?;
        (step < lesson.step_count()).then(|| Self::at(lesson, step))
    }

    /// Saves it in `dir`, the step counted from 1.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), TuiError> {
        let text = serde_json::json!({"lesson": self.lesson, "step": self.step + 1}).to_string();
        write(dir, &dir.join(PROGRESS), &format!("{text}\n")).map_err(|error| failed("save the progress", &error))
    }
}

/// Where `vc guide` starts.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Start {
    /// Where the saved progress says, else the first lesson.
    Resume,
    /// This lesson: where the progress says when it is in it, else its first step.
    Lesson(Lesson),
    /// This lesson's first step, every file of the project written afresh (`--restart`).
    Restart(Lesson),
}

/// Writes the guide's project into `dir` and saves where it starts.
///
/// It writes the files the project lacks or, on [`Start::Restart`], every one, and the first
/// step's files of a lesson begun afresh. Every file it replaces is copied first to
/// `.vibranium/guide/backup/<time>/`, which it returns.
///
/// # Errors
///
/// [`TuiError::Guide`] when a file cannot be read, backed up or written.
pub fn prepare(dir: &Path, lessons: &[Lesson], start: Start) -> Result<(Progress, Option<PathBuf>), TuiError> {
    let backup = dir.join(BACKUP).join(stamp());
    let restart = matches!(start, Start::Restart(_));
    let mut backed_up = write_files(dir, &base_files()?, restart.then_some(backup.as_path()))?;
    let saved = Progress::load(dir, lessons);
    let begun = match start {
        Start::Resume => saved.clone().or_else(|| lessons.first().map(|first| Progress::at(first, 0))),
        Start::Lesson(lesson) => {
            saved.clone().filter(|saved| saved.lesson == lesson.id()).or_else(|| Some(Progress::at(&lesson, 0)))
        }
        Start::Restart(lesson) => Some(Progress::at(&lesson, 0)),
    };
    let progress = begun.ok_or_else(|| TuiError::Guide { reason: "there are no lessons".to_owned() })?;
    if restart || saved.as_ref() != Some(&progress) {
        backed_up = write_files(dir, step_files(lessons, &progress), Some(&backup))?.or(backed_up);
    }
    progress.save(dir)?;
    Ok((progress, backed_up))
}

/// Writes the files `progress`'s step begins with, backing up those it replaces, and returns
/// the backup folder when it made one.
///
/// # Errors
///
/// [`TuiError::Guide`] when a file cannot be read, backed up or written.
pub fn begin_step(dir: &Path, lessons: &[Lesson], progress: &Progress) -> Result<Option<PathBuf>, TuiError> {
    replace_files(dir, step_files(lessons, progress))
}

/// Writes `files` into `dir`, each one it replaces copied first to
/// `.vibranium/guide/backup/<time>/`, which it returns when it made it.
///
/// # Errors
///
/// [`TuiError::Guide`] when a file cannot be read, backed up or written.
pub fn replace_files(dir: &Path, files: &[(String, String)]) -> Result<Option<PathBuf>, TuiError> {
    write_files(dir, files, Some(&dir.join(BACKUP).join(stamp())))
}

/// The files `progress`'s step begins with.
fn step_files<'a>(lessons: &'a [Lesson], progress: &Progress) -> &'a [(String, String)] {
    let lesson = lessons.iter().find(|lesson| lesson.id() == progress.lesson);
    lesson.and_then(|lesson| lesson.steps().get(progress.step)).map_or(&[][..], |step| step.files.as_slice())
}

/// What is at a path the guide writes.
enum Existing {
    Nothing,
    Same,
    Other,
}

/// Writes `files` into `dir`, each only when its text differs. A file that is there with
/// other text is kept, without a `backup` folder, or copied into it and replaced; returns the
/// folder when a file was copied into it.
///
/// # Errors
///
/// [`TuiError::Guide`] when a path is not one the guide writes, or a file cannot be read,
/// backed up or written.
pub fn write_files(dir: &Path, files: &[(String, String)], backup: Option<&Path>) -> Result<Option<PathBuf>, TuiError> {
    let mut backed_up = None;
    for (path, text) in files {
        let target = dir.join(checked_path(path).map_err(|reason| TuiError::Guide { reason })?);
        no_linked_folder(dir, &target).map_err(|error| failed(&format!("write {path}"), &error))?;
        let existing = existing(&target, text).map_err(|error| failed(&format!("read {path}"), &error))?;
        let copy_into = match (existing, backup) {
            (Existing::Same, _) | (Existing::Other, None) => continue,
            (Existing::Nothing, _) => None,
            (Existing::Other, Some(folder)) => Some(folder),
        };
        if let Some(folder) = copy_into {
            copy_to(link_root(dir, folder), &target, &folder.join(path))
                .map_err(|error| failed(&format!("back up {path}"), &error))?;
            backed_up = Some(folder.to_path_buf());
        }
        write(dir, &target, text).map_err(|error| failed(&format!("write {path}"), &error))?;
    }
    Ok(backed_up)
}

/// `path` as a path relative to the guide's project, when it is one: plain names only, never
/// absolute or climbing out with `..`.
///
/// # Errors
///
/// Why it is not one.
pub fn checked_path(path: &str) -> Result<&Path, String> {
    let relative = Path::new(path);
    let plain = relative.components().all(|part| matches!(part, Component::Normal(_)));
    if plain && !path.is_empty() { Ok(relative) } else { Err(format!("`{path}` is not a path inside the project")) }
}

/// What is at `target`, compared with `text`; a link is refused, so a write never follows one
/// out of the project.
fn existing(target: &Path, text: &str) -> io::Result<Existing> {
    match fs::symlink_metadata(target) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Existing::Nothing),
        Err(error) => Err(error),
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::other("it is a link")),
        Ok(_) => Ok(if fs::read(target)? == text.as_bytes() { Existing::Same } else { Existing::Other }),
    }
}

/// The folder a backup in `folder` is checked for links from: the project `dir` when the backup
/// is inside it, else `folder` itself, which the caller chose.
fn link_root<'a>(dir: &'a Path, folder: &'a Path) -> &'a Path {
    if folder.starts_with(dir) { dir } else { folder }
}

/// Copies `from` to `to`, making `to`'s folders.
fn copy_to(dir: &Path, from: &Path, to: &Path) -> io::Result<()> {
    no_linked_folder(dir, to)?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(from, to).map(|_| ())
}

/// Writes `text` to `target` in the project `dir`, making its folders.
fn write(dir: &Path, target: &Path, text: &str) -> io::Result<()> {
    no_linked_folder(dir, target)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, text)
}

/// Refuses `target` unless it is inside the project `dir` with no folder on the way a link, so
/// nothing is made, read or written outside the project through a linked folder.
fn no_linked_folder(dir: &Path, target: &Path) -> io::Result<()> {
    let outside = |_: StripPrefixError| io::Error::other(format!("{} is outside the project", target.display()));
    let inner = target.strip_prefix(dir).map_err(outside)?;
    let mut at = dir.to_path_buf();
    for part in inner.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(io::Error::other(format!("{} is a link", at.display())));
            }
            Ok(_) => {}
        }
    }
    Ok(())
}

/// Now, in milliseconds since the Unix epoch, naming a backup folder.
fn stamp() -> String {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis()).to_string()
}

fn failed(what: &str, error: &io::Error) -> TuiError {
    TuiError::Guide { reason: format!("could not {what}: {error}") }
}

#[cfg(test)]
#[path = "guide_files_tests.rs"]
mod tests;
