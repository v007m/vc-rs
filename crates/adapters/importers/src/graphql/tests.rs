use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use indexmap::IndexMap;
use serde_json::{Value, json};
use vc_interfaces::{
    DraftOperation, FetchError, ImportDraft, ImportError, ImportNote, ImportOptions, ImportSource, Importer,
    SpecFetcher,
};

use super::GraphqlImporter;
use crate::testing::reason;

/// The accounts schema as an introspection result (`crates/parser/tests/graphql/accounts.graphql`).
const ACCOUNTS: &str = include_str!("../../../../parser/tests/graphql/accounts.json");

/// Decodes JSON, and reads any SDL as `introspected`, counting the reads.
struct Fetcher {
    introspected: Value,
    reads: AtomicUsize,
}

#[async_trait]
impl SpecFetcher for Fetcher {
    async fn fetch(&self, location: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::NotAllowed { location: location.to_owned() })
    }

    fn decode(&self, location: &str, bytes: &[u8]) -> Result<Value, FetchError> {
        let reason = |error: serde_json::Error| error.to_string();
        serde_json::from_slice(bytes)
            .map_err(|error| FetchError::Undecodable { location: location.to_owned(), reason: reason(error) })
    }

    fn introspect(&self, _location: &str, _bytes: &[u8]) -> Result<Value, FetchError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.introspected.clone())
    }
}

fn fetcher(introspected: Value) -> Arc<Fetcher> {
    Arc::new(Fetcher { introspected, reads: AtomicUsize::new(0) })
}

fn opts(file_id: &str) -> ImportOptions {
    ImportOptions { file_id: file_id.to_owned(), ..ImportOptions::default() }
}

async fn read(
    fetcher: Arc<Fetcher>,
    (location, text): (&str, &str),
    opts: &ImportOptions,
) -> Result<ImportDraft, ImportError> {
    let source = ImportSource { location: location.to_owned(), bytes: text.as_bytes().to_vec() };
    GraphqlImporter::new(fetcher).read(&source, opts).await
}

fn op(id: &str, document: &str, vars: &Value, variables: &[(&str, &str)]) -> DraftOperation {
    let vars: IndexMap<String, Value> =
        vars.as_object().map(|vars| vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    let variables = variables.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    DraftOperation { id: id.to_owned(), document: document.to_owned(), vars, variables }
}

/// The note on the optional arguments of the accounts schema's `users`.
const OPTIONAL_USERS: &str =
    "its optional arguments are left out: `limit`, `roles`; add one to the document and `variables` to send it";

const USER: &str = "    id\n    name\n    email\n    role\n    createdAt\n";

fn accounts_operations() -> Vec<DraftOperation> {
    vec![
        op(
            "user",
            &format!("query User($id: ID!) {{\n  user(id: $id) {{\n{USER}  }}\n}}\n"),
            &json!({ "userId": "1" }),
            &[("id", "${var.userId}")],
        ),
        op("users", &format!("query Users {{\n  users {{\n{USER}  }}\n}}\n"), &json!({}), &[]),
        op(
            "search",
            "query Search($text: String!) {\n  search(text: $text) {\n    __typename\n  }\n}\n",
            &json!({ "text": "" }),
            &[("text", "${var.text}")],
        ),
        op(
            "createUser",
            &format!("mutation CreateUser($input: NewUser!) {{\n  createUser(input: $input) {{\n{USER}  }}\n}}\n"),
            &json!({ "input": { "name": "" } }),
            &[("input", "${var.input}")],
        ),
    ]
}

#[tokio::test]
async fn an_introspection_result_drafts_an_api_per_query_and_mutation_field() {
    let draft = read(fetcher(json!(null)), ("specs/accounts.json", ACCOUNTS), &opts("accounts")).await.unwrap();
    let [group] = draft.groups.as_slice() else { panic!("one group: {draft:?}") };
    assert_eq!(group.file_id, "accounts");
    assert_eq!(group.base_url.as_deref(), Some("${var.accountsUrl}"));
    assert_eq!(group.config_vars, IndexMap::from([("accountsUrl".to_owned(), json!("http://localhost"))]));
    let graphql = group.graphql.as_ref().unwrap();
    assert_eq!((graphql.schema_file.as_str(), graphql.schema.as_str()), ("schema.json", ACCOUNTS));
    assert_eq!(graphql.operations, accounts_operations());
    let message = OPTIONAL_USERS.to_owned();
    assert_eq!(draft.notes, [ImportNote { at: "query users".to_owned(), message }]);
}

#[tokio::test]
async fn sdl_is_read_through_the_fetcher_and_a_url_gives_the_origin() {
    let introspected: Value = serde_json::from_str(ACCOUNTS).unwrap();
    let fetcher = fetcher(introspected);
    let url = "http://ada:pw@localhost:7421/graphql/schema.graphql";
    let options = ImportOptions { tests: true, ..opts("accounts") };
    let draft = read(Arc::clone(&fetcher), (url, "type Query { a: Int }"), &options).await.unwrap();
    assert_eq!(fetcher.reads.load(Ordering::SeqCst), 1);
    let group = &draft.groups[0];
    assert_eq!(group.config_vars["accountsUrl"], json!("http://localhost:7421"));
    let graphql = group.graphql.as_ref().unwrap();
    assert_eq!((graphql.schema_file.as_str(), graphql.schema.as_str()), ("schema.graphql", "type Query { a: Int }"));
    let notes: Vec<&str> = draft.notes.iter().map(|note| note.message.as_str()).collect();
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes[0].starts_with("the URL's user and password"), "{notes:?}");
    assert_eq!(notes[1], OPTIONAL_USERS);
    assert_eq!(notes[2], "a GraphQL import drafts no tests; call the apis from a test file");
    assert!(!format!("{draft:?}").contains("pw@"), "the password is never drafted");
}

