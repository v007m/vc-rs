use vc_diagnostics::Code;

use crate::CheckRequest;
use crate::mock_fixture::{CONFIG, engine};

const USERS: &str = r"baseUrl: ${var.baseUrl}
vars: {userId: 1}
apis:
  - id: getUser
    path: /users/${var.userId}
";

/// The V2324 findings and V1 syntax errors of a project with `recordings`, each with the text
/// it underlines and the file it is in.
fn findings(recordings: &[(&str, &str)]) -> Vec<(Code, String, String)> {
    let mut files = vec![CONFIG, ("services/users/users.api.yaml", USERS.as_bytes())];
    files.extend(recordings.iter().map(|(path, text)| (*path, text.as_bytes())));
    let report = engine(&files).check(&CheckRequest::default()).unwrap();
    let ours = report.diagnostics.iter().filter(|found| found.code == Code::V2324 || found.code.number() < 2000);
    let shown = ours.map(|found| {
        let file = report.files.get(found.primary.span.file).unwrap();
        let span = &file.text[found.primary.span.start.offset..found.primary.span.end.offset];
        (found.code, span.to_owned(), file.path.as_str().to_owned())
    });
    shown.collect()
}

#[test]
fn a_recording_of_known_apis_has_no_findings_and_is_not_counted() {
    let local = "responses:\n  - api: getUser\n    method: GET\n    path: /users/1\n    status: 200\n";
    let full = "responses:\n  - api: users#getUser\n    method: GET\n    path: /users/1\n    status: 200\n";
    assert_eq!(findings(&[("mocks/users.yaml", local)]), []);
    assert_eq!(findings(&[("mocks/users.yaml", full)]), []);
    let project = [CONFIG, ("services/users/users.api.yaml", USERS.as_bytes())];
    let recorded = [CONFIG, project[1], ("mocks/users.yaml", local.as_bytes())];
    let checked = |files: &[(&str, &[u8])]| engine(files).check(&CheckRequest::default()).unwrap().checked;
    assert_eq!(checked(&recorded), checked(&project));
}

#[test]
fn an_api_the_file_lacks_is_v2324_at_its_name() {
    let text = "responses:\n  - api: fetchUser\n    method: GET\n    path: /users/1\n    status: 200\n  - api: orders#getUser\n    method: GET\n    path: /users/1\n    status: 200\n";
    assert_eq!(
        findings(&[("mocks/users.yaml", text)]),
        [
            (Code::V2324, "fetchUser".to_owned(), "mocks/users.yaml".to_owned()),
            (Code::V2324, "orders#getUser".to_owned(), "mocks/users.yaml".to_owned()),
        ]
    );
}

#[test]
fn a_recording_for_a_file_the_project_lacks_is_one_v2324() {
    let text = "responses:\n  - api: getOrder\n    method: GET\n    path: /orders/1\n    status: 200\n";
    let found = findings(&[("mocks/orders.yaml", text)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].2.as_str()), (Code::V2324, "mocks/orders.yaml"));
}

#[test]
fn a_recording_that_is_not_yaml_keeps_its_syntax_error() {
    let found = findings(&[("mocks/users.yaml", "responses: [\n")]);
    assert!(
        !found.is_empty() && found.iter().all(|(code, _, path)| code.number() < 2000 && path == "mocks/users.yaml"),
        "{found:?}"
    );
}

#[test]
fn files_outside_mocks_or_in_deeper_folders_are_not_recordings() {
    let text = "responses:\n  - api: nope\n    method: GET\n    path: /\n    status: 200\n";
    assert_eq!(
        findings(&[("mocks/old/users.yaml", text), ("fixtures/users.yaml", text), ("mocks/users.json", text)]),
        []
    );
}
