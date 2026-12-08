//! The `graphql` block of a `graphql` api (D852): the old `body: {query, …}` is read as it and
//! warns with V1019, and `vc check --fix` writes `graphql: {document, …}` so the project checks clean.

use crate::{Project, checks_clean, said};

const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n",
);

/// A block-style body, a flow-style one, and a body that already says `graphql`.
const GRAPH: (&str, &str) = (
    "services/graph/graph.api.yaml",
    concat!(
        "type: graphql\nbaseUrl: ${var.baseUrl}\napis:\n",
        "  - id: me\n    body:\n      query: 'query Me { me { id } }'\n      operationName: Me\n",
        "  - id: you\n    body: {query: 'query You($id: ID!) { you(id: $id) { id } }', variables: {id: '1'}}\n",
        "  - id: them\n    graphql:\n      document: 'query Them { them { id } }'\n",
    ),
);

const JSON_GRAPH: (&str, &str) = (
    "services/json/json.api.json",
    r#"{"type": "graphql", "baseUrl": "${var.baseUrl}", "apis": [{"id": "me", "body": {"query": "query Me { me { id } }"}}]}"#,
);

#[test]
fn the_old_body_is_an_error_and_check_fails() {
    let project = Project::new(&[CONFIG, GRAPH]);
    let output = project.vc(&["check"]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(2), "an old spelling is an error\n{shown}");
    assert_eq!(shown.matches("V1019").count(), 2, "one per old body\n{shown}");
    assert!(shown.contains("written under `graphql`"), "{shown}");
}

#[test]
fn fix_moves_the_body_into_graphql_and_renames_query_to_document() {
    let project = Project::new(&[CONFIG, GRAPH]);
    project.vc(&["check", "--fix", "--yes"]).assert().code(0);
    let graph = project.read(GRAPH.0);
    assert!(
        graph.contains("    graphql:\n      document: 'query Me { me { id } }'\n      operationName: Me\n"),
        "{graph}"
    );
    assert!(graph.contains("graphql: {document: 'query You($id: ID!)"), "{graph}");
    assert!(!graph.contains("body") && !graph.contains("query:"), "{graph}");
    checks_clean(&project);
}

#[test]
fn a_json_api_file_is_an_error_and_its_keys_are_renamed_by_fix() {
    let project = Project::new(&[CONFIG, JSON_GRAPH]);
    let output = project.vc(&["check"]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(shown.contains("V1019"), "{shown}");
    project.vc(&["check", "--fix", "--yes"]).assert().code(0);
    let json = project.read(JSON_GRAPH.0);
    assert!(json.contains(r#""graphql": {"document":"#) && !json.contains("body"), "{json}");
    checks_clean(&project);
}