fn named(kind: &str, name: &str) -> Value {
    json!({ "kind": kind, "name": name, "ofType": null })
}

fn wrapped(kind: &str, inner: Value) -> Value {
    let mut out = json!({ "kind": kind, "name": null });
    out["ofType"] = inner;
    out
}

fn field(name: &str, ty: Value, args: Value) -> Value {
    let mut out = json!({ "name": name });
    out["args"] = args;
    out["type"] = ty;
    out
}

fn object(name: &str, fields: Value) -> Value {
    let mut out = json!({ "kind": "OBJECT", "name": name });
    out["fields"] = fields;
    out
}

/// Orders with a customer with an address: three levels of objects, a field with a required
/// argument, and a subscription.
fn shop() -> Value {
    let required =
        json!([{ "name": "size", "type": wrapped("NON_NULL", named("SCALAR", "Int")), "defaultValue": null }]);
    let defaulted =
        json!([{ "name": "size", "type": wrapped("NON_NULL", named("SCALAR", "Int")), "defaultValue": "2" }]);
    let types = json!([
        object("Query", json!([field("order", named("OBJECT", "Order"), json!([]))])),
        object("Subscription", json!([field("orderPlaced", named("OBJECT", "Order"), json!([]))])),
        object(
            "Order",
            json!([
                field("id", wrapped("NON_NULL", named("SCALAR", "ID")), json!([])),
                field("thumbnail", named("SCALAR", "String"), required),
                field("preview", named("SCALAR", "String"), defaulted),
                field("customer", named("OBJECT", "Customer"), json!([])),
            ])
        ),
        object(
            "Customer",
            json!([
                field("name", named("SCALAR", "String"), json!([])),
                field("address", named("OBJECT", "Address"), json!([])),
            ])
        ),
        object("Address", json!([field("city", named("SCALAR", "String"), json!([]))])),
    ]);
    json!({ "__schema": { "queryType": { "name": "Query" }, "subscriptionType": { "name": "Subscription" }, "types": types } })
}

#[tokio::test]
async fn a_selection_goes_two_levels_deep_and_leaves_out_required_arguments() {
    let draft = read(fetcher(json!(null)), ("shop.json", &shop().to_string()), &opts("shop")).await.unwrap();
    let operations = &draft.groups[0].graphql.as_ref().unwrap().operations;
    let document = "query Order {\n  order {\n    id\n    preview\n    customer {\n      name\n    }\n  }\n}\n";
    assert_eq!(operations, &[op("order", document, &json!({}), &[])]);
    let notes: Vec<(&str, &str)> = draft.notes.iter().map(|note| (note.at.as_str(), note.message.as_str())).collect();
    assert_eq!(notes, [("subscription orderPlaced", "not drafted: vc sends queries and mutations over HTTP")]);
}

#[tokio::test]
async fn what_is_not_a_schema_with_a_root_field_is_refused() {
    let not_schema = read(fetcher(json!(null)), ("a.json", "{\"data\": {}}"), &opts("a")).await;
    assert_eq!(reason(not_schema), "it is not an introspection result: no `__schema` with `types`");
    let empty = json!({ "__schema": { "queryType": { "name": "Query" }, "types": [object("Query", json!([]))] } });
    let rootless = read(fetcher(json!(null)), ("a.json", &empty.to_string()), &opts("a")).await;
    assert_eq!(reason(rootless), "it defines no `Query` or `Mutation` field");
    let filtered = ImportOptions { only: vec!["user".to_owned()], ..opts("a") };
    let refused = read(fetcher(json!(null)), ("a.json", ACCOUNTS), &filtered).await;
    assert_eq!(reason(refused), "a GraphQL import takes no `--include` or `--operation`: it drafts every root field");
    let undecodable = read(fetcher(json!(null)), ("a.json", "{ nope"), &opts("a")).await;
    assert!(matches!(undecodable, Err(ImportError::Fetch(FetchError::Undecodable { .. }))), "{undecodable:?}");
}

