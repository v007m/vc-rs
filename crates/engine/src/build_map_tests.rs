use vc_diagnostics::Code;

use crate::CheckRequest;
use crate::mock_fixture::{CONFIG, engine};

const USERS: (&str, &[u8]) = ("services/users/users.api.yaml", b"apis:\n  - id: list\n    path: /users\n");

const BUILT: &str = ".vibranium/build/ts/services/users/crud.test.yaml";

/// Line 4 calls an api that does not exist.
const CRUD: &[u8] = b"tests:\n  - id: listsUsers\n    steps:\n      - call: users#nope\n";

const MAP: &str = ".vibranium/build/ts/services/users/crud.test.yaml.map.json";

fn checked(files: &[(&str, &[u8])]) -> (Vec<String>, Vec<String>) {
    let mut all = vec![CONFIG, USERS];
    all.extend_from_slice(files);
    let report = engine(&all).check(&CheckRequest::default()).unwrap();
    let error = report.diagnostics.iter().find(|diagnostic| diagnostic.primary.span.start.line == 4);
    let notes = error.map(|diagnostic| diagnostic.notes.clone()).unwrap_or_default();
    (notes.into_iter().filter(|note| note.starts_with("built by")).collect(), report.notices)
}

#[test]
fn a_diagnostic_in_a_built_file_names_the_source_line_of_the_last_entry_at_or_before_it() {
    let map = br#"{"version":1,"source":"services/users/crud.vc.ts","lines":[[1,3,1],[2,4,3],[4,9,7],[5,12,7]]}"#;
    let (notes, notices) = checked(&[(BUILT, CRUD), (MAP, map)]);
    assert_eq!(notes, ["built by `vc build` from services/users/crud.vc.ts:9:7"]);
    assert!(notices.is_empty(), "{notices:?}");
    let before = br#"{"version":1,"source":"services/users/crud.vc.ts","lines":[[2,4,3],[3,6,5]]}"#;
    assert_eq!(checked(&[(BUILT, CRUD), (MAP, before)]).0, ["built by `vc build` from services/users/crud.vc.ts:6:5"]);
}

#[test]
fn no_map_no_note_and_a_map_that_cannot_be_used_is_a_notice_that_quotes_nothing() {
    assert_eq!(checked(&[(BUILT, CRUD)]), (vec![], vec![]));
    let refused = [
        (r#"{"version":2,"source":"a.ts","lines":[]}"#, "its version is not 1"),
        (r#"{"version":1,"source":"../secret/token.ts","lines":[[1,1,1]]}"#, "its source is not a path in the project"),
        (r#"{"version":1,"source":".env","lines":[[1,1,1]]}"#, "its source is not a path in the project"),
        (r#"{"version":1,"source":"a.ts","lines":[[1,"x",1]]}"#, "a line is not three numbers"),
        ("not json sk-live-123", "it is not JSON"),
    ];
    for (map, reason) in refused {
        let (notes, notices) = checked(&[(BUILT, CRUD), (MAP, map.as_bytes())]);
        assert!(notes.is_empty(), "{map}");
        assert_eq!(notices, [format!("the source map {MAP} is ignored: {reason}")], "{map}");
    }
    let huge = format!(r#"{{"version":1,"source":"a.ts","lines":[{}[1,1,1]]}}"#, "[1,1,1],".repeat(150_000));
    assert_eq!(
        checked(&[(BUILT, CRUD), (MAP, huge.as_bytes())]).1,
        [format!("the source map {MAP} is ignored: it is over 1 MiB")]
    );
}

#[test]
fn a_file_written_by_hand_gets_no_note_and_one_built_from_it_is_a_duplicate_file_id() {
    let map = br#"{"version":1,"source":"services/users/crud.vc.ts","lines":[[1,1,1]]}"#;
    let hand = ("services/users/crud.test.yaml", CRUD);
    let report = engine(&[CONFIG, USERS, hand, (BUILT, CRUD), (MAP, map)]).check(&CheckRequest::default()).unwrap();
    let duplicate = report.diagnostics.iter().find(|diagnostic| diagnostic.code == Code::V2001);
    assert!(duplicate.is_some_and(|d| d.message.contains("users.crud")), "{:?}", report.diagnostics);
    assert_eq!(checked(&[hand]), (vec![], vec![]), "no note on a file written by hand");
}

#[test]
fn a_file_the_go_sdk_built_names_its_go_source() {
    let built = ".vibranium/build/go/services/users/crud.test.yaml";
    let map = format!("{built}.map.json");
    let lines = br#"{"version":1,"source":"services/users/crud_test.go","lines":[[4,27,11]]}"#;
    let (notes, notices) = checked(&[(built, CRUD), (&map, lines.as_slice())]);
    assert_eq!(notes, ["built by `vc build` from services/users/crud_test.go:27:11"]);
    assert!(notices.is_empty(), "{notices:?}");
}
