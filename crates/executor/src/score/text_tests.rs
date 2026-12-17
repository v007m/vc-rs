use super::normalised;

#[test]
fn normalising_follows_squad() {
    let cases = [
        ("The Eiffel Tower!", "eiffel tower"),
        ("  an   apple,\ta pear ", "apple pear"),
        ("«Paris» — c’est ça.", "paris cest ça"),
        ("Theatre and anthem", "theatre and anthem"),
        ("U.S.A.", "usa"),
        ("", ""),
    ];
    for (text, expected) in cases {
        assert_eq!(normalised(text).as_deref(), Ok(expected), "{text}");
    }
}