#[tokio::test]
async fn a_name_that_is_not_a_graphql_name_is_left_out() {
    let types = json!([object(
        "Query",
        json!([
            field("ok", named("SCALAR", "Int"), json!([])),
            field("bad\nkey: 1", named("SCALAR", "Int"), json!([])),
            field("worse", named("SCALAR", "Int"), json!([{ "name": "a b", "type": named("SCALAR", "Int") }])),
        ])
    )]);
    let schema = json!({ "__schema": { "queryType": { "name": "Query" }, "types": types } });
    let draft = read(fetcher(json!(null)), ("a.json", &schema.to_string()), &opts("a")).await.unwrap();
    let operations = &draft.groups[0].graphql.as_ref().unwrap().operations;
    let documents: Vec<&str> = operations.iter().map(|drafted| drafted.document.as_str()).collect();
    assert_eq!(documents, ["query Ok {\n  ok\n}\n", "query Worse {\n  worse\n}\n"]);
}

#[tokio::test]
async fn two_arguments_that_name_one_var_get_a_var_each() {
    let arg = |name: &str, ty: Value| json!({ "name": name, "type": ty });
    let args = json!([
        arg("id", wrapped("NON_NULL", named("SCALAR", "ID"))),
        arg("userId", wrapped("NON_NULL", named("SCALAR", "Int"))),
        arg("first_name", wrapped("NON_NULL", named("SCALAR", "String"))),
        arg("firstName", wrapped("NON_NULL", named("SCALAR", "Boolean"))),
    ]);
    let types = json!([object("Query", json!([field("user", named("SCALAR", "Int"), args)]))]);
    let schema = json!({ "__schema": { "queryType": { "name": "Query" }, "types": types } });
    let draft = read(fetcher(json!(null)), ("a.json", &schema.to_string()), &opts("a")).await.unwrap();
    let drafted = &draft.groups[0].graphql.as_ref().unwrap().operations[0];
    let vars: Vec<(&str, &Value)> = drafted.vars.iter().map(|(name, value)| (name.as_str(), value)).collect();
    assert_eq!(
        vars,
        [("userId", &json!("1")), ("userId2", &json!(1)), ("firstName", &json!("")), ("firstName2", &json!(true))]
    );
    let variables: Vec<(&str, &str)> =
        drafted.variables.iter().map(|(arg, template)| (arg.as_str(), template.as_str())).collect();
    assert_eq!(
        variables,
        [
            ("id", "${var.userId}"),
            ("userId", "${var.userId2}"),
            ("first_name", "${var.firstName}"),
            ("firstName", "${var.firstName2}")
        ]
    );
}

#[tokio::test]
async fn a_placeholder_field_or_argument_named_underscore_gets_a_usable_name() {
    let arg = json!([{ "name": "_", "type": wrapped("NON_NULL", named("SCALAR", "Int")) }]);
    let types = json!([
        object(
            "Query",
            json!([field("find", named("SCALAR", "Int"), arg), field("_", named("SCALAR", "Int"), json!([]))])
        ),
        object("Mutation", json!([field("_", named("SCALAR", "Boolean"), json!([]))])),
    ]);
    let roots = json!({ "queryType": { "name": "Query" }, "mutationType": { "name": "Mutation" }, "types": types });
    let draft = read(fetcher(json!(null)), ("a.json", &json!({ "__schema": roots }).to_string()), &opts("a")).await;
    let operations = draft.unwrap().groups.remove(0).graphql.unwrap().operations;
    let ids: Vec<&str> = operations.iter().map(|drafted| drafted.id.as_str()).collect();
    assert_eq!(ids, ["find", "query", "mutation"]);
    assert_eq!(operations[0].vars.keys().collect::<Vec<_>>(), ["findArg"]);
    assert_eq!(operations[0].variables["_"], "${var.findArg}");
    assert_eq!(operations[2].document, "mutation _ {\n  _\n}\n");
}

