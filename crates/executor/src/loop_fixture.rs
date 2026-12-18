//! A looped `openai-chat` call and its model's answers, shared by the conversation's tests.

use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::{Value, json};
use vc_model::{
    ActionId, AgentLoop, AiFormatName, AiSpec, BodySpec, Method, OwnerKey, TemplateValue, Tool, ToolSource,
};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use crate::fixture::{self, Fixture, json_response};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// A looped `openai-chat` call asking "Where is order 4411?", with `max` and `tools`.
pub fn chat_loop(max: u32, tools: Vec<(&str, ToolSource)>) -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let call = fixture.call("/v1/chat/completions");
    let asked = TemplateValue::Map(IndexMap::from([
        ("role".to_owned(), fixture.value("user")),
        ("content".to_owned(), fixture.value("Where is order 4411?")),
    ]));
    let body = IndexMap::from([
        ("model".to_owned(), fixture.value("m")),
        ("messages".to_owned(), TemplateValue::List(vec![asked])),
    ]);
    let api = fixture.api_mut(call);
    api.method = Method::Post;
    api.ai = Some(AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None });
    api.body = BodySpec::Json(TemplateValue::Map(body));
    let tools = tools.into_iter().map(|(name, source)| (name.to_owned(), Tool { source, span: fixture::span() }));
    let spec = AgentLoop { max, until: None, tools: tools.collect(), user: None, span: fixture::span() };
    fixture.action_mut(call).agent_loop = Some(Box::new(spec));
    (fixture, call)
}

/// An `openai-chat` answer calling each of `calls` (`(id, name, arguments)`), 10 tokens in, 5 out.
pub fn calling(calls: &[(&str, &str, &str)]) -> Value {
    let calls: Vec<Value> = calls
        .iter()
        .map(|(id, name, args)| json!({"id": id, "type": "function", "function": {"name": name, "arguments": args}}))
        .collect();
    let message = json!({"role": "assistant", "content": null, "tool_calls": calls});
    let usage = json!({"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15});
    json!({"model": "m-1", "choices": [{"index": 0, "message": message, "finish_reason": "tool_calls"}], "usage": usage})
}

/// An `openai-chat` answer saying `text`, 20 tokens in, 3 out.
pub fn saying(text: &str) -> Value {
    let message = json!({"role": "assistant", "content": text});
    let usage = json!({"prompt_tokens": 20, "completion_tokens": 3, "total_tokens": 23});
    json!({"model": "m-2", "choices": [{"index": 0, "message": message, "finish_reason": "stop"}], "usage": usage})
}

/// A `result:` entry rendering `text`.
pub fn result(fixture: &Fixture, text: &str) -> ToolSource {
    ToolSource::Result(fixture.value(text))
}

/// Runs the looped call against a transport answering `answers` (200, JSON) in turn.
pub async fn converse(fixture: Fixture, call: ActionId, answers: &[Value]) -> (ActionReport, Vec<Recorded>) {
    let answers = answers.iter().map(|body| Ok(json_response(200, body))).collect();
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(answers)));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    (cx.executors.execute(request).await, recordings.take())
}
