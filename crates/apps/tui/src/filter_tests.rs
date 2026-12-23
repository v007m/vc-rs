use vc_engine::TestStatus;

use super::{Filter, State, Subject};

fn subject<'a>(id: &'a str, tags: &'a [String], state: State) -> Subject<'a> {
    Subject { id, tags, state }
}

#[test]
fn a_word_matches_part_of_the_id_ignoring_case_and_terms_are_anded() {
    let tags = Vec::new();
    let created = subject("users.crud#createsUser", &tags, State::Done(TestStatus::Failed));
    assert!(Filter::parse("CREATES").matches(&created));
    assert!(Filter::parse("crud creates").matches(&created));
    assert!(!Filter::parse("crud lists").matches(&created));
    assert!(Filter::parse("  ").matches(&created) && Filter::parse("").is_empty());
}

#[test]
fn a_tag_term_matches_a_tag_whole_or_by_its_start_with_a_star() {
    let tags = vec!["smoke".to_owned(), "owasp-llm01".to_owned()];
    let tagged = subject("ai.chat#refuses", &tags, State::Waiting);
    assert!(Filter::parse("#smoke").matches(&tagged));
    assert!(!Filter::parse("#owasp").matches(&tagged), "a tag matches whole");
    assert!(Filter::parse("#owasp-*").matches(&tagged));
    assert!(!Filter::parse("#slow").matches(&tagged));
}

#[test]
fn a_state_term_matches_how_the_test_stands_and_an_unknown_one_matches_nothing() {
    let tags = Vec::new();
    let running = subject("a#b", &tags, State::Running);
    let flaky = subject("a#c", &tags, State::Done(TestStatus::Flaky));
    assert!(Filter::parse("@running").matches(&running) && !Filter::parse("@running").matches(&flaky));
    assert!(Filter::parse("@Flaky").matches(&flaky));
    assert!(!Filter::parse("@broken").matches(&flaky));
    assert_eq!(Filter::parse("@failed crud").text(), "@failed crud");
}
