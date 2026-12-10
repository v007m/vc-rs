//! The users calls `/rpc` (D1140) and `/trpc` (D1141) share, over the store of [`crate::users`]:
//! read one user, list them, and create one as `POST /users` does. The input is checked here, so
//! both routes take and refuse the same things; each words the refusal its own way.

use serde_json::{Map, Value};

use crate::users::{Users, plain_number};

/// A users call.
#[derive(Clone, Copy)]
pub enum Call {
    /// `{id}`: the user, the ID as text or a number.
    Get,
    /// `{limit?}`, or no input: the users in ID order, or the first `limit`.
    List,
    /// `{name?, email, role?}`: the user added, checked as `POST /users` checks it.
    Create,
}

/// Why a call answered no value.
pub enum Fault {
    /// The input is not one the call takes, or not a valid user; why, in words.
    Invalid(String),
    /// No user has the ID asked for, as it was sent.
    Missing(Value),
}

/// Runs `call` with `input` (none when it was not sent).
pub async fn run(users: &Users, call: Call, input: Option<Value>) -> Result<Value, Fault> {
    match call {
        Call::Get => get(users, input).await,
        Call::List => list(users, input).await,
        Call::Create => create(users, input).await,
    }
}

fn invalid(reason: &str) -> Fault {
    Fault::Invalid(reason.to_owned())
}

async fn get(users: &Users, input: Option<Value>) -> Result<Value, Fault> {
    let Some(Value::Object(mut input)) = input else {
        return Err(invalid("the input is a JSON object with an `id`"));
    };
    let id = input.remove("id").unwrap_or(Value::Null);
    let number = match &id {
        Value::String(text) => plain_number(text),
        Value::Number(number) => number.as_u64(),
        _ => return Err(invalid("`id` is text or a number")),
    };
    let found = match number {
        Some(number) => users.find(number).await,
        None => None,
    };
    found.map(Value::Object).ok_or(Fault::Missing(id))
}

async fn list(users: &Users, input: Option<Value>) -> Result<Value, Fault> {
    let limit = match input {
        None | Some(Value::Null) => None,
        Some(Value::Object(input)) => limit_of(&input)?,
        Some(_) => return Err(invalid("the input is a JSON object, with an optional `limit`")),
    };
    Ok(Value::Array(users.all(limit).await.into_iter().map(Value::Object).collect()))
}

/// The `limit` of a list call, when it is given (and not `null`).
fn limit_of(input: &Map<String, Value>) -> Result<Option<usize>, Fault> {
    match input.get("limit") {
        None | Some(Value::Null) => Ok(None),
        Some(limit) => limit
            .as_u64()
            .map(|limit| Some(usize::try_from(limit).unwrap_or(usize::MAX)))
            .ok_or_else(|| invalid("`limit` is a whole number, 0 or more")),
    }
}

async fn create(users: &Users, input: Option<Value>) -> Result<Value, Fault> {
    let Some(Value::Object(user)) = input else {
        return Err(invalid("the input is a JSON object with an `email`"));
    };
    users.create(user).await.map(Value::Object).map_err(Fault::Invalid)
}
