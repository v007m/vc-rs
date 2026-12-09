//! `vc mock --record <url>` (D1000, D1001): each request goes on to the real service through the
//! engine's transport, its response comes back unchanged, and a response that matches a route
//! is saved to `mocks/<fileId>.yaml`. One task owns every recording file and writes it through
//! the source writer, so there is no lock. A response holding a value the project masks is not
//! saved at all.

use std::collections::HashMap;
use std::sync::Arc;

use bytes::Bytes;
use http::{HeaderMap, Request, Response, Uri};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use vc_executor::Redactor;
use vc_interfaces::{SendContext, SourceWriter, Transport};
use vc_model::{HttpResponse, RenderedRequest, SourcePath};

use crate::error::EngineError;
use crate::mock_answer::Saved;
use crate::mock_reply;
use crate::yaml_out::fields_item;

/// Request headers never sent on: hop-by-hop ones, `host`, and the length the transport sets.
const NOT_SENT: [&str; 10] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "host",
    "content-length",
];

/// Response headers never relayed, saved or replayed: the body arrives decoded and is sent whole.
pub const NOT_RELAYED: [&str; 7] =
    ["connection", "keep-alive", "transfer-encoding", "upgrade", "trailer", "content-length", "content-encoding"];

/// Response headers never saved, whatever the config says (D1001); `date` goes stale.
const NOT_SAVED: [&str; 4] = ["set-cookie", "cookie", "authorization", "date"];

/// The log note for a response holding a masked value.
pub const MASKED_NOTE: &str = "not saved: it holds a masked value";

/// Where a recorded response belongs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The api's file ID.
    pub file: String,
    /// The api's ID within its file.
    pub api: String,
    pub method: String,
    /// The path with its query.
    pub path: String,
}

/// Sends requests on to the real service and saves what comes back.
pub struct Recorder {
    base: String,
    transport: Arc<dyn Transport>,
    redactor: Arc<Redactor>,
    files: Files,
}

impl Recorder {
    /// A recorder sending to `base` (from [`base`]) through `transport`, masking with `redactor`.
    pub fn new(base: String, ports: (Arc<dyn Transport>, Arc<Redactor>), files: Files) -> Self {
        let (transport, redactor) = ports;
        Self { base, transport, redactor, files }
    }

    /// The real service's response to `request`, or the 502 (V5138) when it cannot be reached.
    pub async fn forward(&self, request: &Request<Bytes>) -> Result<HttpResponse, Box<Response<Bytes>>> {
        let target = request.uri().path_and_query().map_or("/", http::uri::PathAndQuery::as_str);
        let unreachable = |reason: &str| Box::new(mock_reply::unreachable(&self.redactor.text(reason)));
        let uri: Uri = format!("{}{target}", self.base)
            .parse()
            .map_err(|error: http::uri::InvalidUri| unreachable(&error.to_string()))?;
        let mut sent = RenderedRequest::new(request.method().clone(), uri);
        sent.headers = kept(request.headers(), &NOT_SENT);
        sent.body = request.body().clone();
        match self.transport.send(sent, &SendContext::default()).await {
            Ok(exchange) => Ok(exchange.response),
            Err(error) => Err(unreachable(&error.to_string())),
        }
    }

    /// Saves `response` at `place`; the reason when it is not saved.
    pub async fn keep(&self, place: Place, response: &HttpResponse) -> Result<(), String> {
        let headers = self.headers(&response.headers)?;
        let body = self.body(&response.body).await?;
        let saved = Saved {
            api: place.api,
            method: place.method,
            path: place.path,
            status: response.status.as_u16(),
            headers,
            body,
        };
        self.files.save(place.file, saved).await
    }

    fn headers(&self, headers: &HeaderMap) -> Result<Headers, String> {
        let mut saved = Vec::new();
        for (name, value) in headers {
            let name = name.as_str();
            let dropped = NOT_RELAYED.contains(&name) || NOT_SAVED.contains(&name) || self.redactor.hides_header(name);
            let Some(value) = value.to_str().ok().filter(|_| !dropped) else { continue };
            if self.redactor.text(value) != value {
                return Err(MASKED_NOTE.to_owned());
            }
            saved.push((name.to_owned(), value.to_owned()));
        }
        Ok(saved)
    }

    async fn body(&self, body: &[u8]) -> Result<Value, String> {
        if body.is_empty() {
            return Ok(Value::Null);
        }
        let text = std::str::from_utf8(body).map_err(|_| "not saved: the body is not UTF-8".to_owned())?;
        let value = serde_json::from_str::<Value>(text).unwrap_or_else(|_| Value::String(text.to_owned()));
        if self.redactor.masked(value.clone()).await != value || self.redactor.masked_text(text).await != text {
            return Err(MASKED_NOTE.to_owned());
        }
        Ok(value)
    }
}

/// `url` as the base requests go on to: an `http` or `https` URL, its trailing `/` dropped.
///
/// # Errors
///
/// [`EngineError::Setting`] for `--record` when it is not one.
pub fn base(url: &str) -> Result<String, EngineError> {
    let uri: Option<Uri> = url.parse().ok();
    let web = uri.as_ref().is_some_and(|uri| {
        ["http", "https"].contains(&uri.scheme_str().unwrap_or_default()) && uri.authority().is_some()
    });
    if !web || uri.as_ref().and_then(Uri::query).is_some() {
        return Err(EngineError::Setting {
            origin: "--record".to_owned(),
            reason: format!("`{url}` is not an http or https URL with no query"),
            help: Some("such as `--record https://api.example.com`".to_owned()),
        });
    }
    Ok(url.trim_end_matches('/').to_owned())
}

