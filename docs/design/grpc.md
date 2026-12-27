# gRPC: the `grpc` api type (#94, PRD R34)

Status: approved by Sarath on 30 November 2026 (Round 114, D780–D791). Building in stages (Round 118, D808–D817): the shape and the compile checks (stages 1 and 2) the transport with the mock's unary `GetOrder` (stage 3, Round 119, D818–D823) the executor's unary call (stage 4, Round 120, D824–D828) streaming rpcs (stage 5, Round 121, D829–D835) server reflection (stage 6, Round 122, D836–D839) and `vc import grpc`, the demo's gRPC service and the load mix (stage 7, Round 123, D840–D843) are in.

## Goal and scope

Test gRPC services the way HTTP apis are tested: plain YAML, request and response written as JSON (the protobuf JSON mapping), checks on status, metadata and messages, and the same lifecycle, auth, TLS, load and history.

Core scope:

- Descriptors from `.proto` files, compiled in-process, or from server reflection.
- Unary calls, then server, client and bidi streaming on the shared `exchange` model (D377).
- Metadata, deadlines, status codes and trailers.
- `vc import grpc`.
- Load runs.
- A small gRPC service on the mock and on `vc demo`.

Out of scope for now:

- gRPC-Web and Connect.
- Sending compressed messages. Receiving `gzip` works.
- Custom codecs.
- Retries driven by a gRPC service config.
- Calling more than one service in one call.

## Syntax by example

```yaml skip
# vibranium.config.yaml
grpc:
  protoRoots: [proto]                  # import paths, relative to the project root

# services/orders/orders.api.yaml
type: grpc
baseUrl: ${var.ordersGrpc}             # grpcs://orders.internal:443, or grpc://localhost:50051 for h2c
grpc:
  proto: orders/v1/orders.proto        # under a proto root; or `reflection: true`
  service: orders.v1.OrderService
apis:
  - id: getOrder
    grpc: {rpc: GetOrder}
    headers: {x-tenant: ${var.tenantId}}   # request metadata
    body: {orderId: ${var.orderId}}
    expect:
      status: OK                       # a gRPC code by name, or 0–16
      body:
        match: {state: SHIPPED}

  - id: watchOrder                     # server streaming
    grpc: {rpc: WatchOrder}
    body: {orderId: ${var.orderId}}
    exchange:
      - receive: {data: {match: {state: PACKED}}}
      - receive: {data: {match: {state: SHIPPED}}}

# services/orders/orders.test.yaml
tests:
  - id: rejectsUnknownOrder
    call: orders#getOrder
    body: {orderId: does-not-exist}
    expect:
      status: NOT_FOUND
      statusMessage: {$contains: not found}
      trailers:
        x-request-id: {$exists: true}
```

## Semantics

