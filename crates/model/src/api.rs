use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::Tool;

use crate::{
    ActionId, AiSpec, ApiId, AuthRef, Duration, Effect, Expect, FileId, GrpcCall, HttpRetry, Matcher, Method, Path,
    Protocol, RequestHooks, SaveSpec, SourceSpan, StatusPattern, Template, TemplateValue, VarDefs,
};

/// One api file: what its apis share.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ApiGroup {
    /// The file ID, from the path (D139).
    pub id: FileId,
    /// `name`.
    pub name: Option<String>,
    /// `baseUrl`.
    pub base_url: Option<Template>,
    /// `auth` for every api in the file.
    pub auth: AuthRef,
    /// `headers` for every api in the file.
    pub headers: IndexMap<String, Template>,
    /// `vars` and `profiles.<id>.vars`.
    pub vars: VarDefs,
    /// `beforeRequest` and `afterResponse` for every api in the file.
    pub hooks: RequestHooks,
    /// `source`: the API spec the file syncs from.
    pub source: Option<ApiSource>,
    /// The apis, in file order.
    pub apis: Vec<ApiId>,
}

/// An api file's `source`: the API spec `vc sync` reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ApiSource {
    /// `openapi`: a URL or a project-relative file, JSON or YAML, as written.
    pub openapi: String,
    /// `headers` sent when fetching a protected URL.
    pub headers: IndexMap<String, Template>,
    /// `include`: only operations with one of these tags or path prefixes; every operation when
    /// empty.
    pub include: Vec<String>,
    /// `operations`: only the operations with these operation IDs; every operation when empty
    /// (D277, D886).
    pub operations: Vec<String>,
}

/// One api: a request and the checks that always hold for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Api {
    /// `<fileId>#<id>` (D138).
    pub id: ApiId,
    /// `name`.
    pub name: Option<String>,
    /// Its api file: base URL, auth and headers come from there.
    pub group: FileId,
    /// `type`: its own, else its file's, else `http` (D342).
    pub protocol: Protocol,
    /// `method`.
    pub method: Method,
    /// `path`.
    pub path: Template,
    /// The api's default vars.
    pub vars: VarDefs,
    /// `query`.
    pub query: IndexMap<String, Template>,
    /// `headers`.
    pub headers: IndexMap<String, Template>,
    /// `body`.
    pub body: BodySpec,
    /// `auth`.
    pub auth: AuthRef,
    /// `timeout`.
    pub timeout: Option<Duration>,
    /// `http.retry`, its keys over the config's; `None` when the api writes none (D143).
    pub http_retry: Option<HttpRetry>,
    /// How a streaming api's call opens and keeps its stream; `None` on a type that does not
    /// stream (D376).
    pub stream: Option<StreamSettings>,
    /// `exchange`: what a stream call sends and waits for, in order; empty when none is written,
    /// and then the call reads until the server closes (D377, D381).
    pub exchange: Vec<ExchangeItem>,
    /// What a `grpc` api calls; `None` on any other type (D780).
    pub grpc: Option<GrpcCall>,
    /// `expect`; its status is [`Api::success_status`] when none is written.
    pub expect: Expect,
    /// `save`.
    pub save: SaveSpec,
    /// `saveOn`: the statuses on which `save` runs; [`Api::success_status`] when none is written
    /// (D856, D386).
    pub save_on: Matcher,
    /// Whether `saveOn` is written. On a `graphql` api the default one also needs the response's
    /// `errors` absent or empty, and an api's `cleanup` always does (D345).
    pub save_on_written: bool,
    /// `effect`: what the api's calls change, when it states it (D849); `None` leaves it to be
    /// derived from the method or operation.
    pub effect: Option<Effect>,
    /// `cleanup`: a call action with vars templated over the response.
    pub cleanup: Option<ActionId>,
    /// `beforeRequest` and `afterResponse`.
    pub hooks: RequestHooks,
    /// `deprecated`.
    pub deprecated: bool,
    /// `operationId`: the spec operation the api was imported from, kept by sync.
    pub operation_id: Option<String>,
    /// `ai`: how a model's answer is read from the response, the api's keys over its file's;
    /// `None` when neither writes one, on `ai: false` and on a type other than `http` and `sse`
    /// (D1173).
    pub ai: Option<AiSpec>,
    /// `tools`: how a looped call of this api answers each tool by default, its file's entries
    /// under its own (D1357).
    pub tools: IndexMap<String, Tool>,
    /// The whole item.
    pub span: SourceSpan,
}