/// `url` with its userinfo and query removed, for the file's header comment.
pub fn shown(url: &str) -> String {
    let Ok(uri) = url.parse::<Uri>() else { return String::new() };
    let host = uri.authority().map(|authority| authority.as_str().rsplit('@').next().unwrap_or_default());
    format!("{}://{}{}", uri.scheme_str().unwrap_or("http"), host.unwrap_or_default(), uri.path().trim_end_matches('/'))
}

/// `response` as the client gets it: its status, headers and body, the body decoded.
pub fn relayed(response: HttpResponse) -> Response<Bytes> {
    let mut relayed = Response::new(response.body);
    *relayed.status_mut() = response.status;
    *relayed.headers_mut() = kept(&response.headers, &NOT_RELAYED);
    relayed
}

fn kept(headers: &HeaderMap, dropped: &[&str]) -> HeaderMap {
    let mut kept = HeaderMap::new();
    for (name, value) in headers.iter().filter(|(name, _)| !dropped.contains(&name.as_str())) {
        kept.append(name, value.clone());
    }
    kept
}

/// The headers kept in a recording, by name.
type Headers = Vec<(String, String)>;

type Write = (String, Saved, oneshot::Sender<Result<(), String>>);

/// A handle to the task that owns the recording files.
#[derive(Clone, Debug)]
pub struct Files(mpsc::UnboundedSender<Write>);

impl Files {
    /// Starts the task, holding the recordings already in the project (`held`, by file ID) and
    /// naming `source` in each file's header comment.
    pub fn spawn(writer: Arc<dyn SourceWriter>, source: String, held: HashMap<String, Vec<Saved>>) -> Self {
        let (sender, mut receiver) = mpsc::unbounded_channel::<Write>();
        tokio::spawn(async move {
            let mut held = held;
            while let Some((file, saved, reply)) = receiver.recv().await {
                let entries = held.entry(file.clone()).or_default();
                let same = entries
                    .iter()
                    .position(|old| (&old.api, &old.method, &old.path) == (&saved.api, &saved.method, &saved.path));
                match same.and_then(|index| entries.get_mut(index)) {
                    Some(old) => *old = saved,
                    None => entries.push(saved),
                }
                // A caller that has gone needs no answer.
                let _ = reply.send(write(writer.as_ref(), &file, &text(&source, entries)));
            }
        });
        Self(sender)
    }

    /// Saves `saved` in `file`'s recording; the reason when it cannot be written.
    pub async fn save(&self, file: String, saved: Saved) -> Result<(), String> {
        let (reply, done) = oneshot::channel();
        self.0.send((file, saved, reply)).map_err(|_| "not saved: the recorder has stopped".to_owned())?;
        done.await.unwrap_or_else(|_| Err("not saved: the recorder has stopped".to_owned()))
    }
}

/// The path of `file`'s recording.
pub fn mocks_path(file: &str) -> String {
    format!("mocks/{file}.yaml")
}

fn write(writer: &dyn SourceWriter, file: &str, text: &str) -> Result<(), String> {
    let path = SourcePath::new(&mocks_path(file)).map_err(|error| format!("not saved: {error}"))?;
    writer.write(&path, text).map_err(|error| format!("not saved: {error}"))
}

/// A recording file's text.
pub fn text(source: &str, entries: &[Saved]) -> String {
    let mut out = format!("# Recorded by `vc mock --record` from {source}\nresponses:\n");
    for saved in entries {
        let mut fields = vec![
            ("api", json!(saved.api)),
            ("method", json!(saved.method)),
            ("path", json!(saved.path)),
            ("status", json!(saved.status)),
        ];
        if !saved.headers.is_empty() {
            let headers = saved.headers.iter().map(|(name, value)| (name.clone(), json!(value)));
            fields.push(("headers", Value::Object(headers.collect())));
        }
        if !saved.body.is_null() {
            fields.push(("body", saved.body.clone()));
        }
        fields_item(&mut out, 2, &fields);
    }
    out
}

/// The `responses:` entries of a recording file read as JSON; an entry that lacks its `api`,
/// `method`, `path` or a status from 100 to 599 is left out.
pub fn entries(doc: &Value) -> Vec<Saved> {
    let listed = doc.get("responses").and_then(Value::as_array).into_iter().flatten();
    listed.filter_map(entry).collect()
}

fn entry(item: &Value) -> Option<Saved> {
    let word = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    let status = item.get("status").and_then(Value::as_u64).and_then(|code| u16::try_from(code).ok());
    let headers = item.get("headers").and_then(Value::as_object).into_iter().flatten();
    let headers = headers.filter_map(|(name, value)| Some((name.clone(), scalar(value)?)));
    Some(Saved {
        api: word("api")?,
        method: word("method")?,
        path: word("path")?,
        status: status.filter(|code| (100..600).contains(code))?,
        headers: headers.collect(),
        body: item.get("body").cloned().unwrap_or(Value::Null),
    })
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "mock_record_tests.rs"]
mod tests;