- **Type and keys (D342).** `type: grpc` takes these keys, written on the api or as file defaults: `grpc` (with `rpc`, D852; the old `rpc:` is V1019), `body` (the request message as JSON), `headers` (metadata), `exchange` (for streaming rpcs), `timeout`, `auth` and `expect`. `method`, `query`, `path`, `poll` and `form` are V2213. A `-bin` metadata key takes base64 text.
- **URL.** `grpcs://` (or `https://`) is TLS, with `h2` negotiated by ALPN. If the server does not pick `h2`, the call fails with V5134. `grpc://` (or `http://`) is cleartext HTTP/2 with prior knowledge (h2c). The request is `POST /<service>/<rpc>` with `content-type: application/grpc`, `te: trailers` and the 5-byte length-prefixed message.
- **Descriptors.**
  - With `proto:`, the engine reads every `*.proto` under `grpc.protoRoots`, and the pure compiler builds them with `protox`, which bundles the well-known types. A `.proto` that does not compile is V1018, at the `.proto`'s own span.
  - `service` and `rpc` must exist (V2319, with a did-you-mean).
  - Literal parts of `body` are checked against the input message: an unknown field or a wrong JSON type is V2320.
  - The rpc's streaming kind decides whether `exchange` is required. A streaming rpc without `exchange`, or `exchange` on a unary rpc, is V2321.
  - With `reflection: true`, the executor asks the server through `grpc.reflection.v1`, falling back to `v1alpha`, once per service per server per run (a shared slot for each server the service is called on, named by the call's URL before any hook: its host, its port, the scheme's 80 or 443 when it names none, and the api's `baseUrl` and `path` as written before `/<service>/<rpc>`, so a prefix such as `/${var.userId}` that renders differently each call is one server, asked once at the first call's URL; a failed ask is not kept, so the next call asks again, D836, D837, D1761, D1769, D1774). A service is asked of at most 64 servers in a run; a call to one more fails with V5135 and should name the `.proto` (D1775). Two servers of one service each use their own descriptors, and a call waits only on an ask to its own server (D1768). A call renders its URL once, for the ask, the bind and the request, so a host drawn at random is the same for all three (D1770); it renders it after its asking pipes are answered and with the fake values the rest of the call sends, so a `paraphrase` in the query or a `${fake.…}` in the path is the same in the ask, the bind and the request (D1771). Only the URL is rendered to find the server; the ask's headers, body and auth are rendered only by a call whose server has not answered, so later calls render nothing for an ask and fail only where their own request does (D1806). The `vc call` report reads the answer at that URL, before any hook and unmasked, so neither a secret in the URL, masked in the report, nor a `beforeRequest` hook that moves the call to another host hides the decoded body (D1767, D1773); the executor's report holds that URL where `Debug` never shows it, and a request's `Debug` shows only its URL's scheme (D1807, D1808). The checks above then run at call time as V5135. A server that does not support reflection is V5136.
- **Response.** For a unary rpc:
  - `response.status` is the code's name (`OK`, `NOT_FOUND`…). `expect.status` takes a name or a number.
  - `response.statusMessage` is the decoded `grpc-message`.
  - `response.headers` holds the initial metadata, and `response.trailers` is the new root D342 allows for this type.
  - `response.body` is the reply message as JSON in the proto3 mapping: `int64` values as strings, enums by name, and every field shown, at its default when unset (D827); `null` when no message came. A body that is not whole uncompressed frames of the output message is V5124.
  - The status is read from the `grpc-status` trailer, else from the headers of a trailers-only response, else mapped from the HTTP status as gRPC maps it (`UNKNOWN` when it has no mapping).

  A call whose status is not `OK` does not fail by itself, just as an HTTP 4xx does not. `expect` decides. When `expect` has no `status`, the api defaults to `status: OK`, just as `http` apis default to 2xx (D123 merge rules).
- **Streaming.** These use the `exchange` model unchanged:
  - **Server streaming:** a single request `body`, then `receive` items.
  - **Client streaming and bidi:** `send` items are messages, and the client half-closes after the last `send`. A `receive` after the server has closed is V5130.

  `response.messages` lists every message received, and `response.status` and `response.trailers` are read after the stream ends.

  As built (D829–D835): each message is `{data}`, the reply as proto3 JSON, or `{error}` for a frame that does not decode, after which nothing more is read; `response.body` is null. A client stream's `send` items ahead of its first `receive` go out in the request body, and the stream is always read to its trailers. A `send` on an rpc whose client does not stream is V2213 on the api's own `exchange`; on a test's or a step's it fails the call when sent. A live stream (`vc ui`, MCP) reads a server stream and reads and sends on a bidi one. A bidi server that sends no headers until it has a message works only because the leading `send` items are folded into the request (D835).
