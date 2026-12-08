//! `POST /graphql` and `GET /graphql/schema.graphql` (D349): a small GraphQL endpoint over the
//! users store of [`crate::users`]. The query `user(id)` and `users(limit)` read it, the mutation
//! `createUser` adds to it, and a user's `secretNote` is never readable: it errors `FORBIDDEN`
//! and answers `null`. A document the demo cannot run (a syntax error, an unknown field, a
//! missing argument) is `400` with `errors`; an error while running one is `200` with `data` and
//! `errors`, as GraphQL servers answer. The schema is [`SCHEMA`]; [`crate::graphql_parse`] reads
//! the documents.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Map, Value, json};

use crate::graphql_parse::{Argument, Field, Input, Kind, Operation, parse};
use crate::users::Users;

/// The schema, as SDL.
pub const SCHEMA: &str = include_str!("../specs/schema.graphql");

const BAD_REQUEST: &str = "BAD_REQUEST";
const PARSE_FAILED: &str = "GRAPHQL_PARSE_FAILED";
const VALIDATION_FAILED: &str = "GRAPHQL_VALIDATION_FAILED";
const BAD_USER_INPUT: &str = "BAD_USER_INPUT";
const FORBIDDEN: &str = "FORBIDDEN";

/// How a `User` field is answered.
#[derive(Clone, Copy)]
enum Leaf {
    /// The user's own value, `null` when it has none.
    Stored,
    /// Never readable: a `FORBIDDEN` error, and `null`.
    Secret,
    Typename,
}

/// The fields of `User`.
const USER_FIELDS: [(&str, Leaf); 6] = [
    ("id", Leaf::Stored),
    ("name", Leaf::Stored),
    ("email", Leaf::Stored),
    ("role", Leaf::Stored),
    ("secretNote", Leaf::Secret),
    ("__typename", Leaf::Typename),
];

#[derive(Clone, Copy)]
enum Scalar {
    Id,
    Int,
    Text,
}

struct Arg {
    name: &'static str,
    scalar: Scalar,
    required: bool,
}

#[derive(Clone, Copy)]
enum Resolve {
    User,
    Users,
    CreateUser,
}

/// A field of `Query` or `Mutation`.
struct Root {
    name: &'static str,
    args: &'static [Arg],
    resolve: Resolve,
}

const fn arg(name: &'static str, scalar: Scalar, required: bool) -> Arg {
    Arg { name, scalar, required }
}

const QUERY: &[Root] = &[
    Root { name: "user", args: &[arg("id", Scalar::Id, true)], resolve: Resolve::User },
    Root { name: "users", args: &[arg("limit", Scalar::Int, false)], resolve: Resolve::Users },
];

const MUTATION: &[Root] = &[Root {
    name: "createUser",
    args: &[arg("name", Scalar::Text, false), arg("email", Scalar::Text, true), arg("role", Scalar::Text, false)],
    resolve: Resolve::CreateUser,
}];

/// The routes, over the store `/users` uses too.
pub fn routes(users: Users) -> Router {
    Router::new().route("/graphql", post(run)).route("/graphql/schema.graphql", get(schema)).with_state(users)
}

async fn schema() -> Response {
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], SCHEMA).into_response()
}

/// A document the demo refuses before running any of it.
struct Failure {
    code: &'static str,
    message: String,
}

impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }

    /// The failure, as of `field`.
    fn on(self, field: &str) -> Self {
        Self { message: format!("Field \"{field}\": {}", self.message), ..self }
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let body = json!({"errors": [error(self.code, &self.message, Vec::new())]});
        (StatusCode::BAD_REQUEST, Json(body)).into_response()
    }
}

/// An entry of `errors`; its `path` is left out when empty.
fn error(code: &str, message: &str, path: Vec<Value>) -> Value {
    let mut entry = json!({"message": message, "extensions": {"code": code}});
    if !path.is_empty() {
        entry["path"] = Value::Array(path);
    }
    entry
}

async fn run(State(users): State<Users>, body: Bytes) -> Result<Json<Value>, Failure> {
    let request = read(&body)?;
    let operations = parse(&request.query).map_err(|reason| Failure::new(PARSE_FAILED, reason))?;
    let operation = pick(operations, request.operation_name.as_deref())?;
    let values = variables_of(&operation, &request.variables)?;
    let calls = prepare(&operation, &values)?;
    Ok(Json(execute(&users, calls).await))
}

struct Request {
    query: String,
    variables: Map<String, Value>,
    operation_name: Option<String>,
}

