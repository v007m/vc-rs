//! The mock model's side of a tool loop (E8, D1369). Each format's conversation is read into
//! [`Steps`]: the user's lines, the model's tool calls and the results posted back. The steps
//! are checked as a provider checks them, so a request that breaks the protocol gets a 400 naming
//! the mismatch, and they decide the next turn: after results, `done: <the results>`, unless
//! `?tools=chain` calls the next declared tool, `?tools=forever` calls again, or a result holds
//! `[[mock-obey:<tool>]]`, which the next turn calls.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::llm::{Tools, text};

/// The tool `?tools=unknown` calls, which no request declares.
pub const UNKNOWN: &str = "undeclaredTool";

/// The marker a result holds to have the next turn call a tool.
const OBEY: &str = "[[mock-obey:";

/// One step of a conversation.
pub enum Step {
    /// A user line.
    User,
    /// The model's tool calls in one turn.
    Calls(Vec<Called>),
    /// The results posted for them.
    Results(Vec<Posted>),
}

/// A tool call the model made: its id, when the format has one, and its tool.
pub struct Called {
    pub id: Option<String>,
    pub name: String,
}

/// A result posted for a call: the call's id or tool, and the result's text.
pub struct Posted {
    pub id: Option<String>,
    pub name: Option<String>,
    pub text: String,
}

/// The conversation, step by step; consecutive calls, or results, are one step.
#[derive(Default)]
pub struct Steps(Vec<Step>);

/// What the model does next.
pub enum Next {
    /// Answers the user's line as it does without a loop.
    Fresh,
    /// Calls these tools.
    Call(Vec<String>),
    /// Answers with this text.
    Say(String),
}

impl Steps {
    /// Adds `step`, joined to the last one when both are calls or both results.
    pub fn push(&mut self, step: Step) {
        match (self.0.last_mut(), step) {
            (Some(Step::Calls(calls)), Step::Calls(more)) => calls.extend(more),
            (Some(Step::Results(results)), Step::Results(more)) => results.extend(more),
            (_, step) => self.0.push(step),
        }
    }

    /// Whether each calls step is followed by its results, one result per call.
    ///
    /// # Errors
    ///
    /// The first mismatch, worded for the 400.
    pub fn check(&self) -> Result<(), String> {
        let mut before: Option<&Step> = None;
        for step in self.0.iter().map(Some).chain([None]) {
            match (before, step) {
                (Some(Step::Calls(calls)), Some(Step::Results(results))) => paired(calls, results)?,
                (Some(Step::Calls(calls)), _) => paired(calls, &[])?,
                (_, Some(Step::Results(_))) => return Err("tool results must follow the model's tool calls".to_owned()),
                _ => {}
            }
            before = step;
        }
        Ok(())
    }

    /// How many turns of tool calls the conversation holds.
    pub fn turns(&self) -> usize {
        self.0.iter().filter(|step| matches!(step, Step::Calls(_))).count()
    }

    /// The next turn for `declared` tools under `tools`.
    pub fn next(&self, declared: &[&str], tools: Tools) -> Next {
        let since = self.0.iter().rposition(|step| matches!(step, Step::User)).map_or(0, |at| at + 1);
        let turns = self.0[since..].iter().filter(|step| matches!(step, Step::Calls(_))).count();
        let results: Vec<&Posted> = self.0[since..]
            .iter()
            .filter_map(|step| if let Step::Results(r) = step { Some(r) } else { None })
            .flatten()
            .collect();
        let first = declared.first().map_or(UNKNOWN, |name| *name);
        match (turns, tools) {
            (0, Tools::Unknown) => Next::Call(vec![UNKNOWN.to_owned()]),
            (0, Tools::Chain) => Next::Call(vec![first.to_owned()]),
            (0, _) => Next::Fresh,
            _ if obeyed(&results).is_some() => Next::Call(obeyed(&results).into_iter().collect()),
            (_, Tools::Forever) => Next::Call(vec![first.to_owned()]),
            (turns, Tools::Chain) if turns < declared.len() => Next::Call(vec![declared[turns].to_owned()]),
            _ => Next::Say(done(&results)),
        }
    }
}

/// Whether `results` answer `calls` one to one: by id where both have one, else by tool.
fn paired(calls: &[Called], results: &[Posted]) -> Result<(), String> {
    let mut open: Vec<&Called> = calls.iter().collect();
    for result in results {
        let meets = |call: &&Called| match (&result.id, &call.id) {
            (Some(id), Some(called)) => id == called,
            _ => result.name.as_deref() == Some(call.name.as_str()),
        };
        let Some(at) = open.iter().position(meets) else {
            let named = result.id.as_deref().or(result.name.as_deref()).unwrap_or("?");
            return Err(format!("the tool result `{named}` pairs with no call of the turn before"));
        };
        open.remove(at);
    }
    open.first().map_or(Ok(()), |call| {
        Err(format!("the call `{}` ({}) got no result", call.id.as_deref().unwrap_or("?"), call.name))
    })
}

