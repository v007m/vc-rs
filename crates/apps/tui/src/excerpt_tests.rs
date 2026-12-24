use super::{SpanAt, excerpt};

const FILE: &str = "tests:\n  - id: createsUser\n    expect:\n      status: 201\n";

fn shown(at: (u32, u32), end: (u32, u32)) -> Vec<String> {
    excerpt(FILE, &SpanAt { path: "a.test.yaml".to_owned(), start: at, end }).iter().map(ToString::to_string).collect()
}

#[test]
fn the_excerpt_is_the_line_before_and_the_spans_line_with_the_span_marked_under_it() {
    assert_eq!(shown((4, 7), (4, 18)), ["  3 │     expect:", "  4 │       status: 201", "    │       ^^^^^^^^^^^"]);
}

#[test]
fn a_span_running_on_is_marked_to_the_end_of_its_first_line_and_line_one_has_none_before() {
    assert_eq!(shown((3, 5), (4, 18)), ["  2 │   - id: createsUser", "  3 │     expect:", "    │     ^^^^^^^"]);
    assert_eq!(shown((1, 1), (1, 7)), ["  1 │ tests:", "    │ ^^^^^^"]);
}

#[test]
fn a_line_the_file_does_not_have_shows_nothing() {
    assert_eq!(shown((9, 1), (9, 2)), Vec::<String>::new());
    assert_eq!(shown((0, 1), (0, 2)), Vec::<String>::new());
}
