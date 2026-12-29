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
    $file: accounts.schema.graphql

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
    graphql:
      document: |
        query Users {
          users {
            id
            name
            email
            role
            secretNote
          }
        }
  - id: createUser
    name: Create user
    vars:
      email: ""
    graphql:
      document: |
        mutation CreateUser($email: String!) {
          createUser(email: $email) {
            id
            name
            email
            role
            secretNote
          }
        }
      variables:
        email: ${var.email}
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
        ["services/accounts/accounts.api.yaml", "services/accounts/accounts.schema.graphql", "vibranium.config.yaml"]
    );
    let api = file(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.starts_with("# ") && api.ends_with(WRITTEN), "{api}");
    assert_eq!(file(&changes, "services/accounts/accounts.schema.graphql"), SDL);
    assert!(file(&changes, "vibranium.config.yaml").contains("accountsUrl: http://localhost\n"));
    assert_eq!(changes.titles[0], format!("Import 3 apis from {AT}"));
    let note = format!("{AT}: the schema names no server; set `accountsUrl` in the config to its origin");
    let optional = |args: &str| {
        format!("its optional arguments are left out: {args}; add one to the document and `variables` to send it")
    };
    let users = format!("query users: {}", optional("`limit`"));
    let create = format!("mutation createUser: {}", optional("`name`, `role`"));
    assert_eq!(changes.titles[1..], [note, users, create], "{:?}", changes.titles);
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
    assert!(api.contains("  schema:\n    $file: accounts.schema.json\n"), "{api}");
    assert_eq!(file(&changes, "services/accounts/accounts.schema.json"), introspected);
    assert!(file(&changes, "vibranium.config.yaml").contains("accountsUrl: http://localhost:7421\n"));
}

#[tokio::test]
async fn sdl_from_a_url_is_read_as_sdl() {
    let engine = engine(&[("vibranium.config.yaml", CONFIG)], vec![served(SDL)]);
    let changes = engine.import(&request(URL)).await.unwrap();
    assert_eq!(file(&changes, "services/accounts/accounts.schema.graphql"), SDL);
    assert!(changes.titles.iter().all(|title| !title.contains("names no server")), "{:?}", changes.titles);
}

#[tokio::test]
async fn a_file_at_the_schema_path_is_never_overwritten() {
    let kept = "type Query { kept: Int }\n";
    let files = [("vibranium.config.yaml", CONFIG), (AT, SDL), ("services/accounts/accounts.schema.graphql", kept)];
    let (reason, help) = refusal(engine(&files, vec![]).import(&request(AT)).await);
    assert_eq!(reason, "`services/accounts/accounts.schema.graphql` exists and holds another file");
    assert_eq!(help, "move that file away, or import under an `--id` whose last word differs");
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

/// A schema whose mutation takes the argument `arg`.
fn registering(arg: &str) -> String {
    format!("type Query {{\n  ping: Int\n}}\n\ntype Mutation {{\n  register({arg}: String!): Boolean\n}}\n")
}

#[tokio::test]
async fn the_base_url_var_is_the_configs_and_no_argument_takes_its_name() {
    let sdl = registering("refundsUrl");
    let id = Some("payments.refunds".to_owned());
    let request = ImportRequest { file_id: id, ..request(AT) };
    let changes = engine(&[("vibranium.config.yaml", CONFIG), (AT, &sdl)], vec![]).import(&request).await.unwrap();
    assert!(file(&changes, "vibranium.config.yaml").contains("refundsUrl: http://localhost\n"));
    let note = format!("{AT}: the schema names no server; set `refundsUrl` in the config to its origin");
    assert_eq!(changes.titles[1], note);
    let api = file(&changes, "services/payments/refunds.api.yaml");
    assert!(api.contains("baseUrl: ${var.refundsUrl}\n"), "{api}");
    assert!(api.contains("      refundsUrl2: \"\"\n") && api.contains("refundsUrl: ${var.refundsUrl2}\n"), "{api}");
}

#[tokio::test]
async fn an_argument_never_takes_the_name_of_a_reused_base_url_var() {
    let config = format!("{CONFIG}vars:\n  usersUrl: http://localhost:7421\n");
    let engine = engine(&[("vibranium.config.yaml", &config)], vec![served(&registering("usersUrl"))]);
    let changes = engine.import(&request(URL)).await.unwrap();
    let api = file(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.contains("baseUrl: ${var.usersUrl}\n"), "{api}");
    assert!(api.contains("      usersUrl2: \"\"\n") && api.contains("usersUrl: ${var.usersUrl2}\n"), "{api}");
    assert!(changes.titles.iter().all(|title| !title.contains("names no server")), "{:?}", changes.titles);
}

#[tokio::test]
async fn a_schema_saved_at_its_path_after_the_draft_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("vibranium.config.yaml"), CONFIG).unwrap();
    std::fs::create_dir_all(dir.path().join("specs")).unwrap();
    std::fs::write(dir.path().join(AT), SDL).unwrap();
    let folder = std::sync::Arc::new(vc_adapter_system::FsSources::new(dir.path()).unwrap());
    let engine = crate::sample::builder(vc_testkit::FakeVcs::default()).sources(folder.clone()).writer(folder);
    let engine = engine.build().unwrap();
    let changes = engine.import(&request(AT)).await.unwrap();
    let saved = dir.path().join("services/accounts/accounts.schema.graphql");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(&saved, "type Query { mine: Int }\n").unwrap();
    assert!(engine.write(&changes).is_err(), "the file saved since the draft is not replaced");
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), "type Query { mine: Int }\n");
    assert!(!dir.path().join("services/accounts/accounts.api.yaml").exists(), "nothing else is written either");
    assert_eq!(std::fs::read_to_string(dir.path().join("vibranium.config.yaml")).unwrap(), CONFIG);
}

