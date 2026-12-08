use serde_json::json;

use super::{Input, Kind, Operation, parse};

fn only(source: &str) -> Operation {
    let mut operations = parse(source).unwrap();
    assert_eq!(operations.len(), 1);
    operations.remove(0)
}

fn refused(source: &str) -> String {
    parse(source).err().unwrap()
}

#[test]
fn a_shorthand_query_is_an_unnamed_query() {
    let operation = only("{ user(id: 1) { id } }");
    assert!(operation.kind == Kind::Query && operation.name.is_none());
    assert_eq!(operation.selection[0].name, "user");
    assert_eq!(operation.selection[0].selection[0].name, "id");
}

#[test]
fn a_named_mutation_and_several_operations_are_read() {
    let operations =
        parse("mutation Make { createUser(email: \"a@b.c\") { id } } query Look { users { id } }").unwrap();
    let described: Vec<_> =
        operations.iter().map(|operation| (operation.kind == Kind::Mutation, operation.name.clone())).collect();
    assert_eq!(described, [(true, Some("Make".to_owned())), (false, Some("Look".to_owned()))]);
}

#[test]
fn variables_know_whether_they_are_required_and_their_defaults() {
    let operation =
        only("query Q($id: ID!, $limit: Int = 3, $tags: [String!]!, $loose: String, $kept: ID! = 7) { users { id } }");
    let required = |name: &str| operation.variables[name].required;
    assert_eq!(
        [required("id"), required("limit"), required("tags"), required("loose"), required("kept")],
        [true, false, true, false, false]
    );
    assert_eq!(operation.variables["limit"].default, Some(json!(3)));
    assert_eq!(operation.variables["loose"].default, None);
}

#[test]
fn aliases_name_the_key_an_answer_goes_under() {
    let operation = only("{ first: user(id: 1) { who: name id } }");
    let field = &operation.selection[0];
    assert_eq!((field.key(), field.name.as_str()), ("first", "user"));
    assert_eq!((field.selection[0].key(), field.selection[1].key()), ("who", "id"));
}

#[test]
fn arguments_are_variables_or_values_of_every_kind() {
    let operation = only(
        "{ f(a: $v, b: 12, c: -1.5, d: \"x\\ny\\u0041\", e: true, g: false, h: null, i: ADMIN, j: [1, 2], k: {m: 1, n: [\"p\"]}) }",
    );
    let args = &operation.selection[0].args;
    let value = |name: &str| args.iter().find(|found| found.name == name).unwrap().value.clone();
    assert!(value("a") == Input::Var("v".to_owned()));
    let expected = [
        ("b", json!(12)),
        ("c", json!(-1.5)),
        ("d", json!("x\nyA")),
        ("e", json!(true)),
        ("g", json!(false)),
        ("h", json!(null)),
        ("i", json!("ADMIN")),
        ("j", json!([1, 2])),
        ("k", json!({"m": 1, "n": ["p"]})),
    ];
    for (name, wanted) in expected {
        assert!(value(name) == Input::Const(wanted), "{name}");
    }
}

#[test]
fn commas_comments_and_white_space_are_ignored() {
    let operation = only("# lead\n{ users(limit: 1,) # trailing\n { id,, name } }\n");
    assert_eq!(operation.selection[0].selection.len(), 2);
}

#[test]
fn what_the_demo_does_not_run_is_refused_in_words() {
    assert!(refused("subscription { users { id } }").contains("no subscriptions"));
    assert!(refused("{ users { ...Parts } }").contains("no fragments or directives"));
    assert!(refused("fragment Parts on User { id }").contains("found `fragment`"));
    assert!(refused("{ users @skip(if: true) { id } }").contains("no fragments or directives"));
    assert!(refused("{ f(a: \"\"\"block\"\"\") }").contains("no block strings"));
}

#[test]
fn a_document_that_does_not_parse_says_what_it_found() {
    assert!(refused("").contains("no operation"));
    assert!(refused("{ }").contains("at least one field"));
    assert!(refused("{ users { id }").contains("end of the document"));
    assert!(refused("{ users(limit: ) { id } }").contains("expected a value, found `)`"));
    assert!(refused("{ f(a: \"open) }").contains("not closed"));
    assert!(refused("{ f(a: \"\\q\") }").contains("escape"));
    assert!(refused("{ f(a: \"\\u00zz\") }").contains("escape"));
    assert!(refused("{ f(a: -) }").contains("not a number"));
    assert!(refused("{ f(a: ?) }").contains("unexpected character"));
    assert!(refused("query Q users").contains("expected `{`"));
}

#[test]
fn a_variable_inside_a_list_is_refused() {
    assert!(refused("{ f(a: [$v]) }").contains("expected a value, found `$`"));
}

#[test]
fn a_document_nested_too_deep_is_refused_not_overflowed() {
    let deep = format!("{}id{}", "{ a ".repeat(40), "}".repeat(40));
    assert!(refused(&deep).contains("levels deep"));
    let list = format!("{{ f(a: {}1{}) }}", "[".repeat(40), "]".repeat(40));
    assert!(refused(&list).contains("levels deep"));
}