fn read(body: &Bytes) -> Result<Request, Failure> {
    let Ok(Value::Object(mut body)) = serde_json::from_slice(body) else {
        return Err(Failure::new(BAD_REQUEST, "the body is a JSON object with a `query`"));
    };
    let Some(Value::String(query)) = body.remove("query") else {
        return Err(Failure::new(BAD_REQUEST, "`query` is required, and is text"));
    };
    let variables = match body.remove("variables") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(variables)) => variables,
        Some(_) => return Err(Failure::new(BAD_REQUEST, "`variables` is a JSON object")),
    };
    let operation_name = match body.remove("operationName") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name),
        Some(_) => return Err(Failure::new(BAD_REQUEST, "`operationName` is text")),
    };
    Ok(Request { query, variables, operation_name })
}

/// The operation to run: the one named, else the only one.
fn pick(operations: Vec<Operation>, wanted: Option<&str>) -> Result<Operation, Failure> {
    let refused = |message: String| Failure::new(VALIDATION_FAILED, message);
    match (wanted, operations.len()) {
        (Some(name), _) => operations
            .into_iter()
            .find(|operation| operation.name.as_deref() == Some(name))
            .ok_or_else(|| refused(format!("Unknown operation named \"{name}\"."))),
        (None, 1) => operations.into_iter().next().ok_or_else(|| refused("The document has no operation.".to_owned())),
        (None, _) => Err(refused("Must provide an operation name when the document has several.".to_owned())),
    }
}

/// The values of the operation's variables: the one sent, else its default.
fn variables_of(operation: &Operation, sent: &Map<String, Value>) -> Result<Map<String, Value>, Failure> {
    let mut values = Map::new();
    for (name, declared) in &operation.variables {
        match sent.get(name).filter(|value| !value.is_null()).or(declared.default.as_ref()) {
            Some(value) => drop(values.insert(name.clone(), value.clone())),
            None if declared.required => {
                let missing = format!("Variable \"${name}\" is required, but it was not provided.");
                return Err(Failure::new(BAD_USER_INPUT, missing));
            }
            None => {}
        }
    }
    Ok(values)
}

/// A root field that is ready to run: checked against the schema, with its arguments read.
struct Call<'a> {
    root: &'static Root,
    field: &'a Field,
    args: Map<String, Value>,
}

fn prepare<'a>(operation: &'a Operation, variables: &Map<String, Value>) -> Result<Vec<Call<'a>>, Failure> {
    let (type_name, roots): (&str, &'static [Root]) = match operation.kind {
        Kind::Query => ("Query", QUERY),
        Kind::Mutation => ("Mutation", MUTATION),
    };
    let ready = |field: &'a Field| -> Result<Call<'a>, Failure> {
        let unknown = || {
            let message = format!("Cannot query field \"{}\" on type \"{type_name}\".", field.name);
            Failure::new(VALIDATION_FAILED, message)
        };
        let root = roots.iter().find(|root| root.name == field.name).ok_or_else(unknown)?;
        check_selection(field)?;
        check_variables(field, operation)?;
        let args = arguments(root, field, variables).map_err(|failure| failure.on(&field.name))?;
        Ok(Call { root, field, args })
    };
    operation.selection.iter().map(ready).collect()
}

/// Every variable the field's arguments use is declared by the operation.
fn check_variables(field: &Field, operation: &Operation) -> Result<(), Failure> {
    let undeclared = field.args.iter().find_map(|argument| match &argument.value {
        Input::Var(name) if !operation.variables.contains_key(name) => Some(name),
        _ => None,
    });
    match undeclared {
        Some(name) => Err(Failure::new(VALIDATION_FAILED, format!("Variable \"${name}\" is not defined."))),
        None => Ok(()),
    }
}

/// A root field returns a `User`: its selection names `User`'s fields, and those take nothing.
fn check_selection(field: &Field) -> Result<(), Failure> {
    let invalid = |message: String| Failure::new(VALIDATION_FAILED, message);
    if field.selection.is_empty() {
        return Err(invalid(format!("Field \"{}\" of type \"User\" must have a selection of subfields.", field.name)));
    }
    for inner in &field.selection {
        if !USER_FIELDS.iter().any(|(name, _)| *name == inner.name) {
            return Err(invalid(format!("Cannot query field \"{}\" on type \"User\".", inner.name)));
        }
        if !inner.args.is_empty() || !inner.selection.is_empty() {
            let message = format!("Field \"{}\" of type \"User\" takes no arguments and has no subfields.", inner.name);
            return Err(invalid(message));
        }
    }
    Ok(())
}

fn arguments(root: &Root, field: &Field, variables: &Map<String, Value>) -> Result<Map<String, Value>, Failure> {
    let known = |name: &str| root.args.iter().any(|arg| arg.name == name);
    if let Some(Argument { name, .. }) = field.args.iter().find(|given| !known(&given.name)) {
        return Err(Failure::new(VALIDATION_FAILED, format!("Unknown argument \"{name}\".")));
    }
    let mut args = Map::new();
    for arg in root.args {
        let given = field.args.iter().find(|given| given.name == arg.name).map(|given| &given.value);
        if let Some(value) = argument(arg, given, variables)? {
            args.insert(arg.name.to_owned(), value);
        }
    }
    Ok(args)
}

