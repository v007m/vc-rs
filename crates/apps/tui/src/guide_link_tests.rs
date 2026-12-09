use std::ffi::OsStr;
use std::path::Path;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::{Linker, file_url, wanted};

const OPEN: &str = "\x1b]8;;file://";
const CLOSE: &str = "\x1b]8;;\x1b\\";

/// A 40 by 3 screen with `crud.yaml` in the top border at column 2.
fn drawn() -> (Buffer, Rect) {
    let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 3));
    buffer.set_string(1, 0, " crud.yaml ", Style::new());
    (buffer, Rect::new(2, 0, 9, 1))
}

/// `text` without its CSI escapes (cursor moves, colours and attributes).
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.as_str().starts_with('[') {
            while chars.next().is_some_and(|next| !next.is_ascii_alphabetic()) {}
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn links_are_written_only_to_a_terminal_with_no_color_unset_or_empty() {
    assert!(wanted(None, true));
    assert!(wanted(Some(OsStr::new("")), true));
    assert!(!wanted(Some(OsStr::new("1")), true));
    assert!(!wanted(None, false));
}

#[cfg(unix)]
#[test]
fn a_file_url_is_absolute_with_each_unsafe_byte_escaped() {
    let url = file_url(Path::new("/home/ada/my guide"), "services/users/crud.test.yaml");
    assert_eq!(url, "file:///home/ada/my%20guide/services/users/crud.test.yaml");
    assert_eq!(file_url(Path::new("/p"), "a#b?c"), "file:///p/a%23b%3Fc");
}

#[test]
fn a_title_is_written_inside_a_link_to_its_file() {
    let (buffer, area) = drawn();
    let mut linker = Linker::new(Path::new("/p").to_path_buf());
    let text = String::from_utf8(linker.update(&buffer, Some((area, "crud.yaml".to_owned()))).unwrap()).unwrap();
    let url = text.find(OPEN).unwrap() + OPEN.len();
    let opened = url + text[url..].find('\x1b').unwrap();
    assert_eq!(&text[url..opened], "/p/crud.yaml");
    let end = text.find(CLOSE).unwrap();
    assert_eq!(plain(&text[opened + 2..end]), "crud.yaml");
}

#[test]
fn a_link_that_goes_is_painted_over_once_without_one() {
    let (buffer, area) = drawn();
    let mut linker = Linker::new(Path::new("/p").to_path_buf());
    linker.update(&buffer, Some((area, "crud.yaml".to_owned()))).unwrap();
    let gone = String::from_utf8(linker.update(&buffer, None).unwrap()).unwrap();
    assert!(!gone.contains(OPEN), "{gone:?}");
    assert_eq!(plain(&gone), "crud.yaml");
    assert_eq!(linker.update(&buffer, None).unwrap(), Vec::<u8>::new());
}

#[test]
fn a_link_is_written_again_on_every_draw_and_never_outside_the_screen() {
    let (buffer, area) = drawn();
    let mut linker = Linker::new(Path::new("/p").to_path_buf());
    let now = Some((area, "crud.yaml".to_owned()));
    linker.update(&buffer, now.clone()).unwrap();
    assert!(String::from_utf8(linker.update(&buffer, now).unwrap()).unwrap().contains(OPEN));
    let outside = Some((Rect::new(50, 9, 4, 1), "x".to_owned()));
    assert_eq!(Linker::new(Path::new("/p").to_path_buf()).update(&buffer, outside).unwrap(), Vec::<u8>::new());
}