#[tokio::test]
async fn a_field_whose_type_or_required_argument_cannot_be_read_is_left_out_with_a_note() {
    let unreadable = (0..17).fold(named("SCALAR", "ID"), |inner, _| wrapped("LIST", inner));
    let arg = |name: &str, ty: &Value, default: Value| json!({ "name": name, "type": ty, "defaultValue": default });
    let lost = json!([arg("keys", &unreadable, json!(null))]);
    let kept = json!([arg("keys", &unreadable, json!("[]")), arg("a b", &named("SCALAR", "Int"), json!(null))]);
    let required = json!([arg("a b", &wrapped("NON_NULL", named("SCALAR", "Int")), json!(null))]);
    let types = json!([
        object(
            "Query",
            json!([
                field("find", named("SCALAR", "Int"), lost),
                field("all", unreadable.clone(), json!([])),
                field("item", named("OBJECT", "Item"), json!([])),
            ])
        ),
        object(
            "Item",
            json!([
                field("id", named("SCALAR", "ID"), json!([])),
                field("tagged", named("SCALAR", "Int"), required),
                field("kept", named("SCALAR", "Int"), kept),
                field("lost", unreadable, json!([])),
            ])
        ),
    ]);
    let schema = json!({ "__schema": { "queryType": { "name": "Query" }, "types": types } });
    let draft = read(fetcher(json!(null)), ("a.json", &schema.to_string()), &opts("a")).await.unwrap();
    let operations = &draft.groups[0].graphql.as_ref().unwrap().operations;
    let document = "query Item {\n  item {\n    id\n    kept\n  }\n}\n";
    assert_eq!(operations, &[op("item", document, &json!({}), &[])]);
    let notes: Vec<(&str, &str)> = draft.notes.iter().map(|note| (note.at.as_str(), note.message.as_str())).collect();
    let drafted = "not drafted: the type of the field or of an argument it needs could not be read";
    let selected = "not selected: the type of the field or of an argument it needs could not be read";
    assert_eq!(
        notes,
        [("query find", drafted), ("query all", drafted), ("Item.tagged", selected), ("Item.lost", selected)]
    );
}

#[tokio::test]
async fn an_introspection_result_with_a_byte_order_mark_is_read_as_json() {
    let fetcher = fetcher(json!(null));
    let text = format!("\u{feff}{ACCOUNTS}");
    let draft = read(Arc::clone(&fetcher), ("specs/accounts.json", &text), &opts("accounts")).await.unwrap();
    assert_eq!(fetcher.reads.load(Ordering::SeqCst), 0, "it is not read as SDL");
    let graphql = draft.groups[0].graphql.as_ref().unwrap();
    assert_eq!((graphql.schema_file.as_str(), graphql.schema.as_str()), ("schema.json", ACCOUNTS));
    assert_eq!(graphql.operations, accounts_operations());
}

#[tokio::test]
async fn a_filter_input_fills_only_its_required_fields() {
    let input = |name: &str, fields: Value| json!({ "kind": "INPUT_OBJECT", "name": name, "inputFields": fields });
    let item = |name: &str, ty: Value| json!({ "name": name, "type": ty, "defaultValue": null });
    let list = |inner: &str| wrapped("LIST", wrapped("NON_NULL", named("INPUT_OBJECT", inner)));
    let comparison = json!([item("_eq", named("SCALAR", "Int")), item("_in", wrapped("LIST", named("SCALAR", "Int")))]);
    let filter = json!([
        item("_and", list("users_bool_exp")),
        item("_or", list("users_bool_exp")),
        item("_not", named("INPUT_OBJECT", "users_bool_exp")),
        item("id", named("INPUT_OBJECT", "Int_comparison_exp")),
        item("tenant", wrapped("NON_NULL", named("SCALAR", "ID"))),
    ]);
    let args = json!([
        item("where", wrapped("NON_NULL", named("INPUT_OBJECT", "users_bool_exp"))),
        item("limit", named("SCALAR", "Int")),
        { "name": "offset", "type": wrapped("NON_NULL", named("SCALAR", "Int")), "defaultValue": "0" },
    ]);
    let types = json!([
        object("Query", json!([field("users", named("SCALAR", "Int"), args)])),
        input("users_bool_exp", filter),
        input("Int_comparison_exp", comparison),
    ]);
    let schema = json!({ "__schema": { "queryType": { "name": "Query" }, "types": types } });
    let draft = read(fetcher(json!(null)), ("a.json", &schema.to_string()), &opts("a")).await.unwrap();
    let document = "query Users($where: users_bool_exp!) {\n  users(where: $where)\n}\n";
    let wanted = op("users", document, &json!({ "where": { "tenant": "1" } }), &[("where", "${var.where}")]);
    assert_eq!(draft.groups[0].graphql.as_ref().unwrap().operations, [wanted]);
    let message =
        "its optional arguments are left out: `limit`, `offset`; add one to the document and `variables` to send it";
    assert_eq!(draft.notes, [ImportNote { at: "query users".to_owned(), message: message.to_owned() }]);
}