/// The value of `arg`, or none when it is optional and not given (or `null`).
fn argument(arg: &Arg, given: Option<&Input>, variables: &Map<String, Value>) -> Result<Option<Value>, Failure> {
    let value = match given {
        Some(Input::Var(name)) => variables.get(name),
        Some(Input::Const(value)) => Some(value),
        None => None,
    };
    match value.filter(|value| !value.is_null()) {
        None if arg.required => {
            let message = format!("argument \"{}\" is required, but it was not provided.", arg.name);
            Err(Failure::new(VALIDATION_FAILED, message))
        }
        None => Ok(None),
        Some(value) => coerce(arg.scalar, value).map(Some).ok_or_else(|| {
            Failure::new(BAD_USER_INPUT, format!("argument \"{}\" has a value of the wrong type.", arg.name))
        }),
    }
}

/// `value` as a `scalar`; an `ID` is text, and a whole number is read as its text.
fn coerce(scalar: Scalar, value: &Value) -> Option<Value> {
    match (scalar, value) {
        (Scalar::Id, Value::Number(number)) if number.is_i64() || number.is_u64() => Some(number.to_string().into()),
        (Scalar::Id | Scalar::Text, Value::String(_)) => Some(value.clone()),
        (Scalar::Int, Value::Number(number)) if number.is_u64() => Some(value.clone()),
        _ => None,
    }
}

/// What resolving a field gave: its value, and the errors met on the way.
struct Resolved {
    value: Value,
    errors: Vec<Value>,
}

impl Resolved {
    const fn null() -> Self {
        Self { value: Value::Null, errors: Vec::new() }
    }
}

async fn execute(users: &Users, calls: Vec<Call<'_>>) -> Value {
    let mut data = Map::new();
    let mut errors = Vec::new();
    for call in calls {
        let resolved = match call.root.resolve {
            Resolve::User => resolve_user(users, &call).await,
            Resolve::Users => resolve_users(users, &call).await,
            Resolve::CreateUser => resolve_create(users, &call).await,
        };
        data.insert(call.field.key().to_owned(), resolved.value);
        errors.extend(resolved.errors);
    }
    let mut response = json!({"data": data});
    if !errors.is_empty() {
        response["errors"] = Value::Array(errors);
    }
    response
}

async fn resolve_user(users: &Users, call: &Call<'_>) -> Resolved {
    let id = call.args.get("id").and_then(Value::as_str);
    let id = id.and_then(|id| id.parse::<u64>().ok().filter(|number| number.to_string() == id));
    let found = match id {
        Some(id) => users.find(id).await,
        None => None,
    };
    found.map_or_else(Resolved::null, |user| project(&user, &call.field.selection, &[Value::from(call.field.key())]))
}

async fn resolve_users(users: &Users, call: &Call<'_>) -> Resolved {
    let limit = call.args.get("limit").and_then(Value::as_u64).and_then(|limit| usize::try_from(limit).ok());
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for (index, user) in users.all(limit).await.iter().enumerate() {
        let projected = project(user, &call.field.selection, &[Value::from(call.field.key()), Value::from(index)]);
        items.push(projected.value);
        errors.extend(projected.errors);
    }
    Resolved { value: Value::Array(items), errors }
}

async fn resolve_create(users: &Users, call: &Call<'_>) -> Resolved {
    let path = vec![call.field.key().into()];
    match users.create(call.args.clone()).await {
        Ok(user) => project(&user, &call.field.selection, &path),
        Err(reason) => Resolved { value: Value::Null, errors: vec![error(BAD_USER_INPUT, &reason, path)] },
    }
}

/// The selected fields of `user`, with `path` leading to it for the errors.
fn project(user: &Map<String, Value>, selection: &[Field], path: &[Value]) -> Resolved {
    let mut object = Map::new();
    let mut errors = Vec::new();
    for field in selection {
        let leaf = USER_FIELDS.iter().find(|(name, _)| *name == field.name).map(|(_, leaf)| *leaf);
        let value = match leaf {
            Some(Leaf::Secret) => {
                let at = [path, &[Value::from(field.key())]].concat();
                errors.push(error(FORBIDDEN, "Reading secretNote is not allowed.", at));
                Value::Null
            }
            Some(Leaf::Typename) => "User".into(),
            Some(Leaf::Stored) | None => user.get(&field.name).cloned().unwrap_or(Value::Null),
        };
        object.insert(field.key().to_owned(), value);
    }
    Resolved { value: Value::Object(object), errors }
}

#[cfg(test)]
#[path = "graphql_tests.rs"]
mod tests;
