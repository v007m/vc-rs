//! Identity and wording checks of the link stage: generator IDs, file-ID labels, the cron help,
//! and `repeat` beside `examples` (D911).

use vc_diagnostics::{Category, Code, Diagnostic};
use vc_model::{ContentHash, SourceFile, SourcePath};

use crate::CompileInput;

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\n";
const APIS: &str = "baseUrl: http://x\napis:\n  - id: get\n    path: /users/1\n";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

fn compiled(files: &[(&str, &str)]) -> Vec<Diagnostic> {
    let files = files.iter().map(|(path, text)| file(path, text)).collect();
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    compiled.diagnostics.iter().filter(|found| found.code.category() != Category::Lifecycle).cloned().collect()
}

fn with_tests(config: &str, tests: &str) -> Vec<Diagnostic> {
    compiled(&[
        ("vibranium.config.yaml", config),
        ("services/users/users.api.yaml", APIS),
        ("services/users/crud.test.yaml", tests),
    ])
}

const TEST: &str = "tests:\n  - id: getsUser\n    call: users#get\n";

#[test]
fn a_generator_named_like_a_faker_module_compiles() {
    let config = format!("{CONFIG}generators:\n  - id: person\n    fake: number.int(1, 5)\n");
    let tests = "tests:\n  - id: getsUser\n    call: users#get\n    vars: {who: '${generator.person}'}\n";
    assert_eq!(with_tests(&config, tests), []);
}

#[test]
fn wrapper_generator_help_says_drop_fake() {
    let config = format!("{CONFIG}generators:\n  - id: team\n    fake: '${{fake.number.int(1, 5)}}'\n");
    let found = with_tests(&config, TEST);
    let [one] = found.as_slice() else { panic!("one diagnostic expected: {found:?}") };
    assert_eq!(one.code, Code::V2305);
    assert!(one.help[0].contains("without `${fake.` and `}`"), "{:?}", one.help);
}

#[test]
fn v2317_help_lists_step_form() {
    let config = format!("{CONFIG}schedules:\n  - id: nightly\n    cron: '0 2 * *'\n");
    let found = with_tests(&config, TEST);
    let cron = found.iter().find(|found| found.code == Code::V2317).expect("V2317");
    assert!(cron.help[0].contains("`a/n`"), "{:?}", cron.help);
}

#[test]
fn a_duplicate_file_id_label_says_it_comes_from_the_path() {
    let found = compiled(&[
        ("vibranium.config.yaml", CONFIG),
        ("services/users/users.api.yaml", APIS),
        ("services/users/crud.test.yaml", TEST),
        ("services/users/crud.test.json", "{\"tests\": [{\"id\": \"getsUser\", \"call\": \"users#get\"}]}"),
    ]);
    let two = found.iter().find(|found| found.code == Code::V2001).expect("V2001");
    assert_eq!(two.primary.text, "this file's ID `users.crud`, from its path");
    assert_eq!(two.secondary.len(), 1);
}

#[test]
fn examples_with_repeat_run_rows_times_repeat_without_v2214() {
    let tests = "tests:\n  - id: getsUser\n    call: users#get\n    repeat: 2\n    examples: [{a: 1}, {a: 2}]\n";
    assert_eq!(with_tests(CONFIG, tests), []);
}
