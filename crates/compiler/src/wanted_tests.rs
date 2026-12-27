use std::collections::BTreeMap;

use vc_model::{ContentHash, SourceFile, SourcePath};

use super::{Reading, Wanted, WantedError, WantedRead, compile_wanted};
use crate::CompileInput;
use crate::cache::{Round, Rounds};
use crate::link::DataWanted;

const CONFIG: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";
const APIS: &str = "apis:\n  - id: get\n    path: /users/1\n";
const TESTS: &str = "tests:\n  - id: getsUser\n    call: users#get\n    expect:\n      custom:\n        - script: ../../hooks/h0.ts#check\n";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::data(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

fn input(config: &str) -> CompileInput {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/users/users.api.yaml", APIS),
        file("services/users/crud.test.yaml", TESTS),
    ];
    CompileInput { files, ..CompileInput::default() }
}

/// `hooks/h0.ts` to `hooks/h<last>.ts`, each importing the next; the last exports `check`.
fn chain(last: usize) -> BTreeMap<String, String> {
    let hook = |at: usize| {
        let text = if at == last {
            "export function check() { return true; }\n".to_owned()
        } else {
            format!("export {{ check }} from \"./h{}.ts\";\n", at + 1)
        };
        (format!("hooks/h{at}.ts"), text)
    };
    (0..=last).map(hook).collect()
}

/// A reader over `files` that records every ask; a file it lacks is a problem naming its path.
fn reader<'a>(
    files: &'a BTreeMap<String, String>,
    asks: &'a mut Vec<Vec<Wanted>>,
) -> impl FnMut(&[Wanted]) -> Result<WantedRead<String>, String> + 'a {
    move |wanted| {
        asks.push(wanted.to_vec());
        let (found, missing): (Vec<&Wanted>, Vec<&Wanted>) =
            wanted.iter().partition(|(path, _)| files.contains_key(path.as_str()));
        let read = found.into_iter().map(|(path, _)| file(path.as_str(), &files[path.as_str()])).collect();
        Ok((read, missing.into_iter().map(|(path, _)| path.as_str().to_owned()).collect()))
    }
}

/// A chain is followed through its imports, which only oxc (the `hooks` feature) reads.
#[test]
#[cfg(feature = "hooks")]
fn reads_each_hook_an_import_chain_reaches_one_level_a_round() {
    let (hooks, mut asks) = (chain(7), Vec::new());
    let (compiled, problems) = compile_wanted(input(CONFIG), reader(&hooks, &mut asks)).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let program = compiled.program.unwrap();
    assert_eq!(program.hooks.iter().count(), 8);
    let asked: Vec<&str> = asks.iter().flatten().map(|(path, _)| path.as_str()).collect();
    assert_eq!(asked, hooks.keys().map(String::as_str).collect::<Vec<_>>());
}

#[test]
#[cfg(feature = "hooks")]
fn a_chain_still_wanting_files_after_eight_rounds_is_too_deep() {
    let (hooks, mut asks) = (chain(8), Vec::new());
    let Err(error) = compile_wanted(input(CONFIG), reader(&hooks, &mut asks)) else { panic!("one round too many") };
    assert_eq!(error, WantedError::TooDeep(vec![SourcePath::new("hooks/h8.ts").unwrap()]));
    assert_eq!(asks.len(), 8);
    let message = "the project still names files after 8 rounds of reading them: hooks/h8.ts; a hook's imports may be nested too deep";
    assert_eq!(error.to_string(), message);
    assert_eq!(error.into_error(|reason| format!("refused: {reason}")), format!("refused: {message}"));
}

#[test]
fn a_file_that_cannot_be_read_is_asked_for_once_and_comes_back_as_a_problem() {
    let (none, mut asks) = (BTreeMap::new(), Vec::new());
    let (compiled, problems) = compile_wanted(input(CONFIG), reader(&none, &mut asks)).unwrap();
    assert_eq!(problems, ["hooks/h0.ts"]);
    assert_eq!(asks.len(), 1);
    assert!(compiled.hooks_wanted.iter().any(|path| path.as_str() == "hooks/h0.ts"));
}

