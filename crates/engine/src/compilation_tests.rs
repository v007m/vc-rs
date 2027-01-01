use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use vc_diagnostics::{Code, Severity};
use vc_interfaces::{CompileCacheError, CompileCacheStore, SourceProvider};
use vc_model::{Event, Sequenced};
use vc_testkit::{FakeTransport, FakeVcs, MemoryEnvironment, MemorySources, status};

use crate::sample::{builder, engine};
use crate::{CheckRequest, Engine, EngineError, RunFeed, RunRequest, RunWatch, interrupts};

const EXTRA: &str = "services/users/extra.test.yaml";
const EXTRA_TEST: &str = "tests:\n  - id: getsExtra\n    call: users#list\n";

fn overlay(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files.iter().map(|&(path, text)| (path.to_owned(), text.to_owned())).collect()
}

#[test]
fn a_clean_overlay_compiles_to_a_program_and_the_files_on_disk_stay_as_they_are() {
    let engine = engine(FakeVcs::default());
    let compiled = engine.compile(&overlay(&[(EXTRA, EXTRA_TEST)])).unwrap();
    assert!(!compiled.report.has_errors(), "{:?}", compiled.report.diagnostics);
    let Some(program) = compiled.program else { panic!("no errors, so a program") };
    assert_eq!(program.overlay(), &overlay(&[(EXTRA, EXTRA_TEST)]));
    assert_eq!(
        compiled.report,
        engine.check(&CheckRequest { overlay: overlay(&[(EXTRA, EXTRA_TEST)]), ..Default::default() }).unwrap()
    );
    assert!(engine.read_file(EXTRA).is_err(), "nothing was written");
}

#[test]
fn an_overlay_with_errors_gives_its_diagnostics_and_no_program() {
    let engine = engine(FakeVcs::default());
    let broken = overlay(&[(EXTRA, "tests:\n  - id: getsExtra\n    call: users#nope\n")]);
    let compiled = engine.compile(&broken).unwrap();
    assert!(compiled.program.is_none(), "a program is kept only without errors");
    assert!(compiled.report.has_errors(), "{:?}", compiled.report.diagnostics);
    let codes: Vec<String> = compiled.report.diagnostics.iter().map(|found| found.code.to_string()).collect();
    assert!(codes.iter().all(|code| code.starts_with('V')), "{codes:?}");
}

#[test]
fn an_overlay_path_outside_the_project_or_not_a_definition_is_refused() {
    let engine = engine(FakeVcs::default());
    for path in ["../escape.test.yaml", "/etc/escape.test.yaml", ".vibranium/x.test.yaml", ".env", "notes.md", ""] {
        let refused = engine.compile(&overlay(&[(path, EXTRA_TEST)]));
        assert!(matches!(&refused, Err(EngineError::Edit { .. })), "{path}: {refused:?}");
    }
}

const BUILT: &str = ".vibranium/build/ts/services/users/extra.test.yaml";

#[tokio::test]
async fn an_overlay_may_stand_in_for_the_yaml_vc_build_writes_and_takes_the_id_it_mirrors() {
    let engine: Engine =
        builder(FakeVcs::default()).transport(Arc::new(FakeTransport::new(|_, _| Ok(status(200))))).build().unwrap();
    for path in [
        BUILT,
        ".vibranium/build/py/services/users/extra.test.yaml",
        ".vibranium/build/go/services/users/extra.test.yaml",
        r".\.vibranium\build\ts\services\users\extra.test.yaml",
    ] {
        let compiled = engine.compile(&overlay(&[(path, EXTRA_TEST)])).unwrap();
        assert!(!compiled.report.has_errors(), "{path}: {:?}", compiled.report.diagnostics);
        let Some(program) = compiled.program else { panic!("{path}: no errors, so a program") };
        assert!(program.overlay().keys().all(|key| key.starts_with(".vibranium/build/")), "{path}: kept with `/`");
        let labels = ran(&engine, Some(program)).await;
        assert!(labels.iter().any(|label| label == "users.extra#getsExtra"), "{path}: {labels:?}");
    }
    let refused = engine.check(&CheckRequest { overlay: overlay(&[(BUILT, EXTRA_TEST)]), ..Default::default() });
    assert!(matches!(refused, Err(EngineError::Edit { .. })), "the editor's check still refuses `.vibranium/`");
}

