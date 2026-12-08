//! Every answer of every `vc guide` lesson does what its step says against the live demo
//! (D988, D1037): each lesson is walked in a project of its own, from the base project, writing
//! each step's files and then its answer. After each step `vc check` exits 0, or 2 naming the
//! code the step wants; each command the step has the learner type exits 0, 1 or 3, as a run
//! may fail or breach a threshold on purpose; and `vc run` passes or fails each test the step
//! names.

use std::net::{Ipv4Addr, SocketAddr};

use vc_tui::{Answer, find, lessons};

use crate::{Project, said};

/// Where the lessons expect the demo service.
const DEMO: &str = "localhost:7421";

/// Walks the lesson `id` against the demo service on a socket of its own.
async fn walk(id: &str) {
    let listener = tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let server = tokio::spawn(async move { axum::serve(listener, vc_demo::router()).await });
    let lessons = lessons().unwrap();
    let lesson = find(&lessons, id).unwrap();
    let project = Project::new(&[]);
    for (at, answer) in vc_tui::answers(&lesson).unwrap().iter().enumerate() {
        for (path, text) in &answer.files {
            project.write(path, &text.replace(DEMO, &address));
        }
        holds(&project, answer, &format!("{id} step {}", at + 1));
    }
    server.abort();
}

/// Asserts what `vc` says of `project` once `answer` is written.
fn holds(project: &Project, answer: &Answer, place: &str) {
    let check = project.vc(&["check"]).output().unwrap();
    let wanted = if answer.diagnostic.is_some() { 2 } else { 0 };
    assert_eq!(check.status.code(), Some(wanted), "{place}: vc check: {}", said(&check));
    let named = answer.diagnostic.as_deref().is_none_or(|code| said(&check).contains(code));
    assert!(named, "{place}: vc check names {:?}: {}", answer.diagnostic, said(&check));
    for words in &answer.commands {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let output = project.vc(&words).output().unwrap();
        let code = output.status.code();
        assert!(matches!(code, Some(0 | 1 | 3)), "{place}: vc {}: {code:?} {}", words.join(" "), said(&output));
    }
    let runs = answer.passes.iter().map(|test| (test, 0)).chain(answer.fails.iter().map(|test| (test, 1)));
    for (test, wanted) in runs {
        let run = project.vc(&["run", test]).output().unwrap();
        assert_eq!(run.status.code(), Some(wanted), "{place}: vc run {test}: {}", said(&run));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn first_test_answers_hold() {
    walk("first-test").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn matchers_answers_hold() {
    walk("matchers").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn chaining_answers_hold() {
    walk("chaining").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn vars_answers_hold() {
    walk("vars").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn data_driven_answers_hold() {
    walk("data-driven").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn lifecycle_answers_hold() {
    walk("lifecycle").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_answers_hold() {
    walk("auth").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn contract_answers_hold() {
    walk("contract").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn break_fix_answers_hold() {
    walk("break-fix").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn load_answers_hold() {
    walk("load").await;
}