#[test]
fn an_outside_data_file_is_asked_for_with_its_allowed_root() {
    let config = format!(
        "{CONFIG}datasets:\n  allowRoots: [../shared]\n  files:\n    - id: shared\n      file: ../shared/ok.csv\n"
    );
    let (hooks, mut asks) = (chain(0), Vec::new());
    let (_, problems) = compile_wanted(input(&config), reader(&hooks, &mut asks)).unwrap();
    assert_eq!(problems, ["../shared/ok.csv"]);
    let outside = (SourcePath::data("../shared/ok.csv").unwrap(), Some(SourcePath::data("../shared").unwrap()));
    assert_eq!(asks[0], [outside, (SourcePath::new("hooks/h0.ts").unwrap(), None)]);
}

#[test]
fn a_reader_that_fails_stops_the_loop_with_its_error() {
    let failing = |_: &[Wanted]| -> Result<WantedRead<String>, String> { Err("the disk is gone".to_owned()) };
    let Err(error) = compile_wanted(input(CONFIG), failing) else { panic!("the reader failed") };
    assert_eq!(error, WantedError::Read("the disk is gone".to_owned()));
    assert_eq!(error.to_string(), "the disk is gone");
    assert_eq!(error.into_error(|_| "too deep".to_owned()), "the disk is gone");
}

#[test]
fn a_project_that_wants_nothing_is_compiled_once_without_reading() {
    let tests = "tests:\n  - id: getsUser\n    call: users#get\n";
    let mut files = input(CONFIG).files;
    files[2] = file("services/users/crud.test.yaml", tests);
    let read = |_: &[Wanted]| -> Result<WantedRead<String>, String> { Err("asked".to_owned()) };
    let (compiled, problems) = compile_wanted(CompileInput { files, ..CompileInput::default() }, read).unwrap();
    assert!(compiled.program.is_some() && problems.is_empty());
    assert_eq!(compiled.cache.rounds(), None, "a loop that reads nothing records no rounds");
}

/// [`input`] with a dataset `datasets/users.csv` beside the hook, listed with `extra`.
fn with_dataset(extra: &[&str]) -> CompileInput {
    let listed = ["datasets/users.csv", "hooks/h0.ts", "hooks/h1.ts", "hooks/h2.ts"].iter().chain(extra);
    CompileInput { assets: Some(listed.map(|path| SourcePath::new(path).unwrap()).collect()), ..input(CONFIG) }
}

/// The hooks of [`chain`] with the dataset, its rows `rows`; each file's hash is its text's.
fn project(last: usize, rows: &str) -> BTreeMap<String, String> {
    let mut files = chain(last);
    drop(files.insert("datasets/users.csv".to_owned(), format!("id\n{rows}\n")));
    files
}

/// A reader over `files` that records every ask, each file hashed by its text.
fn hashing_reader<'a>(
    files: &'a BTreeMap<String, String>,
    asks: &'a mut Vec<Vec<Wanted>>,
) -> impl FnMut(&[Wanted]) -> Result<WantedRead<String>, String> + 'a {
    let mut inner = reader(files, asks);
    move |wanted| {
        let (read, problems) = inner(wanted)?;
        let hashed = |mut file: SourceFile| {
            file.hash = ContentHash::new(*blake3::hash(file.text.as_bytes()).as_bytes());
            file
        };
        Ok((read.into_iter().map(hashed).collect(), problems))
    }
}

/// The settled loop of `input` over `files` from `previous`, and the asks it made.
fn settle(
    input: CompileInput,
    files: &BTreeMap<String, String>,
    previous: crate::CompileCache,
) -> (crate::Compiled, Vec<Vec<Wanted>>) {
    let mut asks = Vec::new();
    let (compiled, problems) =
        compile_wanted(CompileInput { previous, ..input }, hashing_reader(files, &mut asks)).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    (compiled, asks)
}

