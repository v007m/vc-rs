use super::{BODY_BYTES, body};

#[test]
fn a_json_body_is_pretty_printed_and_other_text_kept_as_it_is() {
    assert_eq!(
        body(br#"{"id":1,"tags":["a"]}"#).lines,
        ["{", "  \"id\": 1,", "  \"tags\": [", "    \"a\"", "  ]", "}"]
    );
    assert_eq!(body(b"plain\ntext").lines, ["plain", "text"]);
    assert_eq!(body(b"").lines, Vec::<String>::new());
}

#[test]
fn a_binary_body_is_shown_as_text_with_control_characters_replaced() {
    let shown = body(b"\x1b[2J\xff\x00ok");
    assert_eq!(shown.lines, ["·[2J\u{fffd}·ok"]);
}

#[test]
fn a_body_over_64_kib_is_cut_and_its_whole_size_kept() {
    let big = vec![b'a'; BODY_BYTES + 10];
    let shown = body(&big);
    assert!(shown.cut);
    assert_eq!((shown.size, shown.lines[0].len()), (BODY_BYTES + 10, BODY_BYTES));
}
