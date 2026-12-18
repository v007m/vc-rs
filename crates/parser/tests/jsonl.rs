use vc_diagnostics::{Code, Diagnostics};
use vc_model::{Pos, SourceFileId, SourcePath};
use vc_parser::{Node, ScalarKind, Syntax};

fn jsonl(text: &str) -> (Option<Node>, Diagnostics) {
    vc_parser::parse(SourceFileId::new(4), Syntax::Jsonl, text)
}

const fn place(at: Pos) -> (u32, u32, usize) {
    (at.line, at.column, at.offset)
}

#[test]
fn a_jsonl_file_is_json_lines_by_its_suffix() {
    assert_eq!(Syntax::of(&SourcePath::new("datasets/questions.jsonl").unwrap()), Syntax::Jsonl);
    assert!(Syntax::Jsonl.is_json() && Syntax::Json.is_json() && !Syntax::Csv.is_json());
}

#[test]
fn reads_each_line_into_a_row_with_the_file_s_positions() {
    let (root, diagnostics) =
        jsonl("{\"q\": \"Capital of France?\", \"n\": 2}\n{\"q\": \"Köln?\", \"tags\": [\"a\"]}\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let root = root.unwrap();
    assert_eq!(root.items().len(), 2);
    let second = &root.items()[1];
    assert_eq!(second.get("q").and_then(Node::as_str), Some("Köln?"));
    assert_eq!((place(second.span.start), place(second.span.end)), ((2, 1, 36), (2, 30, 66)));
    let n = root.items()[0].get("n").unwrap().as_scalar().unwrap();
    assert_eq!(n.kind, ScalarKind::Int);
    assert_eq!(root.span.file, SourceFileId::new(4));
}

#[test]
fn blank_lines_crlf_and_a_byte_order_mark_are_read() {
    let (root, diagnostics) = jsonl("\u{feff}{\"a\": 1}\r\n\r\n   \n{\"a\": 2}\r\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let root = root.unwrap();
    let values: Vec<&str> =
        root.items().iter().filter_map(|row| row.get("a")?.as_scalar()).map(|a| a.text.as_str()).collect();
    assert_eq!(values, ["1", "2"]);
    assert_eq!(root.items()[1].span.start.line, 4);
    assert!(jsonl("").0.unwrap().items().is_empty(), "an empty file has no rows");
}

#[test]
fn a_line_that_is_not_json_is_v1001_at_that_line_and_every_bad_line_is_reported() {
    let (root, diagnostics) = jsonl("{\"a\": 1}\n{\"a\": 1,}\n{\"a\": 2}\n{a: 3}\n");
    assert!(root.is_none());
    let found: Vec<(Code, u32)> = diagnostics.iter().map(|found| (found.code, found.primary.span.start.line)).collect();
    assert_eq!(found, [(Code::V1001, 2), (Code::V1001, 4)]);
}

#[test]
fn two_values_on_a_line_are_v1001() {
    let (root, diagnostics) = jsonl("{\"a\": 1} {\"a\": 2}\n");
    assert!(root.is_none());
    assert_eq!(diagnostics.iter().map(|found| found.code).collect::<Vec<_>>(), [Code::V1001]);
}

#[test]
fn a_line_that_is_not_an_object_is_v1002_at_it() {
    let (root, diagnostics) = jsonl("{\"a\": 1}\n[1, 2]\n\"text\"\n");
    assert!(root.is_none());
    let found: Vec<_> = diagnostics.iter().collect();
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].code, found[0].message.as_str()), (Code::V1002, "line 2 is not a JSON object"));
    assert_eq!((place(found[0].primary.span.start), place(found[0].primary.span.end)), ((2, 1, 9), (2, 7, 15)));
    assert_eq!(found[1].primary.span.start.line, 3);
}