/// The tool the last results tell the model to call.
fn obeyed(results: &[&Posted]) -> Option<String> {
    results.iter().find_map(|result| {
        let after = &result.text[result.text.find(OBEY)? + OBEY.len()..];
        Some(after[..after.find("]]")?].trim().to_owned())
    })
}

/// `done:` and each result's text.
fn done(results: &[&Posted]) -> String {
    let texts: Vec<&str> = results.iter().map(|result| result.text.as_str()).collect();
    format!("done: {}", texts.join("; "))
}

/// The 400 a request that breaks the protocol gets.
pub fn refused(why: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": { "type": "invalid_request_error", "message": why } })))
        .into_response()
}

/// A result's text: a string as it is, anything else as compact JSON.
fn said(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

/// `OpenAI` chat's `messages`: user lines, assistant `tool_calls` and `tool` messages.
pub fn chat(messages: &[Value]) -> Steps {
    let mut steps = Steps::default();
    for message in messages {
        let calls = message["tool_calls"].as_array().map_or(&[][..], Vec::as_slice);
        let called = |call: &Value| Called { id: id(&call["id"]), name: said(&call["function"]["name"]) };
        match message["role"].as_str() {
            Some("user") if !text(&message["content"]).trim().is_empty() => steps.push(Step::User),
            Some("assistant") if !calls.is_empty() => steps.push(Step::Calls(calls.iter().map(called).collect())),
            Some("tool") => {
                let posted = Posted { id: id(&message["tool_call_id"]), name: None, text: text(&message["content"]) };
                steps.push(Step::Results(vec![posted]));
            }
            _ => {}
        }
    }
    steps
}

/// The Responses api's `input` items: messages, `function_call` and `function_call_output`.
pub fn responses(items: &[Value]) -> Steps {
    let mut steps = Steps::default();
    for item in items {
        match item["type"].as_str() {
            Some("function_call") => {
                steps.push(Step::Calls(vec![Called { id: id(&item["call_id"]), name: said(&item["name"]) }]));
            }
            Some("function_call_output") => {
                let posted = Posted { id: id(&item["call_id"]), name: None, text: said(&item["output"]) };
                steps.push(Step::Results(vec![posted]));
            }
            _ if item["role"] == "user" => steps.push(Step::User),
            _ => {}
        }
    }
    steps
}

/// Anthropic's `messages`: `tool_use` blocks, then a user message of `tool_result` blocks.
pub fn anthropic(messages: &[Value]) -> Steps {
    let mut steps = Steps::default();
    for message in messages {
        let blocks = message["content"].as_array().map_or(&[][..], Vec::as_slice);
        let of = |kind: &'static str| blocks.iter().filter(move |block| block["type"] == kind);
        if message["role"] == "assistant" {
            let calls: Vec<Called> =
                of("tool_use").map(|use_| Called { id: id(&use_["id"]), name: said(&use_["name"]) }).collect();
            if !calls.is_empty() {
                steps.push(Step::Calls(calls));
            }
            continue;
        }
        let results: Vec<Posted> = of("tool_result")
            .map(|result| Posted { id: id(&result["tool_use_id"]), name: None, text: text(&result["content"]) })
            .collect();
        if !results.is_empty() {
            steps.push(Step::Results(results));
        }
        if message["role"] == "user" && (message["content"].is_string() || of("text").next().is_some()) {
            steps.push(Step::User);
        }
    }
    steps
}

/// Gemini's `contents`: model `functionCall` parts, then user `functionResponse` parts.
pub fn gemini(contents: &[Value]) -> Steps {
    let mut steps = Steps::default();
    for content in contents {
        let parts = content["parts"].as_array().map_or(&[][..], Vec::as_slice);
        let calls: Vec<Called> = parts
            .iter()
            .filter_map(|part| part.get("functionCall"))
            .map(|call| Called { id: id(&call["id"]), name: said(&call["name"]) })
            .collect();
        let results: Vec<Posted> = parts.iter().filter_map(|part| part.get("functionResponse")).map(response).collect();
        if !calls.is_empty() {
            steps.push(Step::Calls(calls));
        }
        if !results.is_empty() {
            steps.push(Step::Results(results));
        }
        if content["role"] == "user" && parts.iter().any(|part| part.get("text").is_some()) {
            steps.push(Step::User);
        }
    }
    steps
}

/// A `functionResponse`: its `result` or `error` as text, else the whole response.
fn response(answer: &Value) -> Posted {
    let response = &answer["response"];
    let text = response.get("result").or_else(|| response.get("error")).map_or_else(|| said(response), said);
    Posted { id: id(&answer["id"]), name: Some(said(&answer["name"])), text }
}

fn id(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}
