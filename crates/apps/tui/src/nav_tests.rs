use super::Stack;

#[test]
fn push_shows_the_new_view_and_pop_goes_back_but_never_past_the_first() {
    let mut stack = Stack::new("tree");
    assert_eq!(*stack.top(), "tree");
    stack.push("test");
    stack.push("exchange");
    assert_eq!(*stack.top(), "exchange");
    assert!(stack.pop());
    assert_eq!(*stack.top(), "test");
    assert!(stack.pop());
    assert!(!stack.pop(), "the first view stays");
    assert_eq!(*stack.top(), "tree");
}

#[test]
fn clear_goes_back_to_the_first_view() {
    let mut stack = Stack::new(0);
    stack.push(1);
    stack.push(2);
    stack.clear();
    assert_eq!(*stack.top(), 0);
    assert!(!stack.pop(), "nothing is over it");
}
