use vc_model::Stopped;

use super::{Part, block};
use crate::conversation_testing::transcript;

fn plain(_: Part, text: &str) -> String {
    text.to_owned()
}

#[test]
fn the_loop_line_alone_or_with_each_row_lined_up_under_it() {
    let alone = block("chat", &transcript(Stopped::Answered), (false, "  ", &plain));
    assert_eq!(alone, "  chat  2 turns · 2 tool calls (lookupOrder, sendEmail) · answered · 2.1s · $0.0008\n");
    let whole = block("chat", &transcript(Stopped::Max), (true, "  ", &plain));
    insta::assert_snapshot!(whole);
}

#[test]
fn the_painter_sees_the_numbers_and_the_failed_call_apart() {
    let marked = |part: Part, text: &str| match part {
        Part::Quiet => format!("<q>{text}</q>"),
        Part::Failed => format!("<x>{}</x>", text.trim_end()),
        Part::Plain => text.trim_end().to_owned(),
    };
    let painted = block("chat", &transcript(Stopped::Answered), (true, "", &marked));
    assert!(painted.contains("<x>   tool       sendEmail ✕ unknown tool sendEmail</x>  <q>no entry</q>"), "{painted}");
    assert!(painted.starts_with("chat  <q>2 turns"), "{painted}");
}
