use super::answers;
use crate::guide_lesson::{find, lessons};

#[test]
fn the_first_answer_begins_with_the_base_project_and_each_reads_its_steps_checks() {
    let lessons = lessons().unwrap();
    let chaining = find(&lessons, "chaining").unwrap();
    let walked = answers(&chaining).unwrap();
    assert_eq!(walked.len(), chaining.step_count());
    let first = walked.first().unwrap();
    assert_eq!(first.files.first().map(|(path, _)| path.as_str()), Some("vibranium.config.yaml"));
    assert!(walked.iter().skip(1).all(|answer| answer.files.iter().all(|(path, _)| path != "vibranium.config.yaml")));
    let codes: Vec<Option<&str>> = walked.iter().map(|answer| answer.diagnostic.as_deref()).collect();
    assert_eq!(codes.iter().filter(|code| code.is_some()).count(), 1, "chaining breaks the file once: {codes:?}");
}

#[test]
fn a_ran_check_is_split_into_words_and_run_checks_name_their_tests() {
    let lessons = lessons().unwrap();
    let walked = answers(&find(&lessons, "break-fix").unwrap()).unwrap();
    let fix = walked.get(1).unwrap();
    assert_eq!(fix.commands, [["check", "--fix", "--yes"]]);
    assert_eq!(walked.get(2).unwrap().fails, ["users.crud#getsAda"]);
    let last = walked.last().unwrap();
    assert_eq!(last.passes, ["users.crud#getsAda"]);
    assert_eq!(last.commands, [["run", "--failed"]]);
}
