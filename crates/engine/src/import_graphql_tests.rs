use vc_model::HttpResponse;
use vc_testkit::status;

use crate::import_sample::{engine, file, refusal};
use crate::{CheckRequest, ImportRequest};

const CONFIG: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";
const SDL: &str = include_str!("../../apps/demo/specs/schema.graphql");
const AT: &str = "specs/schema.graphql";
const URL: &str = "http://localhost:7421/graphql/schema.graphql";

/// What `vc import graphql specs/schema.graphql --id accounts` writes to
/// `services/accounts/accounts.api.yaml`, after its header.
const WRITTEN: &str = r#"type: graphql
baseUrl: ${var.accountsUrl}
graphql:
  schema:
    $file: schema.graphql

apis:
  - id: user
    name: User
    vars:
      userId: "1"
    graphql:
      document: |
        query User($id: ID!) {
          user(id: $id) {
            id
            name
            email
            role
            secretNote
          }
        }
      variables:
        id: ${var.userId}
  - id: users
    name: Users
    vars:
      limit: 1
    graphql:
      document: |
        query Users($limit: Int) {
          users(limit: $limit) {
            id
            name
            email
            role
            secretNote
          }
        }
      variables:
        limit: ${var.limit}
  - id: createUser
    name: Create user
    vars:
      email: ""
      name: ""
      role: ""
    graphql:
      document: |
        mutation CreateUser($name: String, $email: String!, $role: String) {
          createUser(name: $name, email: $email, role: $role) {
            id
            name
            email
            role
            secretNote
          }
        }
      variables:
        email: ${var.email}
        name: ${var.name}
        role: ${var.role}
"#;

fn request(source: &str) -> ImportRequest {
    let file_id = Some("accounts".to_owned());
    ImportRequest { kind: "graphql".to_owned(), source: source.to_owned(), file_id, ..ImportRequest::default() }
}

fn served(body: &str) -> HttpResponse {
    let mut response = status(200);
    response.body = body.to_owned().into();
    response
}

#[tokio::test]
async fn a_schema_becomes_an_api_file_beside_its_copy_that_checks_clean() {
    let changes = engine(&[("vibranium.config.yaml", CONFIG), (AT, SDL)], vec![]).import(&request(AT)).await.unwrap();
    let paths: Vec<&str> = changes.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        ["services/accounts/accounts.api.yaml", "services/accounts/schema.graphql", "vibranium.config.yaml"]
    );
    let api = file(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.starts_with("# ") && api.ends_with(WRITTEN), "{api}");
    assert_eq!(file(&changes, "services/accounts/schema.graphql"), SDL);
    assert!(file(&changes, "vibranium.config.yaml").contains("accountsUrl: http://localhost\n"));
    assert_eq!(changes.titles[0], format!("Import 3 apis from {AT}"));
    let note = format!("{AT}: the schema names no server; set `accountsUrl` in the config to its origin");
    assert!(changes.titles.contains(&note), "{:?}", changes.titles);
    let written: Vec<(&str, &str)> =
        changes.files.iter().map(|file| (file.path.as_str(), file.after.as_str())).collect();
    let report = engine(&[written.as_slice(), &[(AT, SDL)]].concat(), vec![]).check(&CheckRequest::default()).unwrap();
    let found: Vec<String> =
        report.diagnostics.iter().map(|found| format!("{:?}: {}", found.code, found.message)).collect();
    assert_eq!(found, Vec::<String>::new());
}

#[tokio::test]
async fn an_introspection_result_from_a_url_is_copied_as_json_with_the_url_origin() {
    let introspected = vc_parser::parse_schema(SDL).unwrap().introspection().unwrap();
    let engine = engine(&[("vibranium.config.yaml", CONFIG)], vec![served(&introspected)]);
    let changes = engine.import(&request("http://localhost:7421/graphql/schema.json")).await.unwrap();
    let api = file(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.contains("  schema:\n    $file: schema.json\n"), "{api}");
    assert_eq!(file(&changes, "services/accounts/schema.json"), introspected);
    assert!(file(&changes, "vibranium.config.yaml").contains("accountsUrl: http://localhost:7421\n"));
}

#[tokio::test]
async fn sdl_from_a_url_is_read_as_sdl() {
    let engine = engine(&[("vibranium.config.yaml", CONFIG)], vec![served(SDL)]);
    let changes = engine.import(&request(URL)).await.unwrap();
    assert_eq!(file(&changes, "services/accounts/schema.graphql"), SDL);
    assert!(changes.titles.iter().all(|title| !title.contains("names no server")), "{:?}", changes.titles);
}

#[tokio::test]
async fn a_file_at_the_schema_path_is_never_overwritten() {
    let kept = "type Query { kept: Int }\n";
    let files = [("vibranium.config.yaml", CONFIG), (AT, SDL), ("services/accounts/schema.graphql", kept)];
    let (reason, help) = refusal(engine(&files, vec![]).import(&request(AT)).await);
    assert_eq!(reason, "`services/accounts/schema.graphql` exists");
    assert_eq!(help, "import under another `--id`, or move that file away first");
}

#[tokio::test]
async fn what_is_not_a_schema_is_refused() {
    let files = [("vibranium.config.yaml", CONFIG), ("specs/bad.graphql", "query { user { id } }\n")];
    let (reason, _) = refusal(engine(&files, vec![]).import(&request("specs/bad.graphql")).await);
    let why = "a schema document must not contain an operation definition";
    assert_eq!(reason, format!("cannot read specs/bad.graphql: it is not a GraphQL schema: {why}"));
}

#[tokio::test]
async fn a_user_and_password_in_the_source_are_never_shown() {
    let at = "http://ada:pw@localhost:7421/graphql/schema.graphql";
    let engine = engine(&[("vibranium.config.yaml", CONFIG)], vec![served(SDL)]);
    let changes = engine.import(&request(at)).await.unwrap();
    assert_eq!(changes.titles[0], "Import 3 apis from http://***@localhost:7421/graphql/schema.graphql");
    assert!(changes.titles.iter().all(|title| !title.contains("pw")), "{:?}", changes.titles);
    let engine = engine_with_answers(vec![served("query { user { id } }")]);
    let (reason, help) = refusal(engine.import(&request(at)).await);
    assert!(reason.starts_with("cannot read http://***@localhost:7421/"), "{reason}");
    assert!(!format!("{reason}{help}").contains("pw"), "{reason}");
    let unserved = ImportRequest { kind: "openapi".to_owned(), ..request("https://ada:pw@specs.test/users.yaml") };
    let (reason, _) = refusal(engine_with_answers(vec![status(404)]).import(&unserved).await);
    assert_eq!(reason, "cannot fetch https://***@specs.test/users.yaml: the server answered 404 Not Found");
    assert_eq!(request(at).shown_source(), "http://***@localhost:7421/graphql/schema.graphql");
}

#[tokio::test]
async fn an_argument_nested_in_nine_wrappers_is_declared_whole() {
    let sdl = "type Query {\n  find(keys: [[[[ID!]!]!]!]!): Int\n}\n";
    let files = [("vibranium.config.yaml", CONFIG), (AT, sdl)];
    let changes = engine(&files, vec![]).import(&request(AT)).await.unwrap();
    let api = file(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.contains("query Find($keys: [[[[ID!]!]!]!]!) {\n          find(keys: $keys)\n"), "{api}");
}

fn engine_with_answers(answers: Vec<HttpResponse>) -> crate::Engine {
    engine(&[("vibranium.config.yaml", CONFIG)], answers)
}