/// What a compile gave, to compare a warm loop with a cold one.
fn shown(compiled: &crate::Compiled) -> String {
    let program = compiled.program.as_deref().map(|program| postcard::to_stdvec(program).unwrap());
    format!("{program:?} {:?} {:?} {:?}", compiled.diagnostics, compiled.data_wanted, compiled.hooks_wanted)
}

#[test]
fn a_loop_from_the_files_and_world_of_the_last_reads_its_rounds_again_and_links_nothing() {
    let files = project(0, "1");
    let (first, asks) = settle(with_dataset(&[]), &files, crate::CompileCache::new());
    assert_eq!(asks.len(), 1, "one round reads the dataset and the hook");
    assert_eq!(first.cache.rounds().map(crate::cache::Rounds::len), Some(1));
    let (again, asked_again) = settle(with_dataset(&["reports/run.html"]), &files, first.cache.clone());
    assert_eq!(asked_again, asks, "the same files are read, in one round");
    let (made, replayed) = (first.program.clone().unwrap(), again.program.clone().unwrap());
    assert!(std::sync::Arc::ptr_eq(&made, &replayed), "the last round is the memo's, so nothing links");
    assert_eq!(again.cache, first.cache, "so the cache is not saved again");
    let read = crate::CompileCache::from_bytes(&first.cache.to_bytes());
    let (from_disk, _) = settle(with_dataset(&[]), &files, read.clone());
    assert_eq!((shown(&from_disk), &from_disk.cache), (shown(&first), &read), "the rounds read back from bytes");
}

#[test]
fn a_round_whose_files_or_world_changed_compiles_from_there_as_a_cold_loop_does() {
    let files = project(0, "1");
    let (first, _) = settle(with_dataset(&[]), &files, crate::CompileCache::new());
    let mut more = files;
    drop(more.insert("datasets/more.csv".to_owned(), "id\n3\n".to_owned()));
    let changes = [(with_dataset(&[]), project(0, "2")), (with_dataset(&["datasets/more.csv"]), more)];
    for (input, now) in changes {
        let (cold, cold_asks) = settle(input.clone(), &now, crate::CompileCache::new());
        let (warm, warm_asks) = settle(input, &now, first.cache.clone());
        assert_eq!((shown(&warm), warm_asks), (shown(&cold), cold_asks));
        assert!(!std::sync::Arc::ptr_eq(&warm.program.unwrap(), first.program.as_ref().unwrap()), "it linked");
    }
}

#[test]
#[cfg(feature = "hooks")]
fn a_hook_whose_imports_changed_ends_the_replay_at_its_round() {
    let files = project(2, "1");
    let (first, asks) = settle(with_dataset(&[]), &files, crate::CompileCache::new());
    assert_eq!(asks.len(), 3, "a round for each level of the chain");
    let mut shorter = files;
    drop(shorter.insert("hooks/h1.ts".to_owned(), "export function check() { return true; }\n".to_owned()));
    let (cold, cold_asks) = settle(with_dataset(&[]), &shorter, crate::CompileCache::new());
    let (warm, warm_asks) = settle(with_dataset(&[]), &shorter, first.cache);
    assert_eq!(cold_asks.len(), 2, "h1 imports nothing now");
    assert_eq!((shown(&warm), warm_asks), (shown(&cold), cold_asks));
}

/// [`with_dataset`] whose config allows `../shared` and names `../shared/ok.csv` as a dataset.
fn with_shared() -> CompileInput {
    let config = format!(
        "{CONFIG}datasets:\n  allowRoots: [../shared]\n  files:\n    - id: shared\n      file: ../shared/ok.csv\n"
    );
    let mut input = with_dataset(&[]);
    input.files[0] = file("vibranium.config.yaml", &config);
    input
}

fn data(path: &str) -> SourcePath {
    SourcePath::data(path).unwrap()
}

