use serde_json::{Value, json};

use super::{operation, resolve};

fn spec() -> Value {
    json!({
        "openapi": "3.1.0",
        "paths": {
            "/users/{id}": {
                "parameters": [
                    {"in": "header", "name": "x-tenant", "required": true},
                    {"in": "query", "name": "view", "required": true}
                ],
                "get": {
                    "operationId": "getUser",
                    "parameters": [
                        {"in": "query", "name": "view", "required": false},
                        {"$ref": "#/components/parameters/Fields"},
                        {"in": "path", "name": "id", "required": true}
                    ],
                    "responses": {
                        "404": {"description": "none"},
                        "200": {"content": {"application/json": {"example": {"id": "u-1"}}}}
                    }
                },
                "put": {
                    "operationId": "putUser",
                    "requestBody": {"content": {"application/json": {"schema": {"type": "object"}}}},
                    "responses": {"default": {"$ref": "#/components/responses/User"}}
                }
            },
            "/users": {
                "post": {
                    "operationId": "createUser",
                    "requestBody": {"$ref": "#/components/requestBodies/NewUser"},
                    "responses": {"201": {"content": {"application/json": {
                        "examples": {"one": {"value": {"id": 7}}, "two": {"value": {"id": 8}}}
                    }}}}
                },
                "get": {"operationId": "listUsers", "responses": {"200": {"content": {"text/plain": {}}}}}
            }
        },
        "components": components()
    })
}

fn components() -> Value {
    json!({
        "parameters": {"Fields": {"in": "query", "name": "fields", "required": true}},
        "requestBodies": {"NewUser": {"required": true, "content": {"application/json": {"schema": {"required": ["name"]}}}}},
        "responses": {"User": {"content": {"application/json": {
            "schema": {"$ref": "#/components/schemas/User"}
        }}}},
        "schemas": {"User": {"type": "object", "example": {"id": "from-schema"}}}
    })
}

#[test]
fn an_operation_is_found_by_its_operation_id_in_any_path() {
    let doc = spec();
    assert!(operation(&doc, "createUser").is_some());
    assert!(operation(&doc, "getUser").is_some());
    assert!(operation(&doc, "nope").is_none());
}

#[test]
fn the_example_is_the_success_responses_example_then_its_first_examples_value_then_its_schemas() {
    let doc = spec();
    assert_eq!(operation(&doc, "getUser").unwrap().example(), Some(json!({"id": "u-1"})));
    assert_eq!(operation(&doc, "createUser").unwrap().example(), Some(json!({"id": 7})));
    let put = operation(&doc, "putUser").unwrap();
    assert_eq!(put.response_schema(), Some(&json!({"$ref": "#/components/schemas/User"})));
    assert_eq!(operation(&doc, "listUsers").unwrap().example(), None);
}

#[test]
fn a_schema_example_is_read_through_its_ref() {
    let doc = spec();
    let schema = operation(&doc, "putUser").unwrap().response_schema().unwrap();
    assert_eq!(resolve(&doc, schema).get("example"), Some(&json!({"id": "from-schema"})));
}

#[test]
fn the_request_pointer_names_the_json_schema_inline_or_through_a_ref() {
    let doc = spec();
    let put = operation(&doc, "putUser").unwrap().request_pointer().unwrap();
    assert_eq!(put, "/paths/~1users~1{id}/put/requestBody/content/application~1json/schema");
    assert_eq!(doc.pointer(&put), Some(&json!({"type": "object"})));
    let post = operation(&doc, "createUser").unwrap().request_pointer();
    assert_eq!(post.as_deref(), Some("/components/requestBodies/NewUser/content/application~1json/schema"));
    assert_eq!(operation(&doc, "getUser").unwrap().request_pointer(), None);
}

#[test]
fn required_parameters_are_query_and_header_ones_with_the_operations_winning() {
    let doc = spec();
    let required = operation(&doc, "getUser").unwrap().required();
    let pairs =
        |list: &[(&str, &str)]| list.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect::<Vec<_>>();
    assert_eq!(required, pairs(&[("query", "fields"), ("header", "x-tenant")]));
}

#[test]
fn a_request_body_is_required_only_when_it_says_so_through_a_ref_or_inline() {
    let doc = spec();
    let required = ["createUser", "putUser", "getUser"].map(|id| operation(&doc, id).unwrap().body_required());
    assert_eq!(required, [true, false, false]);
}

#[test]
fn parameters_are_told_apart_by_place_and_only_header_names_ignore_case() {
    let doc = json!({"paths": {"/a": {
        "parameters": [
            {"in": "header", "name": "x-tenant", "required": true},
            {"in": "query", "name": "Page", "required": true},
            {"in": "query", "name": "id", "required": true}
        ],
        "get": {"operationId": "a", "parameters": [
            {"in": "header", "name": "X-Tenant", "required": false},
            {"in": "query", "name": "page", "required": true},
            {"in": "header", "name": "id", "required": true}
        ]}
    }}});
    let required = operation(&doc, "a").unwrap().required();
    let found: Vec<(&str, &str)> = required.iter().map(|(place, name)| (place.as_str(), name.as_str())).collect();
    assert_eq!(found, [("query", "page"), ("header", "id"), ("query", "Page"), ("query", "id")]);
}