#[test]
fn only_definition_files_under_a_build_language_folder_are_taken_from_vibranium() {
    let engine = engine(FakeVcs::default());
    let refused = [
        ".vibranium/build/extra.test.yaml",
        ".vibranium/build/java/services/users/extra.test.yaml",
        ".vibranium/cache/extra.test.yaml",
        ".vibranium/build/ts/vibranium.config.yaml",
        ".vibranium/build/ts/.env.schema",
        ".vibranium/build/ts/.git/extra.test.yaml",
        ".vibranium/build/ts/services/users/extra.vc.ts",
        ".vibranium/build/ts/../../escape.test.yaml",
        ".vibranium/build/ts/",
        "/.vibranium/build/ts/services/users/extra.test.yaml",
    ];
    for path in refused {
        let compiled = engine.compile(&overlay(&[(path, EXTRA_TEST)]));
        assert!(matches!(&compiled, Err(EngineError::Edit { .. })), "{path}: {compiled:?}");
    }
}

#[test]
fn a_built_file_with_the_id_of_a_project_file_is_v2001_not_a_replacement() {
    let engine = engine(FakeVcs::default());
    let twin = ".vibranium/build/ts/services/users/crud.test.yaml";
    let compiled = engine.compile(&overlay(&[(twin, EXTRA_TEST)])).unwrap();
    assert!(compiled.program.is_none(), "two files with one ID is an error");
    let found: Vec<(String, String)> =
        compiled.report.diagnostics.iter().map(|found| (found.code.to_string(), found.message.clone())).collect();
    assert!(found.contains(&("V2001".to_owned(), "two files have the ID `users.crud`".to_owned())), "{found:?}");
    let both = overlay(&[(BUILT, EXTRA_TEST), (".vibranium/build/py/services/users/extra.test.yaml", EXTRA_TEST)]);
    let compiled = engine.compile(&both).unwrap();
    let codes: Vec<String> = compiled.report.diagnostics.iter().map(|found| found.code.to_string()).collect();
    assert!(
        codes.contains(&"V2001".to_owned()) && compiled.program.is_none(),
        "a ts and a py file with one ID: {codes:?}"
    );
    for other in
        [".vibranium/build/ts/services/users/extra.test.yaml", ".vibranium/build/py/services/users/extra.test.yaml"]
    {
        let go = overlay(&[(".vibranium/build/go/services/users/extra.test.yaml", EXTRA_TEST), (other, EXTRA_TEST)]);
        let compiled = engine.compile(&go).unwrap();
        let codes: Vec<String> = compiled.report.diagnostics.iter().map(|found| found.code.to_string()).collect();
        assert!(codes.contains(&"V2001".to_owned()) && compiled.program.is_none(), "go and {other}: {codes:?}");
    }
}

#[test]
fn a_compile_is_equal_only_to_itself() {
    let engine = engine(FakeVcs::default());
    let first = engine.compile(&overlay(&[(EXTRA, EXTRA_TEST)])).unwrap().program.unwrap();
    let again = engine.compile(&overlay(&[(EXTRA, EXTRA_TEST)])).unwrap().program.unwrap();
    assert_eq!(first, first.clone(), "a clone shares the program");
    assert_ne!(first, again, "another compile is another program");
}

#[test]
fn export_gives_each_overlay_file_in_the_house_style() {
    let engine = engine(FakeVcs::default());
    let json = r#"{"tests": [{"id": "getsExtra", "call": "users#list"}]}"#;
    let files = overlay(&[
        (EXTRA, json),
        ("services/users/more.test.yaml", "tests:\n    -   id: getsMore\n        call: users#list\n"),
    ]);
    let program = engine.compile(&files).unwrap().program.unwrap();
    let exported = engine.export(&program).unwrap().files;
    assert_eq!(
        exported.keys().collect::<Vec<_>>(),
        ["services/users/extra.test.yaml", "services/users/more.test.yaml"]
    );
    assert_eq!(exported[EXTRA], EXTRA_TEST, "JSON comes out as block YAML");
    assert_eq!(exported["services/users/more.test.yaml"], "tests:\n  - id: getsMore\n    call: users#list\n");
    let built = engine.compile(&overlay(&[(BUILT, json)])).unwrap().program.unwrap();
    assert_eq!(engine.export(&built).unwrap().files, overlay(&[(BUILT, EXTRA_TEST)]), "a built path exports as given");
}

#[tokio::test]
async fn a_run_of_a_program_runs_the_overlay_not_the_files_on_disk() {
    let engine: Engine =
        builder(FakeVcs::default()).transport(Arc::new(FakeTransport::new(|_, _| Ok(status(200))))).build().unwrap();
    let program = engine.compile(&overlay(&[(EXTRA, EXTRA_TEST)])).unwrap().program;
    assert!(program.is_some());
    let on_disk = ran(&engine, None).await;
    assert!(!on_disk.iter().any(|label| label == "users.extra#getsExtra"), "{on_disk:?}");
    let compiled = ran(&engine, program).await;
    assert!(compiled.iter().any(|label| label == "users.extra#getsExtra"), "{compiled:?}");
}

