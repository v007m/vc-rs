use super::{Fields, expected};

fn fields(pairs: &[(&str, &str)]) -> Fields {
    pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

#[test]
fn the_response_matches_hand_worked_answers() {
    let int = fields(&[
        ("algorithm", "MD5-sess"),
        ("nonce", "n0nce"),
        ("cnonce", "c0ffee"),
        ("uri", "/digest/MD5-sess/auth-int?x=1"),
        ("qop", "auth-int"),
        ("nc", "00000001"),
    ]);
    assert_eq!(expected("POST", br#"{"a":1}"#, &int).as_deref(), Some("3dd07492c3b62982f4e4ae5f9151aa0e"));
    let mut sha = int;
    sha.insert("algorithm".into(), "SHA-256-sess".into());
    sha.insert("qop".into(), "auth".into());
    let right = "b1229fda6cbde871c885cf1853f967e3a9b00679c2d3f8c667296128d90fabd1";
    assert_eq!(expected("POST", br#"{"a":1}"#, &sha).as_deref(), Some(right));
    assert!(expected("GET", b"", &fields(&[("nonce", "n")])).is_none(), "no uri, no answer");
}
