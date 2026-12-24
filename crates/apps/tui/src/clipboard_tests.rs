use super::{base64, osc52};

#[test]
fn bytes_are_base64_padded_as_rfc_4648_gives_them() {
    let cases =
        [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("foobar", "Zm9vYmFy")];
    for (text, encoded) in cases {
        assert_eq!(base64(text.as_bytes()), encoded, "{text}");
    }
}

#[test]
fn the_clipboard_sequence_carries_the_text_in_base64() {
    assert_eq!(osc52("curl x"), "\x1b]52;c;Y3VybCB4\x07");
}
