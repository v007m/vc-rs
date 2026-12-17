use super::{characters, lcs_len, normalised, ratio, tokens};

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

#[test]
fn tokens_are_lowercased_words_and_punctuation_marks() {
    let tokens = tokens("Refunds take 30 days, as «The Policy» says.").unwrap_or_default();
    let expected = ["refunds", "take", "30", "days", ",", "as", "«", "the", "policy", "»", "says", "."];
    assert_eq!(tokens, expected);
    assert_eq!(characters("CAFÉ").unwrap_or_default(), ['c', 'a', 'f', 'é']);
}

#[test]
fn the_longest_common_subsequence_skips_what_differs() {
    assert_eq!(lcs_len(&['k', 'i', 't', 't', 'e', 'n'], &['s', 'i', 't', 't', 'i', 'n', 'g']), 4);
    assert_eq!(lcs_len::<char>(&[], &['a']), 0);
    assert_eq!(lcs_len(&["a", "b", "c"], &["c", "a", "b"]), 2);
}

#[test]
fn a_ratio_over_nothing_is_zero() {
    assert!(ratio(1, 0).abs() < f64::EPSILON);
    assert!((ratio(1, 4) - 0.25).abs() < f64::EPSILON);
}
