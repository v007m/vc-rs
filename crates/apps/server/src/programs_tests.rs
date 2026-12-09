use std::collections::BTreeMap;

use tokio::runtime::Handle;
use vc_engine::CompiledProgram;

use super::{Held, MOST_PINNED, Programs};
use crate::Code;
use crate::engine_fixture::project;

/// A program compiled from the fixture project with one more test.
async fn compiled() -> (tempfile::TempDir, CompiledProgram) {
    let (dir, api) = project();
    let overlay: BTreeMap<String, String> =
        [("services/users/extra.test.yaml".to_owned(), "tests:\n  - id: getsExtra\n    call: users#list\n".to_owned())]
            .into();
    let compiled = api.blocking(move |engine| engine.compile(&overlay)).await.unwrap();
    (dir, compiled.program.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_program_is_found_by_its_handle_until_the_next_unpinned_compile_replaces_it() {
    let (_dir, program) = compiled().await;
    let programs = Programs::spawn(&Handle::current());
    let first = programs.keep(program.clone(), false).await.unwrap();
    assert_eq!(first, "p1");
    assert_eq!(programs.find(&first).await.unwrap(), program);
    let second = programs.keep(program.clone(), false).await.unwrap();
    assert_eq!(second, "p2", "handles are never reused");
    let gone = programs.find(&first).await.unwrap_err();
    assert_eq!(
        (gone.code, gone.message.as_str()),
        (Code::NotFound, "this session holds no program `p1`; compile it again")
    );
    assert!(programs.find(&second).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pinned_program_stays_until_it_is_released() {
    let (_dir, program) = compiled().await;
    let programs = Programs::spawn(&Handle::current());
    let pinned = programs.keep(program.clone(), true).await.unwrap();
    let later = programs.keep(program.clone(), false).await.unwrap();
    let _latest = programs.keep(program.clone(), false).await.unwrap();
    assert!(programs.find(&pinned).await.is_ok(), "a later compile keeps a pinned program");
    assert_eq!(programs.find(&later).await.unwrap_err().code, Code::NotFound, "but replaces one not pinned");
    programs.release(&pinned).await.unwrap();
    assert_eq!(programs.find(&pinned).await.unwrap_err().code, Code::NotFound);
    let again = programs.release(&pinned).await.unwrap_err();
    assert_eq!(again.code, Code::NotFound, "a released handle is unknown");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_handle_is_named_back_only_when_it_is_shaped_like_one() {
    let programs = Programs::spawn(&Handle::current());
    for (handle, named) in
        [("p7", true), ("p", false), ("x1", false), ("p1x", false), ("sk-live-abcdef0123456789", false)]
    {
        let error = programs.find(handle).await.unwrap_err();
        assert_eq!(error.code, Code::NotFound);
        assert_eq!(error.message.contains(&format!("`{handle}`")), named, "{handle}: {}", error.message);
    }
    let long = format!("p{}", "9".repeat(40));
    assert!(!programs.release(&long).await.unwrap_err().message.contains(&long), "a long handle is not echoed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_pins_at_most_its_limit_and_then_keeps_unpinned_ones() {
    let (_dir, program) = compiled().await;
    let mut held = Held::default();
    for _ in 0..MOST_PINNED {
        assert!(held.keep(program.clone(), true).is_some());
    }
    assert_eq!(held.keep(program.clone(), true), None, "one past the limit is refused");
    assert!(held.keep(program.clone(), false).is_some(), "an unpinned compile still gets a handle");
    let programs = Programs::spawn(&Handle::current());
    for _ in 0..MOST_PINNED {
        programs.keep(program.clone(), true).await.unwrap();
    }
    let refused = programs.keep(program, true).await.unwrap_err();
    assert_eq!(refused.code, Code::ResourceExhausted, "{}", refused.message);
}

#[test]
fn once_the_runtime_stops_the_programs_are_unavailable() {
    let stopped = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let programs = Programs::spawn(stopped.handle());
    drop(stopped);
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let error = runtime.block_on(programs.find("p1")).unwrap_err();
    assert_eq!(error.code, Code::Unavailable);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pinned_compile_over_the_limit_leaves_the_unpinned_program_in_place() {
    let (_dir, program) = compiled().await;
    let mut held = Held::default();
    for _ in 0..MOST_PINNED {
        assert!(held.keep(program.clone(), true).is_some());
    }
    let unpinned = held.keep(program.clone(), false).unwrap();
    assert_eq!(held.keep(program.clone(), true), None);
    assert!(held.find(&unpinned).is_some(), "a refused compile drops nothing");
    assert!(held.keep(program, false).is_some());
    assert!(held.find(&unpinned).is_none(), "a kept compile replaces the unpinned one");
}