- **Deadlines.** `timeout` (the call's effective one, 30 s by default) is always sent as `grpc-timeout`, in whole milliseconds rounded up, and also bounds the call locally. A local timeout is V5104. A `DEADLINE_EXCEEDED` sent by the server is a status the test can check.
- **Auth and TLS.** Every auth type applies, as metadata (`authorization`). `mtls`, `clientCert`, host rules, the proxy and CA settings come with the HTTP transport. `awsSigV4` is V2213 on `grpc`.
- **Agents.** A `grpc` call counts as a change for the agents policy, so it asks unless the profile allows `change`; an api that only reads says `effect: read` (D849).
- **Limits.** A message larger than the body cap (`http.maxBodySize`) is V5107.
- **Redaction and history.** Redaction works as it does for HTTP. History keeps the JSON form of each message.
- **Load runs.** Unary calls are ordinary iterations. Streaming rpcs count each exchange as one sample, as WebSocket calls do. The pool reuses connections, so many users share a few h2 connections.
- **Import.**
  - `vc import grpc <file.proto | grpc(s)://host:port>`, the second form using reflection, drafts one api file per service with one api per rpc, each with `grpc: {rpc}` (D840–D843).
  - A `.proto` source is one under a `grpc.protoRoots` folder of the project. A server is asked for its service list and the files they import (`grpc.reflection.v1`, then `v1alpha`), and its own reflection service is left out (D841).
  - A pasted text, `--header`, `--include` and `--operation` are refused, and no tests are written.
  - Each `body` is a skeleton of the input message, with fields set to zero values and enums set to their first value.
  - Import notes each streaming rpc so its `exchange` can be filled in.

## Architecture, by facet (D342)

| Facet | Where | What |
| --- | --- | --- |
| Shape | `vc-model` | `Protocol::Grpc`. `GrpcCall { service, rpc, proto, kind }`, `kind` one of `Unary`, `ServerStream`, `ClientStream` or `Bidi` (`proto` and `kind` are `None` under reflection). The `Program` holds each named `.proto`'s encoded `FileDescriptorSet`, imports included, as `Vec<u8>` keyed by its path (D811). |
| Compile | `vc-compiler` (pure) | `protox` with a `FileResolver` over the proto texts the engine preloaded (D132). `prost-reflect` checks service, rpc, kind and literal body fields. |
| Runtime | `vc-executor` | JSON → `DynamicMessage` → framed bytes, and back. The reflection client (`action/reflection.rs`) is hand-written `prost` messages. It runs once per service and server, in a chain of write-once slots per service (D836, D1761). |
| Checks | `vc-executor` matchers | `status` by name or number, `statusMessage`, the `trailers` root and `messages` (as for streams). |
| Transport | `vc-adapter-http` | `Transport::send` gains response trailers: `HttpResponse.trailers`, empty for HTTP/1.1. `StreamTransport::open` gains a `Grpc` mode on an h2 stream that yields one frame per length-prefixed message and half-closes on `finish`. A cleartext `grpc://` uses h2 prior knowledge, and tunnels through a proxy by `CONNECT` (D822); a `grpcs://` offers only `h2`, and a server that does not pick it is V5134 before any request (D820). |
| Importer | `vc-adapter-importers` | The `grpc` importer reads encoded descriptors: the engine compiles a `.proto` of the project, or `vc_executor::reflected_descriptors` asks a server (`action/reflection_list.rs`). It drafts a `DraftGrpc` (`vc-interfaces`, `import_grpc.rs`) that the engine writes (D840–D842). |
| Mock and demo | `bench/mock`, `vc-demo` | `orders.v1.OrderService` (unary, server stream, client stream, bidi, and an error rpc) over h2c, plus reflection. Framing and trailers are hand-rolled on axum's HTTP/2 server. `vc-demo` serves `demo.v1.GreeterService` (`SayHello`) over h2c with `grpc.reflection.v1` (D843). |

**No new crate, so no arch-tests row.** Adapters never import each other, so a separate `vc-adapter-grpc` would have to copy the HTTP adapter's TLS, mTLS, proxy, host rules and connect timing, which is the same reason streams stayed in `vc-adapter-http` (D382). **No tonic:** gRPC over hyper's h2 client is framing plus trailers. Tonic would bring a second tower and axum stack and a codegen model that does not fit dynamic messages.

**New dependencies (cargo-deny is checked in PR 1):**

- `prost-reflect` 0.16 (MIT/Apache-2.0, with the `serde` feature) for dynamic messages and the JSON mapping.
- `protox` 0.10 (MIT/Apache-2.0), which compiles `.proto` without `protoc`.

Both use `prost` 0.14, which is already in the tree. `protox` adds `protox-parse`, `logos`, `miette` and `prost-types`. The crates that take them:

| Crate | Takes |
| --- | --- |
| `vc-compiler` | both |
| `vc-executor` | `prost-reflect` |
| `vc-adapter-importers` | both |
| `vc-mock-server` | both, for development and tests |
| `vc-demo` | both |

## Decisions (Round 114)

| # | Decision |
| --- | --- |
| D780 | `type: grpc` with `rpc` (since D852 written `grpc: {rpc}`), `body` (JSON), `headers` as metadata, `exchange` for streaming, `timeout`, `auth`, `expect`. `method`, `query`, `path`, `poll` and `form` are V2213. |
| D781 | URLs: `grpcs://` and `https://` are TLS with ALPN h2. `grpc://` and `http://` are h2c with prior knowledge. |
| D782 | Descriptors come from `.proto` files under `grpc.protoRoots`, compiled in the pure compiler with `protox`, or from `reflection: true` (v1, then v1alpha) at run time, once per base URL per run. |
| D783 | Compile checks with a `.proto`: V1018 (the `.proto` does not compile), V2319 (unknown service or rpc), V2320 (a literal body field does not fit the message), V2321 (`exchange` does not match the rpc's streaming kind). With reflection, the same checks run at call time as V5135. A server without reflection is V5136. |
| D784 | Response roots: `status` (the code name), `statusMessage`, `headers` (initial metadata), `trailers`, `body` (unary reply as proto3 JSON) and `messages` (streams). A non-`OK` status does not fail a call by itself, and the default expectation is `status: OK`. |
| D785 | Streaming reuses `exchange` unchanged: `send` items are messages, the client half-closes after the last one, and `receive` reads one message. |
| D786 | `timeout` sends `grpc-timeout` and bounds the call locally (V5104). A server-sent `DEADLINE_EXCEEDED` is a status. |
| D787 | Transport: no new crate and no tonic. `vc-adapter-http` reads response trailers (`HttpResponse.trailers`), adds a `Grpc` `StreamTransport` mode, and supports h2 prior knowledge. ALPN without h2 on `grpcs` is V5134. |
| D788 | Dependencies: `prost-reflect` 0.16 (serde) and `protox` 0.10, in compiler, executor (`prost-reflect` only), importers, mock and demo, subject to cargo-deny passing. |
| D789 | Every auth type applies as metadata, except `awsSigV4` (V2213). TLS, mTLS, proxy and host rules come from the HTTP transport. |
| D790 | `vc import grpc <proto or grpc(s) URL>` drafts one api file per service and one api per rpc with a zero-value body skeleton. |
| D791 | Load runs: a unary call is an iteration, and a streaming exchange is one sample. |

## Test plan

- **Compiler goldens.** V1018, V2319, V2320 and V2321, each in text and JSON. A `.proto` that imports a well-known type and a sibling file.
- **Executor units.** The JSON ↔ protobuf mapping for every scalar type, `int64` as a string, enums, `oneof`, `map`, `repeated`, `Any`, `Timestamp` and `Duration`. Framing, including a message split across DATA frames. `grpc-timeout` encoding. Status and trailers from a trailers-only response.
- **Transport.** h2c and TLS against the mock. An HTTP/1.1-only TLS server gives V5134. Trailers are read. Half-close works for client streaming. The `stream_transport_suite` contract runs for the new mode.
- **E2E (`vc run`) against the mock.**
  - Unary pass and fail.
  - `NOT_FOUND` with `statusMessage`.
  - Metadata in both directions.
  - Every streaming kind.
  - A deadline.
  - Reflection.
  - Auth: `bearer`, `oauth2ClientCredentials` and `mtls`.
  - Redaction.
  - History.
- **Other.**
  - A load run with a gRPC unary mix.
  - `vc import grpc` from a file and from reflection, checked against snapshots.
  - Site examples are checked, per the exhaustive-tests rule.

## PR split (each under about 400 changed lines of code; vendored protos are data)

1. Dependencies plus cargo-deny. Model shape, `Protocol::Grpc`, codes. The syntax reference and this note.
2. Compiler: proto loading through the engine, `protox`, V1018, V2319, V2320 and V2321.
3. Transport: trailers, h2 prior knowledge, V5134. The mock's unary `OrderService`.
4. Executor: unary runtime and checks. E2E unary.
5. Streaming: the `Grpc` stream mode, `exchange` wiring, and the mock's streaming rpcs. E2E.
6. Reflection: the executor client, V5135 and V5136, and mock reflection.
7. Import, load, demo, site pages.
