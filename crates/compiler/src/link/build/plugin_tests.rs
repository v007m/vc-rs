use indexmap::IndexMap;
use vc_model::{Part, SourceFileId, StringTable, Template, TemplateValue};

use super::block;
use crate::link::project::{self, Source};
use crate::parts::Tools;
use crate::testing::file;

/// The type and block of each api in `apis`, read straight from the file.
fn blocks(apis: &str) -> Vec<Option<(String, TemplateValue)>> {
    let file = file("services/store/store.api.yaml", apis);
    let (tools, mut strings) = (Tools::new(), StringTable::new());
    let unit = crate::stage::unit(SourceFileId::new(0), &file, (&tools, &mut strings));
    let source = Source::new(SourceFileId::new(0), &file, &unit).unwrap();
    let read = |api| block(&source, api).map(|(name, block)| (name.to_owned(), block));
    project::list(source.root, "apis").iter().map(read).collect()
}

/// A map of plain strings, in order.
fn map(pairs: &[(&str, &str)]) -> TemplateValue {
    let text = |value: &str| TemplateValue::String(Template { parts: vec![Part::Literal(value.to_owned())] });
    TemplateValue::Map(pairs.iter().map(|(key, value)| ((*key).to_owned(), text(value))).collect())
}

#[test]
fn an_api_sends_its_file_s_block_with_its_own_keys_over_it() {
    let apis = "type: kv\nkv: {namespace: users, op: get}\napis:\n  - id: put\n    kv: {op: put, key: a}\n";
    let sent = map(&[("namespace", "users"), ("op", "put"), ("key", "a")]);
    assert_eq!(blocks(apis), [Some(("kv".to_owned(), sent))], "the file's keys first, the api's over them");
}

#[test]
fn an_api_with_no_block_sends_its_file_s_or_an_empty_map_and_one_with_no_type_none() {
    let filed = blocks("type: kv\nkv: {namespace: users}\napis:\n  - id: get\n");
    assert_eq!(filed, [Some(("kv".to_owned(), map(&[("namespace", "users")])))]);
    let bare = blocks("apis:\n  - id: get\n    type: kv\n");
    assert_eq!(bare, [Some(("kv".to_owned(), TemplateValue::Map(IndexMap::new())))]);
    assert_eq!(blocks("apis:\n  - id: get\n    path: /x\n"), [None]);
}
