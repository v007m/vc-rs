//! `*.api.yaml`.

use vc_diagnostics::Code;
use vc_model::Effect;

use super::agent_loop;
use super::ai;
use super::common;
use super::common::{AUTH, EXCHANGE, HOOKS, METHODS, PROFILES, PROTOCOLS, TEMPLATES, TEXTS, VARS};
use super::types;
use super::types::{Naming, Scope, Shape, Ty};
use super::{Renamed, renamed};

/// The values of an api's `effect` (D849), in [`Effect::ALL`] order.
const EFFECTS: &[&str] = &[Effect::Read.key(), Effect::Change.key(), Effect::Delete.key()];

shape! {
    api_file = Shape::new("api", "An api file, `services/<service>/<service>.api.yaml`", &[
        types::key("name", Ty::Text).doc("Shown in listings"),
        types::key("type", Ty::Pluggable(PROTOCOLS, Naming::TYPE)).default("http").doc("What the file's apis speak, or a plugin's type; an api may set its own"),
        types::key("baseUrl", Ty::Template).doc("Prefixed to every `path`").example("${var.baseUrl}"),
        types::key("auth", AUTH).doc("Default auth for the file"),
        types::key("headers", TEMPLATES).doc("Default headers"),
        types::key("vars", VARS).doc("Defaults for every api in the file"),
        types::key("profiles", PROFILES).doc("Per-profile overrides of the file's vars"),
        types::key("source", Ty::Obj(source)).doc("The OpenAPI spec this file syncs from"),
        types::key("beforeRequest", HOOKS).doc("Scripts run before every request in the file"),
        types::key("afterResponse", HOOKS).doc("Scripts run after every response in the file"),
        types::key("graphql", Ty::Obj(graphql)).doc("Defaults for the file's `graphql` apis; only on a `type: graphql` file"),
        types::key("sse", Ty::Obj(sse)).doc("Defaults for the file's `sse` apis; only on a `type: sse` file"),
        types::key("grpc", Ty::Obj(grpc)).doc("The service the file's `grpc` apis call; only on a `type: grpc` file"),
        types::key("jsonrpc", Ty::Obj(jsonrpc)).doc("Defaults for the file's `jsonrpc` apis; only on a `type: jsonrpc` file"),
        types::key("ai", Ty::Obj(ai::ai)).doc("How the file's `http` and `sse` apis read a model's answer; each api's own `ai` keys win"),
        types::key("tools", agent_loop::TOOLS).scope(Scope::TOOL).doc("How vc answers the tools a model calls in a `loop`, for every api in the file; an api's and a step's entries replace them by name"),
        types::key("apis", Ty::List(&Ty::Obj(api))).scope(Scope::PROMPT).doc("The apis"),
    ])
    .renamed(&[common::FILE_ID])
}

shape! {
    source = Shape::new("source", "The OpenAPI spec an api file syncs from", &[
        types::key("openapi", Ty::Text).required().doc("A URL, or a file from this file's folder or, starting with `/`, from the project root; JSON or YAML").example("/specs/users.yaml"),
        types::key("headers", TEMPLATES).doc("Headers for a protected URL"),
        types::key("include", TEXTS).doc("Take only operations with these tags or path prefixes"),
        types::key("operations", TEXTS).doc("Take only these operations, by operation ID"),
    ])
    .renamed(&[renamed("only", Renamed::Key("operations"), "D886")])
}

shape! {
    graphql = Shape::new("graphql", "The defaults of a `type: graphql` api file", &[
        types::key("path", Ty::Template).default("/graphql").doc("The `path` of each `graphql` api that sets none").example("/api/graphql"),
        types::key("schema", Ty::Value).doc("The schema the documents are checked against: `$file` of SDL (`.graphql`, `.graphqls`) or an introspection result (`.json`)").example("{$file: schema.graphql}"),
    ])
}

shape! {
    graphql_request = Shape::new("graphqlRequest", "The request of a `graphql` api: a document, its variables and the operation to run", &[
        types::key("document", Ty::Either(&[Ty::Text, Ty::Obj(document_file)])).required()
            .doc("The GraphQL document, sent as written, never a template: text, or `{$file: query.graphql}`").example("{$file: getUser.graphql}"),
        types::key("variables", Ty::Value).doc("The operation's variables; templates").example("{id: '${var.userId}'}"),
        types::key("operationName", Ty::Text).doc("The operation to run, when the document holds several").example("GetUser"),
    ])
}

shape! {
    document_file = Shape::new("documentFile", "A GraphQL document in a `.graphql` or `.gql` file", &[
        types::key("$file", Ty::Text).required().doc("The file's path, literal, from this file's folder").example("getUser.graphql"),
    ])
}

shape! {
    /// `jsonrpc`: the defaults of a `type: jsonrpc` file (D1143).
    jsonrpc = Shape::new("jsonrpc", "The defaults of a `type: jsonrpc` api file", &[
        types::key("path", Ty::Template).default("/").doc("The `path` of each `jsonrpc` api that sets none").example("/rpc"),
    ])
}

shape! {
    jsonrpc_request = Shape::new("jsonrpcRequest", "The call of a `jsonrpc` api: a method and its params", &[
        types::key("method", Ty::Text).required().doc("The JSON-RPC method, sent as written, never a template").example("users.get"),
        types::key("params", Ty::Value).doc("The method's params, a map or a list; templates; left out of the request when unset")
            .example("{id: '${var.userId}'}"),
    ])
}

