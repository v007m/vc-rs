use std::fs;
use std::path::{Path, PathBuf};

use super::{Progress, Start, begin_step, checked_path, prepare, write_files};
use crate::guide_lesson::{Lesson, lessons};

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn read(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap()
}

fn files(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(path, text)| ((*path).to_owned(), (*text).to_owned())).collect()
}

#[test]
fn missing_files_are_written_and_others_kept_without_a_backup_folder() {
    let (_dir, root) = project();
    assert_eq!(write_files(&root, &files(&[("a/b.yaml", "one\n")]), None).unwrap(), None);
    assert_eq!(read(&root, "a/b.yaml"), "one\n");
    assert_eq!(write_files(&root, &files(&[("a/b.yaml", "two\n")]), None).unwrap(), None);
    assert_eq!(read(&root, "a/b.yaml"), "one\n", "a file already there is kept");
}

#[test]
fn a_replaced_file_is_copied_to_the_backup_folder_first() {
    let (_dir, root) = project();
    let backup = root.join(".vibranium/guide/backup/1");
    write_files(&root, &files(&[("a.yaml", "mine\n")]), None).unwrap();
    assert_eq!(write_files(&root, &files(&[("a.yaml", "mine\n")]), Some(&backup)).unwrap(), None, "same text");
    assert_eq!(write_files(&root, &files(&[("a.yaml", "guide\n")]), Some(&backup)).unwrap(), Some(backup.clone()));
    assert_eq!((read(&root, "a.yaml"), read(&backup, "a.yaml")), ("guide\n".to_owned(), "mine\n".to_owned()));
    assert_eq!(write_files(&root, &files(&[("new.yaml", "x")]), Some(&backup)).unwrap(), None, "nothing replaced");
}

#[cfg(unix)]
#[test]
fn a_link_is_never_written_through() {
    let (_dir, root) = project();
    let (_outside, elsewhere) = project();
    std::os::unix::fs::symlink(elsewhere.join("x.yaml"), root.join("a.yaml")).unwrap();
    let error = write_files(&root, &files(&[("a.yaml", "x")]), None).unwrap_err().to_string();
    assert!(error.contains("it is a link"), "{error}");
    assert!(!elsewhere.join("x.yaml").exists());
}

#[cfg(unix)]
#[test]
fn a_linked_folder_is_never_written_through() {
    let (_dir, root) = project();
    let (_outside, elsewhere) = project();
    std::os::unix::fs::symlink(&elsewhere, root.join("services")).unwrap();
    let error = write_files(&root, &files(&[("services/users/x.yaml", "x")]), None).unwrap_err().to_string();
    assert!(error.contains("is a link"), "{error}");
    assert!(!elsewhere.join("users").exists(), "no folder is made through the link");
    fs::write(elsewhere.join("y.yaml"), "old").unwrap();
    let backup = root.join("kept");
    assert!(write_files(&root, &files(&[("services/y.yaml", "new")]), Some(&backup)).is_err());
    assert_eq!(fs::read_to_string(elsewhere.join("y.yaml")).unwrap(), "old");
    assert!(!backup.exists(), "a file behind a linked folder is never read into a backup");
    std::os::unix::fs::symlink(&elsewhere, root.join(".vibranium")).unwrap();
    let lessons = lessons().unwrap();
    let progress = Progress::at(lessons.first().unwrap(), 0);
    assert!(progress.save(&root).is_err(), "the progress is not saved through a linked folder");
    assert!(!elsewhere.join("guide.json").exists());
}

#[test]
fn only_plain_relative_paths_are_written() {
    assert!(checked_path("services/users/crud.test.yaml").is_ok());
    for path in ["", "/etc/passwd", "../x.yaml", "a/../../x", "./a.yaml"] {
        assert!(checked_path(path).is_err(), "{path}");
    }
}

#[test]
fn progress_is_saved_as_json_counting_steps_from_one() {
    let (_dir, root) = project();
    let lessons = lessons().unwrap();
    let second = lessons.get(1).unwrap();
    Progress::at(second, 2).save(&root).unwrap();
    assert_eq!(read(&root, ".vibranium/guide.json"), "{\"lesson\":\"matchers\",\"step\":3}\n");
    assert_eq!(Progress::load(&root, &lessons), Some(Progress::at(second, 2)));
}

