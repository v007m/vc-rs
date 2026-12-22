use super::AskedNote;

fn note() -> AskedNote {
    AskedNote {
        pipe: "paraphrase".to_owned(),
        api: "rewriters#mini".to_owned(),
        model: Some("mini-1".to_owned()),
        variant: 2,
        cached: false,
        cost: Some(1_500_000_000),
        rewrites_hash: "0123456789ab".to_owned(),
    }
}

#[test]
fn a_note_reads_as_one_line_with_its_model_and_cost() {
    assert_eq!(note().line(), "paraphrase rewriters#mini · variant 2 · mini-1 · $0.0015 · rewrites 0123456789ab");
}

#[test]
fn a_cached_note_says_so_and_an_unpriced_one_has_no_cost() {
    let cached = AskedNote { cached: true, cost: None, model: None, ..note() };
    assert_eq!(cached.line(), "paraphrase rewriters#mini · variant 2 · cached · rewrites 0123456789ab");
    let unpriced = AskedNote { cost: None, ..note() };
    assert_eq!(unpriced.line(), "paraphrase rewriters#mini · variant 2 · mini-1 · rewrites 0123456789ab");
}