shape! {
    grpc_request = Shape::new("grpcRequest", "The call of a `grpc` api: the rpc of its file's service", &[
        types::key("rpc", Ty::Text).required().doc("The rpc of the file's service the api calls").example("GetOrder"),
    ])
}

shape! {
    /// `sse`: an `sse` api's stream settings, on the api or its file (D385).
    sse = Shape::new("sse", "The stream settings of an `sse` api, or of every `sse` api in a `type: sse` file", &[
        types::key("reconnect", Ty::Bool).default("false")
            .doc("Open the stream once more, sending `last-event-id`, when it ends before the exchange is done"),
    ])
}

shape! {
    /// `grpc`: where a `type: grpc` file's service is described (D782).
    grpc = Shape::new("grpc", "The service of a `type: grpc` api file and where its descriptors come from", &[
        types::key("service", Ty::Text).required().doc("The full name of the service its apis call").example("orders.v1.OrderService"),
        types::key("proto", Ty::Text).doc("The `.proto` that declares the service, under a `grpc.protoRoots` folder")
            .example("orders/v1/orders.proto"),
        types::key("reflection", Ty::Bool).default("false").doc("Ask the server for its descriptors at run time instead"),
    ])
    .one_of(&["proto", "reflection"], Code::V2201)
}

shape! {
    api = Shape::new("apiEntry", "One api: a request and the checks that always hold for it", &[
        types::key("id", Ty::Id).required().doc("camelCase; `create` is referenced as `users#create`").example("create"),
        types::key("name", Ty::Text).doc("Shown in listings"),
        types::key("method", Ty::Enum(METHODS)).default("GET").doc("HTTP method"),
        types::key("path", Ty::Template).default("required, except on `graphql` and `jsonrpc`: there the file's `graphql.path` or `jsonrpc.path`").doc("Appended to `baseUrl`").example("/users/${var.userId}"),
        types::key("type", Ty::Pluggable(PROTOCOLS, Naming::TYPE)).default("the file's, else http").doc("What the api speaks, or a plugin's type; decides which keys apply"),
        types::key("vars", VARS).doc("Defaults for this api; callers override them"),
        types::key("query", TEMPLATES).doc("Query string"),
        types::key("headers", TEMPLATES).doc("Merged over the file's headers"),
        types::key("body", Ty::Value).doc("Request body: a map, text, `$file`, `$base64` or `$extend`; not on `graphql` or `jsonrpc`, which have their own block"),
        types::key("graphql", Ty::Obj(graphql_request)).doc("The document, variables and operation of a `graphql` api"),
        types::key("jsonrpc", Ty::Obj(jsonrpc_request)).doc("The method and params of a `jsonrpc` api, sent in the JSON-RPC 2.0 envelope"),
        types::key("grpc", Ty::Obj(grpc_request)).doc("The rpc of the file's service that a `grpc` api calls; the file's own `grpc` block names the service"),
        types::key("auth", AUTH).default("the file's").doc("Overrides the file's auth"),
        types::key("timeout", Ty::Duration).default("defaults.timeout").doc("Per request attempt"),
        types::key("http", Ty::Obj(common::http)).doc("Transport retry for this api; keys replace the config's"),
        types::key("sse", Ty::Obj(sse)).default("the file's").doc("Stream settings; only on an `sse` api"),
        types::key("exchange", EXCHANGE).doc("What the stream sends and waits for, in order; only on `sse`, `websocket` and a streaming `grpc` rpc"),
        types::key("ai", ai::API_AI).default("the file's").doc("How a model's answer is read, over the file's keys; `false` reads none. Only on `http` and `sse`"),
        types::key("expect", Ty::Obj(common::expect)).default("a status check of 2xx, 101 on `websocket`, `OK` on `grpc`").scope(Scope::CALL).doc("Checks that hold on every call"),
        types::key("save", VARS).scope(Scope::CALL).doc("Values every caller gets as vars"),
        types::key("saveOn", Ty::Status).default("2xx, 101 on `websocket`, `OK` on `grpc`").scope(Scope::CALL).doc("The statuses on which `save` runs, once every check holds").example("201"),
        types::key("effect", Ty::Enum(EFFECTS)).default("from the method or operation").doc("What a call changes on the server: the agents policy asks per effect").example("read"),
        types::key("cleanup", Ty::Obj(common::cleanup)).scope(Scope::CALL).doc("How to undo a successful call"),
        types::key("tools", agent_loop::TOOLS).scope(Scope::TOOL).doc("How vc answers the tools the model calls when a `loop` calls this api; a step's entries replace them by name"),
        types::key("operationId", Ty::Text).doc("Link to the OpenAPI operation, kept by sync"),
        types::key("beforeRequest", HOOKS).doc("Scripts run before this api's requests, after the file's"),
        types::key("afterResponse", HOOKS).doc("Scripts run after this api's responses, after the file's"),
        types::key("deprecated", Ty::Bool).default("false").doc("Set by sync when the operation leaves the spec"),
    ])
    .renamed(&[renamed("rpc", Renamed::Path(&["grpc", "rpc"]), "D852")])
}