#[test]
fn a_cache_whose_rounds_name_a_path_no_compile_could_want_is_not_replayed_and_the_path_is_not_read() {
    let mut files = project(0, "1");
    for (path, text) in
        [("../shared/ok.csv", "id\n2\n"), ("../../outside", "id\nsecret\n"), ("../elsewhere/x.csv", "id\n3\n")]
    {
        drop(files.insert(path.to_owned(), text.to_owned()));
    }
    let (cold, cold_asks) = settle(with_shared(), &files, crate::CompileCache::new());
    let shared = (data("../shared/ok.csv"), Some(data("../shared")));
    assert!(cold_asks[0].contains(&shared), "{cold_asks:?}");
    let (again, asked_again) = settle(with_shared(), &files, cold.cache.clone());
    assert_eq!(asked_again, cold_asks, "a path under an allowed root replays");
    assert!(
        std::sync::Arc::ptr_eq(again.program.as_ref().unwrap(), cold.program.as_ref().unwrap()),
        "and links nothing"
    );
    let start = Rounds::new(&with_shared().files);
    let key = cold.cache.rounds().and_then(|rounds| rounds.following(&start)).unwrap()[0].key().clone();
    let tampered = [
        (data("../../outside"), None),
        (data("../elsewhere/x.csv"), Some(data("../elsewhere"))),
        (data("../shared/ok.csv"), None),
    ];
    for bad in tampered {
        let mut rounds = Rounds::new(&with_shared().files);
        rounds.push(Round::new(key.clone(), &[shared.clone(), bad.clone()], &[]));
        let (warm, warm_asks) = settle(with_shared(), &files, cold.cache.clone().settled(rounds));
        assert!(!warm_asks.iter().flatten().any(|asked| asked.0 == bad.0 && asked.1 == bad.1), "{bad:?} is read");
        assert_eq!((shown(&warm), warm_asks), (shown(&cold), cold_asks.clone()), "{bad:?}");
    }
}

#[test]
fn a_compile_that_wants_a_path_no_compile_of_the_config_could_want_is_not_asked_for_it() {
    let input = with_shared();
    let reading = Reading::<String>::new(input.clone());
    let mut compiled = crate::compile(input);
    let wanted = |path: &str, root: Option<&str>| DataWanted { path: data(path), root: root.map(data) };
    compiled.data_wanted = vec![
        wanted("../../outside", None),
        wanted("../elsewhere/x.csv", Some("../elsewhere")),
        wanted("../shared/other.csv", None),
        wanted("../shared/ok.csv", Some("../shared")),
        wanted("datasets/users.csv", None),
    ];
    compiled.hooks_wanted = vec![SourcePath::new("hooks/h0.ts").unwrap()];
    let fresh = [
        (data("../shared/ok.csv"), Some(data("../shared"))),
        (data("datasets/users.csv"), None),
        (data("hooks/h0.ts"), None),
    ];
    assert_eq!(reading.fresh(&compiled), fresh);
}

#[test]
fn a_cache_holding_more_rounds_than_a_loop_makes_is_not_replayed() {
    let mut files = project(0, "1");
    drop(files.insert("../shared/ok.csv".to_owned(), "id\n2\n".to_owned()));
    let (cold, cold_asks) = settle(with_shared(), &files, crate::CompileCache::new());
    let start = Rounds::new(&with_shared().files);
    let key = cold.cache.rounds().and_then(|rounds| rounds.following(&start)).unwrap()[0].key().clone();
    let shared = (data("../shared/ok.csv"), Some(data("../shared")));
    let recorded = |count: usize| {
        let mut rounds = Rounds::new(&with_shared().files);
        for _ in 0..count {
            rounds.push(Round::new(key.clone(), std::slice::from_ref(&shared), &[]));
        }
        cold.cache.clone().settled(rounds)
    };
    let (warm, warm_asks) = settle(with_shared(), &files, recorded(super::ROUNDS + 1));
    assert_eq!((shown(&warm), warm_asks), (shown(&cold), cold_asks), "no replay read");
    let (_, replayed) = settle(with_shared(), &files, recorded(super::ROUNDS));
    assert_eq!(replayed.len(), 2, "{replayed:?}");
    assert_eq!(replayed[0], [shared], "as many as a loop makes are replayed until one reads otherwise");
}
