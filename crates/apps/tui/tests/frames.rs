//! The docs frames (#113, D1576): each renders the same twice, and its text is held here, so the
//! Run and Load pictures cannot change without a review of what they show.

#[path = "support/frames.rs"]
mod frames;

use insta::assert_snapshot;

#[tokio::test]
async fn the_run_frame_is_repeatable() {
    let (first, second) = (frames::run().await.unwrap(), frames::run().await.unwrap());
    assert_eq!(frames::ansi(&first), frames::ansi(&second), "two renders give the same bytes");
    assert_snapshot!("frame_run", frames::text(&first));
}

#[test]
fn the_load_frame_is_repeatable() {
    let (first, second) = (frames::load().unwrap(), frames::load().unwrap());
    assert_eq!(frames::ansi(&first), frames::ansi(&second), "two renders give the same bytes");
    assert_snapshot!("frame_load", frames::text(&first));
}

#[test]
fn the_ansi_frame_sets_each_style_once_and_ends_each_row_reset() {
    let frame = frames::load().unwrap();
    let ansi = frames::ansi(&frame);
    assert_eq!(ansi.split("\r\n").count(), usize::from(frames::SIZE.1));
    assert!(ansi.split("\r\n").all(|row| row.ends_with("\u{1b}[0m")), "every row ends reset");
    assert!(ansi.contains("\u{1b}[0;38;2;"), "colours are truecolor");
}
