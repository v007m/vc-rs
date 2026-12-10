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
    let only = "tests:\n  - id: countsStock\n    call: stock#count\n  - id: seedsFirst\n    before:\n      - function: callback:cb1\n    call: stock#count\n";
    let export = exported(&[(STOCK, STOCK_APIS), (PICK, only)]);
    assert!(export.files.is_empty(), "{:?}", export.files);
    let expected = [
        runner_only(PICK, "stock.pick#countsStock", &["signsRequest"]),
        runner_only(PICK, "stock.pick#seedsFirst", &["cb1", "signsRequest"]),
        runner_only(PICK, "", &["signsRequest", "cb1"]),
        runner_only(STOCK, "", &["signsRequest"]),
    ];
    assert_eq!(export.runner_only, expected, "the file left out lists what its cut tests reach");
}

#[test]
fn an_overlay_without_callbacks_exports_whole() {
    let export = exported(&[(PICK, PICK_LEFT)]);
    assert_eq!((export.files, export.runner_only), (overlay(&[(PICK, PICK_LEFT)]), Vec::new()));
}

#[test]
fn a_test_reusing_a_cut_test_a_lifecycle_calling_a_left_out_api_and_a_load_mixing_a_cut_test_are_cut_too() {
    let reuse = "services/stock/reuse.test.yaml";
    let reuse_tests = "\
tests:
  - id: reusesCount
    steps:
      - test: stock.pick#countsStock
  - id: listsUsers
    call: users#list
";
    let setup = "services/stock/setup.test.yaml";
    let setup_tests = "beforeAll:\n  - call: stock#reserve\ntests:\n  - id: listsUsers\n    call: users#list\n";
    let peak = "load/stock/peak.load.yaml";
    let peak_text = "mix:\n  - {test: stock.pick#countsStock, weight: 1}\nstages:\n  - {duration: 3s, users: 2}\n";
    let pick = "tests:\n  - id: countsStock\n    call: stock#count\n  - id: listsUsers\n    call: users#list\n";
    let files = [(STOCK, STOCK_APIS), (PICK, pick), (reuse, reuse_tests), (setup, setup_tests), (peak, peak_text)];
    let export = exported(&files);
    let left = "tests:\n  - id: listsUsers\n    call: users#list\n";
    assert_eq!(export.files, overlay(&[(PICK, PICK_LEFT), (reuse, left)]), "nothing left names a left-out api");
    assert_eq!(
        export.runner_only,
        [
            runner_only(peak, "", &["signsRequest"]),
            runner_only(PICK, "stock.pick#countsStock", &["signsRequest"]),
            runner_only(reuse, "stock.reuse#reusesCount", &["signsRequest"]),
            runner_only(setup, "stock.setup#listsUsers", &["signsRequest"]),
            runner_only(setup, "", &["signsRequest"]),
            runner_only(STOCK, "", &["signsRequest"]),
        ]
    );
}