#[tokio::test]
async fn two_imports_into_one_folder_each_copy_their_schema_and_share_an_identical_one() {
    let files = [("vibranium.config.yaml", CONFIG), (AT, SDL)];
    let catalog = ImportRequest { file_id: Some("shop.catalog".to_owned()), ..request(AT) };
    let first = engine(&files, vec![]).import(&catalog).await.unwrap();
    let api = file(&first, "services/shop/catalog.api.yaml");
    assert!(api.contains("    $file: catalog.schema.graphql\n"), "{api}");
    let mut written: Vec<(&str, &str)> =
        first.files.iter().map(|file| (file.path.as_str(), file.after.as_str())).collect();
    written.push((AT, SDL));
    let orders = ImportRequest { file_id: Some("shop.orders".to_owned()), ..request(AT) };
    let second = engine(&written, vec![]).import(&orders).await.unwrap();
    assert_eq!(file(&second, "services/shop/orders.schema.graphql"), SDL);
    written.push(("services/shop/refunds.schema.graphql", SDL));
    let refunds = ImportRequest { file_id: Some("shop.refunds".to_owned()), ..request(AT) };
    let third = engine(&written, vec![]).import(&refunds).await.unwrap();
    let paths: Vec<&str> = third.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["services/shop/refunds.api.yaml", "vibranium.config.yaml"], "the identical copy is reused");
    assert!(file(&third, "services/shop/refunds.api.yaml").contains("    $file: refunds.schema.graphql\n"));
}

#[tokio::test]
async fn an_argument_the_config_already_sets_reads_the_configs_var() {
    let config = format!("{CONFIG}vars:\n  tenantId: acme\ndefaults:\n  headers:\n    x-tenant: ${{var.tenantId}}\n");
    let sdl = "type Query {\n  orders(tenantId: ID!, status: String!): Int\n}\n";
    let changes = engine(&[("vibranium.config.yaml", &config), (AT, sdl)], vec![]).import(&request(AT)).await.unwrap();
    let api = file(&changes, "services/accounts/accounts.api.yaml");
    assert!(api.contains("    vars:\n      status: \"\"\n    graphql:"), "only the var the config lacks: {api}");
    assert!(api.contains("        status: ${var.status}\n        tenantId: ${var.tenantId}\n"), "{api}");
}

#[tokio::test]
async fn a_schema_from_a_file_reads_a_base_url_var_a_profile_sets() {
    let config = format!("{CONFIG}    vars:\n      accountsUrl: http://localhost:7421\n");
    let changes = engine(&[("vibranium.config.yaml", &config), (AT, SDL)], vec![]).import(&request(AT)).await.unwrap();
    let paths: Vec<&str> = changes.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["services/accounts/accounts.api.yaml", "services/accounts/accounts.schema.graphql"]);
    assert!(file(&changes, "services/accounts/accounts.api.yaml").contains("baseUrl: ${var.accountsUrl}\n"));
    assert!(changes.titles.iter().all(|title| !title.contains("names no server")), "{:?}", changes.titles);
}

#[tokio::test]
async fn an_introspection_result_the_schema_reader_refuses_is_refused_before_anything_is_drafted() {
    let mut introspected: serde_json::Value =
        serde_json::from_str(&vc_parser::parse_schema(SDL).unwrap().introspection().unwrap()).unwrap();
    let schema = &mut introspected["__schema"];
    schema["subscriptionType"] = serde_json::json!({ "name": "subscription_root" });
    let empty = serde_json::json!({ "kind": "OBJECT", "name": "subscription_root", "fields": [] });
    schema["types"].as_array_mut().unwrap().push(empty);
    let text = introspected.to_string();
    let files = [("vibranium.config.yaml", CONFIG), ("specs/schema.json", text.as_str())];
    let (reason, help) = refusal(engine(&files, vec![]).import(&request("specs/schema.json")).await);
    assert!(reason.starts_with("`specs/schema.json` cannot be copied as the api file's schema: "), "{reason}");
    assert_eq!(help, "fix that in the schema, or save it as SDL (`.graphql`) and import that");
}

fn engine_with_answers(answers: Vec<HttpResponse>) -> crate::Engine {
    engine(&[("vibranium.config.yaml", CONFIG)], answers)
}