impl Api {
    /// The status a call of this api succeeds on when its `expect` checks none: its type's
    /// [`Protocol::success_status`].
    #[must_use]
    pub const fn success_status(&self) -> StatusPattern {
        self.protocol.success_status()
    }
}

/// What a streaming api's type decides of its call (D376): whether it opens its stream once more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct StreamSettings {
    /// `sse.reconnect`, the api's, else its file's: whether an `sse` stream that ends before its
    /// exchange is done is opened once more (D385). Always `false` on a `websocket` api.
    pub reconnect: bool,
}

/// One item of an `exchange` (D377).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ExchangeItem {
    /// What it sends or waits for.
    pub kind: ExchangeKind,
    /// The whole item, reported when a `receive` is unmet.
    pub span: SourceSpan,
}

/// What one `exchange` item does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum ExchangeKind {
    /// `send`: a value rendered before the stream opens; a map or list is sent as JSON text.
    Send(TemplateValue),
    /// `receive` with one check: the next message it matches, skipping the others (D378).
    Receive(Matcher),
    /// `receive` with a list: a group, each check paired with its own message in any order.
    Group(Vec<Matcher>),
}

/// A request body.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum BodySpec {
    /// No body.
    #[default]
    None,
    /// Nested YAML or JSON with templates inside.
    Json(TemplateValue),
    /// A text body.
    Text(Template),
    /// `$file`: the file's bytes.
    File(Template),
    /// `$base64`: decoded bytes.
    Base64(Template),
    /// `$extend` another payload, with changes and removals.
    Extend {
        /// The payload extended.
        base: Template,
        /// Values changed or added.
        changes: TemplateValue,
        /// `$remove` paths.
        remove: Vec<Path>,
    },
    /// Form fields, chosen by `content-type`.
    Form(IndexMap<String, TemplateValue>),
    /// Multipart parts, chosen by `content-type`.
    Multipart(IndexMap<String, PartSpec>),
    /// A `graphql` api's request: sent as the JSON `{query, variables, operationName}` (D343).
    Graphql(GraphqlBody),
    /// A `jsonrpc` api's request: sent as the JSON-RPC 2.0 envelope `{jsonrpc, method, params,
    /// id}`, its `id` counted per run (D1143).
    Jsonrpc(JsonrpcBody),
    /// A plugin type's request: its block, sent to the plugin that adds the type (D1163, D1166).
    Plugin(PluginBody),
}

/// A `graphql` api's request, from its `graphql` block (D343, D852).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct GraphqlBody {
    /// `document`: the GraphQL document as written, never a template (D344); sent as `query`.
    pub document: String,
    /// `variables`: templates, `{}` when unset.
    pub variables: TemplateValue,
    /// `operationName`, when set.
    pub operation_name: Option<String>,
}

/// A `jsonrpc` api's request, from its `jsonrpc` block (D1143).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct JsonrpcBody {
    /// `method`: the method's name as written, never a template.
    pub method: String,
    /// `params`: an object or a list of templates; left out of the request when unset.
    pub params: Option<TemplateValue>,
}

/// A plugin type's request, from the block named after the type (D1163).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct PluginBody {
    /// The ID of the plugin that adds the type, as its lock entry names it.
    pub plugin: String,
    /// The type, as the api's or its file's `type` writes it: `kv`.
    pub type_name: String,
    /// The block: the file's block with the api's keys over it, as templates.
    pub block: TemplateValue,
}

/// One part of a multipart body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum PartSpec {
    /// A field value.
    Value(TemplateValue),
    /// A file part.
    File(Template),
}

#[cfg(test)]
mod tests {
    use super::BodySpec;

    #[test]
    fn a_body_defaults_to_none() {
        assert_eq!(BodySpec::default(), BodySpec::None);
    }
}
