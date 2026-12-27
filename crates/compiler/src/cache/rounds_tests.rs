use vc_model::{ContentHash, SourceFile, SourcePath};

use super::{Round, Rounds};
use crate::CompileInput;
use crate::cache::LinkKey;
use crate::link::{Dated, Looked};

fn file(path: &str, byte: u8) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: String::new(), hash: ContentHash::new([byte; 32]) }
}

fn key(dated: Dated) -> LinkKey {
    LinkKey::of(&CompileInput::default(), (None::<Looked>, dated))
}

fn wanted(paths: &[(&str, Option<&str>)]) -> Vec<crate::Wanted> {
    let path = |text: &str| SourcePath::data(text).unwrap();
    paths.iter().map(|(at, root)| (path(at), root.map(path))).collect()
}

#[test]
fn rounds_follow_a_fresh_loop_only_from_the_same_files_in_any_order() {
    let mut recorded = Rounds::new(&[file("a.api.yaml", 1), file("b.test.yaml", 2)]);
    recorded.push(Round::new(key(Dated::Unread), &wanted(&[("datasets/x.csv", None)]), &[file("datasets/x.csv", 3)]));
    assert_eq!(recorded.len(), 1);
    let same = Rounds::new(&[file("b.test.yaml", 2), file("a.api.yaml", 1)]);
    assert_eq!(recorded.following(&same).map(<[Round]>::len), Some(1));
    for other in [
        vec![file("a.api.yaml", 1)],
        vec![file("a.api.yaml", 9), file("b.test.yaml", 2)],
        vec![file("a.api.yaml", 1), file("c.test.yaml", 2)],
    ] {
        assert_eq!(recorded.following(&Rounds::new(&other)), None);
    }
    assert_eq!(Rounds::new(&[]).len(), 0);
}

#[test]
fn a_round_gives_its_wanted_files_while_its_key_fits_and_knows_its_read_again() {
    let asked = wanted(&[("../shared/ok.csv", Some("../shared")), ("hooks/h.ts", None)]);
    let read = [file("hooks/h.ts", 4), file("x.csv", 5)];
    let round = Round::new(key(Dated::Until(vc_model::Date::parse("2026-11-05").unwrap())), &asked, &read);
    let on = |day: &str| CompileInput { today: vc_model::Date::parse(day), ..CompileInput::default() };
    assert_eq!(round.wanted(&on("2026-11-04")), Some(asked.clone()));
    assert_eq!(round.wanted(&on("2026-11-06")), None, "its key does not fit");
    assert_eq!(round.names(), Some(asked), "what it names, whether or not its key fits");
    assert_eq!(round.key(), &key(Dated::Until(vc_model::Date::parse("2026-11-05").unwrap())));
    assert!(round.read_again(&[file("x.csv", 5), file("hooks/h.ts", 4)]));
    assert!(!round.read_again(&[file("hooks/h.ts", 4)]));
    assert!(!round.read_again(&[file("hooks/h.ts", 6), file("x.csv", 5)]));
}
