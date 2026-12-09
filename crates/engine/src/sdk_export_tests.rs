use std::collections::BTreeMap;

use vc_testkit::FakeVcs;

use super::{Export, RunnerOnly};
use crate::sample::engine;

const STOCK: &str = "services/stock/stock.api.yaml";
const STOCK_APIS: &str = "\
baseUrl: ${var.baseUrl}
apis:
  - id: count
    path: /stock
    beforeRequest:
      - function: callback:signsRequest
  - id: reserve
    method: POST
    path: /stock/reserve
";
const PICK: &str = "services/stock/pick.test.yaml";
const PICK_TESTS: &str = "\
tests:
  - id: countsStock
    call: stock#count
  - id: seedsThenLists
    before:
      - function: callback:cb1
    call: users#list
  - id: listsUsers
    call: users#list
  - id: checksByHand
    call: users#list
    expect:
      status: 200
      custom:
        - function: callback:cb2
        - function: callback:cb1
";
const PICK_LEFT: &str = "tests:\n  - id: listsUsers\n    call: users#list\n";
const SEEDED: &str = "services/users/seeded.test.yaml";
const SEEDED_TESTS: &str = "\
beforeAll:
  - function: callback:seedUsers
tests:
  - id: listsSeeded
    call: users#list
";

fn overlay(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files.iter().map(|&(path, text)| (path.to_owned(), text.to_owned())).collect()
}

fn exported(files: &[(&str, &str)]) -> Export {
    let engine = engine(FakeVcs::default());
    let compiled = engine.compile(&overlay(files)).unwrap();
    assert!(!compiled.report.has_errors(), "{:?}", compiled.report.diagnostics);
    engine.export(&compiled.program.unwrap()).unwrap()
}

fn runner_only(path: &str, test: &str, callbacks: &[&str]) -> RunnerOnly {
    let callbacks = callbacks.iter().map(|&id| id.to_owned()).collect();
    RunnerOnly { path: path.to_owned(), test: test.to_owned(), callbacks }
}

#[test]
fn a_test_that_reaches_a_callback_is_cut_and_an_api_file_holding_one_is_left_out() {
    let export = exported(&[(STOCK, STOCK_APIS), (PICK, PICK_TESTS)]);
    assert_eq!(export.files, overlay(&[(PICK, PICK_LEFT)]), "only the test with no callback is left");
    assert_eq!(
        export.runner_only,
        [
            runner_only(PICK, "stock.pick#countsStock", &["signsRequest"]),
            runner_only(PICK, "stock.pick#seedsThenLists", &["cb1"]),
            runner_only(PICK, "stock.pick#checksByHand", &["cb2", "cb1"]),
            runner_only(STOCK, "", &["signsRequest"]),
        ]
    );
}

#[test]
fn a_callback_in_a_files_lifecycle_cuts_every_test_and_leaves_the_file_out() {
    let export = exported(&[(SEEDED, SEEDED_TESTS)]);
    assert!(export.files.is_empty(), "{:?}", export.files);
    let expected =
        [runner_only(SEEDED, "users.seeded#listsSeeded", &["seedUsers"]), runner_only(SEEDED, "", &["seedUsers"])];
    assert_eq!(export.runner_only, expected);
}

#[test]
fn a_test_file_whose_every_test_is_cut_is_left_out_whole() {
    let only = "tests:\n  - id: countsStock\n    call: stock#count\n";
    let export = exported(&[(STOCK, STOCK_APIS), (PICK, only)]);
    assert!(export.files.is_empty(), "{:?}", export.files);
    let tests: Vec<_> = export.runner_only.iter().map(|found| (found.path.as_str(), found.test.as_str())).collect();
    assert_eq!(tests, [(PICK, "stock.pick#countsStock"), (PICK, ""), (STOCK, "")]);
}

#[test]
fn an_overlay_without_callbacks_exports_whole() {
    let export = exported(&[(PICK, PICK_LEFT)]);
    assert_eq!((export.files, export.runner_only), (overlay(&[(PICK, PICK_LEFT)]), Vec::new()));
}