/// The labels of the tests a run of `program` finished.
/// A compile cache that cannot be read, so every compile has a notice.
struct Unreadable;

impl CompileCacheStore for Unreadable {
    fn load(&self) -> Result<Option<Vec<u8>>, CompileCacheError> {
        Err(CompileCacheError::Read { location: "cache".to_owned(), reason: "no disk".to_owned() })
    }

    fn save(&self, _bytes: &[u8]) -> Result<(), CompileCacheError> {
        Ok(())
    }
}

#[tokio::test]
async fn a_run_of_a_program_reports_the_notices_of_its_compile() {
    let transport = Arc::new(FakeTransport::new(|_, _| Ok(status(200))));
    let engine: Engine =
        builder(FakeVcs::default()).transport(transport).compile_cache(Arc::new(Unreadable)).build().unwrap();
    let compiled = engine.compile(&overlay(&[(EXTRA, EXTRA_TEST)])).unwrap();
    let notice = "the compile cache was not used: ";
    assert!(compiled.report.notices.iter().any(|said| said.starts_with(notice)), "{:?}", compiled.report.notices);
    let request = RunRequest { program: compiled.program, unrecorded: true, ..RunRequest::default() };
    let report = engine.run(&request, interrupts().1).await.unwrap();
    assert!(report.notices.iter().any(|said| said.starts_with(notice)), "{:?}", report.notices);
}

async fn ran(engine: &Engine, program: Option<crate::CompiledProgram>) -> Vec<String> {
    let (sender, mut feed) = mpsc::channel(1_024);
    let request = RunRequest { program, unrecorded: true, watch: Some(RunWatch::new(sender)), ..RunRequest::default() };
    let run = tokio::time::timeout(Duration::from_secs(10), engine.run(&request, interrupts().1));
    let (report, labels) = tokio::join!(run, async {
        let Some(RunFeed::Started(names)) = feed.recv().await else { panic!("the feed starts with the names") };
        let mut labels = Vec::new();
        while let Some(next) = feed.recv().await {
            match next {
                RunFeed::Event(Sequenced { event: Event::TestFinished { result }, .. }) => {
                    labels.push(names.instance(&result));
                }
                RunFeed::Done(_) => break,
                _ => {}
            }
        }
        labels
    });
    assert_eq!(report.unwrap().unwrap().exit, 0, "{labels:?}");
    labels
}

#[test]
fn an_error_only_a_check_finds_keeps_the_program_as_a_run_would_and_is_still_reported() {
    let config = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\nschedules:\n  - id: nightly\n    cron: \"0 2 * * *\"\n    selectors: [nope.nope]\n";
    let api = "baseUrl: ${var.baseUrl}\napis:\n  - id: list\n    path: /users\n";
    let files = [("vibranium.config.yaml", config.as_bytes()), ("services/users/users.api.yaml", api.as_bytes())];
    let sources: Arc<dyn SourceProvider> = Arc::new(MemorySources::new(&files));
    let engine = builder(FakeVcs::default()).sources(sources).build().unwrap();
    let compiled = engine.compile(&overlay(&[(EXTRA, EXTRA_TEST)])).unwrap();
    let found = compiled.report.diagnostics.iter().find(|found| found.code == Code::V2003);
    assert_eq!(found.map(|found| found.severity), Some(Severity::Error), "{:?}", compiled.report.diagnostics);
    assert!(compiled.program.is_some(), "the schedule's error is the check's, not the compile's");
}

#[tokio::test]
async fn a_run_of_a_program_gives_each_environment_notice_once() {
    let transport = Arc::new(FakeTransport::new(|_, _| Ok(status(200))));
    let environment = Arc::new(MemoryEnvironment::new(&[("VC_DEFAULTS_RETRY_ATTEMPTS", "1")]));
    let engine: Engine = builder(FakeVcs::default()).transport(transport).environment(environment).build().unwrap();
    let compiled = engine.compile(&overlay(&[(EXTRA, EXTRA_TEST)])).unwrap();
    let request = RunRequest { program: compiled.program, unrecorded: true, ..RunRequest::default() };
    let report = engine.run(&request, interrupts().1).await.unwrap();
    let named = report.notices.iter().filter(|said| said.contains("VC_DEFAULTS_RETRY_ATTEMPTS")).count();
    assert_eq!(named, 1, "{:?}", report.notices);
}
