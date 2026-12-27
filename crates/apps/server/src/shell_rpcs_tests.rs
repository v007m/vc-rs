use std::sync::Arc;

use tokio::sync::mpsc;
use vc_contracts::engine::v1 as wire;

use super::{RecentProject, ShellAction, ShellRequest, request_shell, view_allowed};
use crate::Code;
use crate::engine_api::EngineApi;
use crate::engine_fixture::project;
use crate::project_rpcs::get_project;

fn ask(action: wire::ShellAction, recent: Option<u32>, then_view: Option<&str>) -> wire::RequestShellRequest {
    wire::RequestShellRequest { action: action.into(), recent, then_view: then_view.map(str::to_owned) }
}

fn desktop(capacity: usize) -> (tempfile::TempDir, Arc<EngineApi>, mpsc::Receiver<ShellRequest>) {
    let (dir, api) = project();
    let (sender, receiver) = mpsc::channel(capacity);
    let recent = vec![RecentProject::new("shop".into(), "~/src/shop".into())];
    let api = Arc::into_inner(api).unwrap().shell_requests(sender).recent(recent);
    (dir, Arc::new(api), receiver)
}

#[tokio::test]
async fn a_request_goes_one_way_to_the_shell() {
    let (_dir, api, mut shell) = desktop(4);
    let view = "/client?import=scratchpad&only=github%23listRepos";
    request_shell(api.clone(), ask(wire::ShellAction::OpenProject, None, Some(view))).await.unwrap();
    request_shell(api.clone(), ask(wire::ShellAction::OpenRecent, Some(0), None)).await.unwrap();
    request_shell(api, ask(wire::ShellAction::OpenScratchpad, None, None)).await.unwrap();
    let first = shell.recv().await.unwrap();
    assert_eq!((first.action, first.then_view.as_deref()), (ShellAction::OpenProject, Some(view)));
    assert_eq!(shell.recv().await.unwrap().action, ShellAction::OpenRecent(0));
    assert_eq!(shell.recv().await.unwrap().action, ShellAction::OpenScratchpad);
}

#[tokio::test]
async fn bad_requests_are_refused_before_the_shell_sees_them() {
    let (_dir, api, mut shell) = desktop(4);
    for bad in [
        ask(wire::ShellAction::Unspecified, None, None),
        ask(wire::ShellAction::OpenRecent, None, None),
        ask(wire::ShellAction::OpenRecent, Some(1), None),
        ask(wire::ShellAction::NewProject, Some(0), None),
        ask(wire::ShellAction::OpenProject, None, Some("/etc/passwd")),
        ask(wire::ShellAction::OpenProject, None, Some("https://example.com/client")),
    ] {
        let refused = request_shell(api.clone(), bad.clone()).await.unwrap_err();
        assert_eq!(refused.code, Code::InvalidArgument, "{bad:?}");
    }
    assert!(shell.try_recv().is_err());
}

#[tokio::test]
async fn a_busy_shell_is_resource_exhausted_and_no_shell_is_unimplemented() {
    let (_dir, api, _shell) = desktop(1);
    request_shell(api.clone(), ask(wire::ShellAction::NewProject, None, None)).await.unwrap();
    let busy = request_shell(api, ask(wire::ShellAction::NewProject, None, None)).await.unwrap_err();
    assert_eq!(busy.code, Code::ResourceExhausted);
    let (_dir, browser) = project();
    let none = request_shell(browser, ask(wire::ShellAction::OpenProject, None, None)).await.unwrap_err();
    assert_eq!(none.code, Code::Unimplemented);
}

#[tokio::test]
async fn get_project_says_where_the_page_runs_and_lists_recent_projects() {
    let (_dir, api, _shell) = desktop(1);
    let found = get_project(api, wire::GetProjectRequest::default()).await.unwrap();
    assert_eq!((found.shell(), found.scratchpad), (wire::Shell::Desktop, false));
    assert_eq!(found.recent, [wire::RecentProject { name: "shop".into(), path: "~/src/shop".into() }]);
    let (_dir, browser) = project();
    let found = get_project(browser, wire::GetProjectRequest::default()).await.unwrap();
    assert_eq!((found.shell(), found.recent.len()), (wire::Shell::Browser, 0));
}

#[test]
fn a_view_stays_inside_the_uis_spaces() {
    for good in ["/client", "/tests/flows", "/runs/12", "/client?import=scratchpad&only=a.b%23c", "/settings/user"] {
        assert!(view_allowed(good), "{good}");
    }
    for bad in ["client", "/", "/admin", "//evil.com", "/client/../x", "/client\\x", "/tests/a:b", "/client x", ""] {
        assert!(!view_allowed(bad), "{bad}");
    }
    assert!(!view_allowed(&format!("/client?{}", "a".repeat(520))));
}

#[test]
fn a_view_path_never_holds_a_percent_escape_though_its_query_may() {
    let escaped = [
        "/client/%2e%2e/admin",
        "/client/%2E%2E/admin",
        "/client/%2e%2E/x",
        "/client%2fadmin",
        "/client/%2F",
        "/client/%",
    ];
    for bad in escaped {
        assert!(!view_allowed(bad), "{bad}");
    }
    for good in ["/client?only=a.b%23c", "/tests/flows#%2e"] {
        assert!(view_allowed(good), "{good}");
    }
}