#[test]
fn progress_naming_no_step_of_a_lesson_is_ignored() {
    let (_dir, root) = project();
    let lessons = lessons().unwrap();
    for saved in [
        "{\"lesson\":\"gone\",\"step\":1}",
        "{\"lesson\":\"matchers\",\"step\":0}",
        "{\"lesson\":\"matchers\",\"step\":99}",
        "not json",
    ] {
        fs::create_dir_all(root.join(".vibranium")).unwrap();
        fs::write(root.join(".vibranium/guide.json"), saved).unwrap();
        assert_eq!(Progress::load(&root, &lessons), None, "{saved}");
    }
}

#[test]
fn a_first_start_writes_the_project_and_resumes_where_it_was_left() {
    let (_dir, root) = project();
    let lessons = lessons().unwrap();
    let (progress, backup) = prepare(&root, &lessons, Start::Resume).unwrap();
    assert_eq!((progress.lesson(), progress.step(), backup), ("first-test", 0, None));
    assert!(read(&root, "vibranium.config.yaml").contains("usersUrl: http://localhost:7421"));
    assert!(root.join("services/users/users.api.yaml").is_file());
    Progress::at(lessons.get(1).unwrap(), 1).save(&root).unwrap();
    fs::write(root.join("vibranium.config.yaml"), "mine\n").unwrap();
    let (progress, backup) = prepare(&root, &lessons, Start::Resume).unwrap();
    assert_eq!((progress.lesson(), progress.step(), backup), ("matchers", 1, None));
    assert_eq!(read(&root, "vibranium.config.yaml"), "mine\n", "resuming keeps what the user changed");
}

#[test]
fn naming_another_lesson_begins_it_and_backs_up_what_its_first_step_replaces() {
    let (_dir, root) = project();
    let lessons = lessons().unwrap();
    let chaining = lessons.get(2).unwrap();
    prepare(&root, &lessons, Start::Resume).unwrap();
    fs::create_dir_all(root.join("services/users")).unwrap();
    fs::write(root.join("services/users/crud.test.yaml"), "tests: []\n").unwrap();
    let (progress, backup) = prepare(&root, &lessons, Start::Lesson(chaining.clone())).unwrap();
    assert_eq!((progress.lesson(), progress.step()), ("chaining", 0));
    let backup = backup.unwrap();
    assert!(backup.starts_with(root.join(".vibranium/guide/backup")), "{}", backup.display());
    assert_eq!(read(&backup, "services/users/crud.test.yaml"), "tests: []\n");
    assert!(read(&root, "services/users/crud.test.yaml").contains("updatesUserEmail"));
    Progress::at(chaining, 2).save(&root).unwrap();
    let (progress, _) = prepare(&root, &lessons, Start::Lesson(chaining.clone())).unwrap();
    assert_eq!(progress.step(), 2, "naming the lesson it is in resumes it");
}

#[test]
fn a_restart_replaces_every_file_after_backing_it_up() {
    let (_dir, root) = project();
    let lessons = lessons().unwrap();
    let first = lessons.first().unwrap();
    prepare(&root, &lessons, Start::Resume).unwrap();
    fs::write(root.join("vibranium.config.yaml"), "mine\n").unwrap();
    Progress::at(first, 3).save(&root).unwrap();
    let (progress, backup) = prepare(&root, &lessons, Start::Restart(first.clone())).unwrap();
    assert_eq!(progress.step(), 0);
    assert_eq!(read(&backup.unwrap(), "vibranium.config.yaml"), "mine\n");
    assert!(read(&root, "vibranium.config.yaml").contains("project: guide"));
}

#[test]
fn beginning_a_step_writes_its_files() {
    let (_dir, root) = project();
    let lessons = lessons().unwrap();
    let first: &Lesson = lessons.first().unwrap();
    assert_eq!(begin_step(&root, &lessons, &Progress::at(first, 0)).unwrap(), None, "step 1 writes nothing");
    begin_step(&root, &lessons, &Progress::at(first, 1)).unwrap();
    assert!(read(&root, "services/users/crud.test.yaml").contains("listsSeedUsers"));
}
