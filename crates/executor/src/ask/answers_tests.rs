use serde_json::json;
use vc_template::{Answers, Ask};

use super::AskMemo;

fn ask(input: &str) -> Ask {
    Ask::new("paraphrase", &[json!("rewriters#mini"), json!(1)], json!(input))
}

#[test]
fn a_collecting_memo_gives_back_the_input_and_notes_each_new_question_once() {
    let collecting = AskMemo::default().collecting();
    assert_eq!(collecting.answer(&ask("a")), Some(json!("a")));
    assert_eq!(collecting.answer(&ask("a")), Some(json!("a")));
    assert_eq!(collecting.answer(&ask("b")), Some(json!("b")));
    assert_eq!(collecting.take_asked(), vec![ask("a"), ask("b")]);
    assert!(collecting.take_asked().is_empty(), "taken");
}

#[test]
fn a_given_answer_is_read_in_both_modes_and_an_answering_memo_has_none_for_a_new_question() {
    let mut memo = AskMemo::default();
    memo.give(ask("a"), json!("A"));
    let collecting = memo.collecting();
    assert_eq!(collecting.answer(&ask("a")), Some(json!("A")));
    assert!(collecting.take_asked().is_empty(), "an answered question is not noted");
    let answering = memo.answering();
    assert_eq!((answering.answer(&ask("a")), answering.answer(&ask("b"))), (Some(json!("A")), None));
    assert!(answering.take_asked().is_empty(), "an answering memo notes nothing");
}

#[test]
fn a_copied_memo_keeps_the_answers_and_mode_but_not_what_was_noted() {
    let mut memo = AskMemo::default();
    memo.give(ask("a"), json!("A"));
    let collecting = memo.collecting();
    assert_eq!(collecting.answer(&ask("b")), Some(json!("b")));
    let copied = collecting.copied();
    assert!(copied.take_asked().is_empty(), "nothing noted is copied");
    assert_eq!((copied.answer(&ask("a")), copied.answer(&ask("c"))), (Some(json!("A")), Some(json!("c"))));
    assert_eq!(copied.take_asked(), vec![ask("c")], "a copy of a collecting memo collects");
    let answering = memo.copied();
    assert_eq!((answering.answer(&ask("a")), answering.answer(&ask("c"))), (Some(json!("A")), None));
}
